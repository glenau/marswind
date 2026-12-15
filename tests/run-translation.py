#!/usr/bin/env python3
"""Replay English text through the Marswind translation worker and score Russian.

The four bundled samples provide the reference inputs. Use --live-log to also
replay the exact ASR segments from a completed pipeline run. The report excludes
model loading and warmup from latency summaries and saves every request.
"""
import argparse
import json
import os
from pathlib import Path
from queue import Empty, Queue
import re
import statistics
import subprocess
from threading import Thread
import time

from score import chrf, read_log, stage_timings

FIXTURES = Path(__file__).with_name("fixtures")
CLIPS = ("news-bulletin", "named-entities", "fast-conversational", "two-speakers")
WARMUP = ("The morning meeting starts before noon.", "The agenda includes a budget update.")
TITLES = {"dr.", "mr.", "mrs.", "ms.", "prof.", "st."}


def named_path(value):
    name, separator, path = value.partition("=")
    if not separator or not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]*", name) or not path:
        raise argparse.ArgumentTypeError("expected NAME=PATH")
    return name, Path(path)


def natural_segments(text):
    sentences, words = [], []
    for word in text.split():
        words.append(word)
        if word.endswith((".", "!", "?")) and word.lower() not in TITLES:
            sentences.append(" ".join(words))
            words.clear()
    if words:
        sentences.append(" ".join(words))
    for sentence in sentences:
        start = 0
        for boundary in re.finditer(r"[,;:]\s+", sentence):
            part = sentence[start:boundary.start() + 1]
            remaining = sentence[boundary.end():]
            if len(part.split()) >= 5 and len(remaining.split()) >= 5:
                yield part
                start = boundary.end()
        yield sentence[start:]


def live_segments(path):
    _, _, _, segments, diagnostics = read_log(path)
    log = path.read_text(encoding="utf-8", errors="replace")
    losses = ("capture_dropped_samples", "downstream_dropped_samples", "translation_skipped_segments")
    if "SELFTEST PASS" not in log.splitlines() or any(diagnostics.get(key) for key in losses):
        raise ValueError(f"{path}: expected a successful pipeline run without reported losses")
    if not segments or len({segment["line"] for segment in segments}) != len(segments):
        raise ValueError(f"{path}: expected distinct translated segments")
    return [segment["source"] for segment in sorted(segments, key=lambda segment: segment["line"])]


def receive(lines, timeout):
    try:
        line = lines.get(timeout=timeout)
    except Empty as error:
        raise RuntimeError(f"worker did not respond for {timeout:g} seconds") from error
    if line is None:
        raise RuntimeError("worker closed stdout")
    return json.loads(line)


def replay(worker, lines, inputs, timeout):
    rows = []
    groups = {"warmup": {"warmup": WARMUP}, **inputs}
    for condition, clips in groups.items():
        for clip, segments in clips.items():
            history = []
            for source in segments:
                request = dict(id=len(rows), source=source, target="Russian", history=history)
                started = time.monotonic()
                worker.stdin.write(json.dumps(request, ensure_ascii=False) + "\n")
                worker.stdin.flush()
                partials = []
                first_visible_ms = None
                while True:
                    reply = receive(lines, timeout)
                    elapsed = round((time.monotonic() - started) * 1000, 2)
                    if reply.get("id") != request["id"]:
                        raise RuntimeError("worker returned an unexpected request ID")
                    if "delta" not in reply:
                        break
                    partials.append(dict(text=reply["delta"], elapsed_ms=elapsed))
                    if first_visible_ms is None and reply["delta"].strip():
                        first_visible_ms = elapsed
                if "error" in reply:
                    raise RuntimeError(f"{condition}/{clip}: {reply['error']}")
                text = reply["text"]
                if first_visible_ms is None and text:
                    first_visible_ms = elapsed
                rows.append(dict(id=request["id"], condition=condition, clip=clip, source=source,
                                 text=text, partials=partials, completion_ms=elapsed,
                                 worker_ms=reply["ms"], first_visible_ms=first_visible_ms))
                if text:
                    history.append(dict(source=source, target=text))
                    # Mirror the app's two-turn reset after 2,400 UTF-8 bytes.
                    if sum(len(value.encode("utf-8")) for pair in history for value in pair.values()) > 2400:
                        history = history[-2:]
    return rows


def benchmark(args, model, inputs, log_path):
    env = os.environ.copy()
    env.pop("MARSWIND_SELFTEST_MT_GPU_LAYERS", None)
    if args.gpu_layers is not None:
        env["MARSWIND_SELFTEST_MT_GPU_LAYERS"] = str(args.gpu_layers)
    with log_path.open("w", encoding="utf-8") as stderr:
        worker = subprocess.Popen(
            [args.worker.resolve(), "--model", model, "--threads", str(args.threads)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stderr, encoding="utf-8", env=env,
        )
        lines = Queue()

        def read_stdout():
            try:
                for line in worker.stdout:
                    lines.put(line)
            finally:
                lines.put(None)

        reader = Thread(target=read_stdout, daemon=True)
        reader.start()
        try:
            ready = receive(lines, args.timeout)
            if not ready.get("ready"):
                raise RuntimeError("worker failed to become ready")
            rows = replay(worker, lines, inputs, args.timeout)
            worker.stdin.close()
            if worker.wait(timeout=args.timeout):
                raise RuntimeError("worker failed on exit")
        except (RuntimeError, ValueError, OSError, subprocess.TimeoutExpired) as error:
            raise RuntimeError(f"{error}. See {log_path}") from error
        finally:
            if worker.poll() is None:
                worker.kill()
                worker.wait()
            reader.join()
            worker.stdin.close()
            worker.stdout.close()
    return ready["loadMs"], rows


def summarize(rows, references):
    by_condition = {}
    for row in rows:
        if row["condition"] != "warmup":
            by_condition.setdefault(row["condition"], []).append(row)
    result = {}
    for condition, requests in by_condition.items():
        scores = {}
        for clip in dict.fromkeys(row["clip"] for row in requests):
            translated = " ".join(row["text"] for row in requests if row["clip"] == clip)
            scores[clip] = round(100 * chrf(references[clip], translated), 2)
        metrics = dict(chrf_by_clip=scores, macro_chrf=round(statistics.mean(scores.values()), 2))
        for key in ("first_visible_ms", "completion_ms", "worker_ms"):
            values = [row[key] for row in requests if row[key] is not None]
            if values:
                metrics.update(stage_timings(key.removesuffix("_ms"), values))
        result[condition] = metrics
    return result


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=("Example command\n  python3 tests/run-translation.py --worker /path/to/marswind-translator "
                "--model hy=/path/to/model.gguf --out /tmp/translation --runs 3"),
    )
    parser.add_argument("--worker", type=Path, required=True, help="path to the production sidecar")
    parser.add_argument("--model", type=named_path, action="append", required=True, help="LABEL=GGUF, repeatable")
    parser.add_argument("--out", type=Path, required=True, help="directory for exact inputs, results and worker logs")
    parser.add_argument("--runs", type=int, default=1, help="worker starts per model (default: 1)")
    parser.add_argument("--live-log", type=named_path, action="append", default=[],
                        help="CLIP=LOG from run-pipeline.sh, repeatable")
    parser.add_argument("--regroup-live", action="store_true", help="also break the same ASR text at punctuation")
    parser.add_argument("--threads", type=int, default=6, help="worker threads (default: 6)")
    parser.add_argument("--timeout", type=float, default=60, help="seconds to wait for each response (default: 60)")
    parser.add_argument("--gpu-layers", type=int, help="leave unset for normal offload, or use 0 for CPU only")
    args = parser.parse_args()
    if args.runs < 1 or args.threads < 1 or args.timeout <= 0:
        parser.error("--runs, --threads and --timeout must be positive")
    if args.gpu_layers is not None and args.gpu_layers < 0:
        parser.error("--gpu-layers must be non-negative")
    if len(dict(args.model)) != len(args.model):
        parser.error("model labels must be unique")
    if len(dict(args.live_log)) != len(args.live_log) or any(clip not in CLIPS for clip, _ in args.live_log):
        parser.error("each --live-log must name a different bundled clip")
    if args.regroup_live and not args.live_log:
        parser.error("--regroup-live requires --live-log")

    inputs = {"reference-natural": {
        clip: list(natural_segments((FIXTURES / f"{clip}.txt").read_text(encoding="utf-8"))) for clip in CLIPS
    }}
    references = {clip: (FIXTURES / f"{clip}.ru.txt").read_text(encoding="utf-8") for clip in CLIPS}
    if args.live_log:
        inputs["live-asr-boundaries"] = {clip: live_segments(path) for clip, path in args.live_log}
        if args.regroup_live:
            inputs["live-asr-natural"] = {
                clip: list(natural_segments(" ".join(segments)))
                for clip, segments in inputs["live-asr-boundaries"].items()
            }
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "inputs.json").write_text(json.dumps(inputs, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    for run in range(1, args.runs + 1):
        ordered = args.model if run % 2 else reversed(args.model)
        for label, model in ordered:
            prefix = args.out / f"{label}-{run}"
            output = Path(f"{prefix}.json")
            output.unlink(missing_ok=True)
            load_ms, rows = benchmark(args, model, inputs, Path(f"{prefix}.stderr.log"))
            summary = summarize(rows, references)
            result = dict(model=str(model.resolve()), load_ms=load_ms, summary=summary, requests=rows)
            output.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
            print(label, run, json.dumps(summary, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
