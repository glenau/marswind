#!/usr/bin/env python3
"""Scores one self-test log: recognition accuracy, translation quality, latency.

Recognition is scored with word error rate against the exact reference
transcript. Translation is scored with chrF - character n-gram F-score, the
standard metric when there is one reference and the target is a
morphologically rich language, where word-level metrics punish a correct
translation for choosing a different case ending.

Profiled live runs also time caption events against audio sample positions and
match them to WebView frame estimates. The older reference-position estimate is
kept for comparing historical results.

Prints a JSON object to stdout and a readable breakdown to stderr.

Usage: score.py <name> <selftest.log> [--fixtures DIR] [--json]
"""
import argparse
import json
import os
import re
import statistics
import sys
import unicodedata
import wave

FIXTURES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures")
# How far ahead in the reference a caption's next word may be looked for.
LOOKAHEAD = 12


# ---------------------------------------------------------------- recognition

def words_of(text):
    """Lowercase words only. Punctuation and casing are whisper's choice, not
    evidence about what it heard."""
    text = text.lower().replace("-", " ")
    return re.sub(r"[^a-z0-9\s]", " ", text).split()


def unicode_words(text):
    normalized = unicodedata.normalize("NFC", text).casefold().replace("’", "'")
    return re.findall(r"[^\W_]+(?:'[^\W_]+)*", normalized)


def characters_of(text):
    """Keep Unicode letters, marks and numbers without spaces or punctuation."""
    normalized = unicodedata.normalize("NFKC", text).casefold()
    return [char for char in normalized if unicodedata.category(char)[0] in "LMN"]


def edit_distance(reference, hypothesis):
    previous = list(range(len(hypothesis) + 1))
    for i, ref_word in enumerate(reference, start=1):
        current = [i] + [0] * len(hypothesis)
        for j, hyp_word in enumerate(hypothesis, start=1):
            cost = 0 if ref_word == hyp_word else 1
            current[j] = min(previous[j] + 1, current[j - 1] + 1, previous[j - 1] + cost)
        previous = current
    return previous[-1]


# ---------------------------------------------------------------- translation

def chrf(reference, hypothesis, max_n=6, beta=2.0):
    """Character n-gram F-score, the sentence-level chrF of Popović 2015.

    Recall is weighted beta times precision: a translation that drops half the
    sentence should score far worse than one that adds a word.
    """
    reference = " ".join(reference.split())
    hypothesis = " ".join(hypothesis.split())
    if not reference or not hypothesis:
        return 0.0

    precisions, recalls = [], []
    for n in range(1, max_n + 1):
        ref_grams = ngrams(reference, n)
        hyp_grams = ngrams(hypothesis, n)
        if not ref_grams or not hyp_grams:
            continue
        overlap = sum(min(count, ref_grams.get(gram, 0)) for gram, count in hyp_grams.items())
        precisions.append(overlap / sum(hyp_grams.values()))
        recalls.append(overlap / sum(ref_grams.values()))

    if not precisions:
        return 0.0
    precision = sum(precisions) / len(precisions)
    recall = sum(recalls) / len(recalls)
    if precision + recall == 0:
        return 0.0
    return (1 + beta**2) * precision * recall / (beta**2 * precision + recall)


def ngrams(text, n):
    counts = {}
    for i in range(len(text) - n + 1):
        gram = text[i:i + n]
        counts[gram] = counts.get(gram, 0) + 1
    return counts


def cyrillic_ratio(text):
    letters = [c for c in text if c.isalpha()]
    if not letters:
        return 0.0
    return sum(1 for c in letters if "Ѐ" <= c <= "ӿ") / len(letters)


# ---------------------------------------------------------------------- input

PHRASE = re.compile(r"SELFTEST phrase t=([\d.]+) \[(\d+) ms\] (.*)")
PARTIAL = re.compile(r"SELFTEST partial t=([\d.]+) \[\d+ ms\] (.*?) \| (.*)")
UNIT = re.compile(r"SELFTEST unit t=([\d.]+) line=(\d+) (.*)")
# A row is translated in segments, so a translation is identified by its row
# and its place in it.
TRANSLATING = re.compile(r"SELFTEST translating t=([\d.]+) line=(\d+)\.(\d+) (.*)")
TRANSLATED = re.compile(
    r"SELFTEST translated t=([\d.]+) line=(\d+)\.(\d+) \[(\d+) ms to first word, (\d+) ms total\] (.*?)  ->  (.*)"
)
# Older logs did not carry the line number on a finished translation.
TRANSLATED_OLD = re.compile(
    r"SELFTEST translated t=([\d.]+) \[(\d+) ms to first word, (\d+) ms total\] (.*?)  ->  (.*)"
)
RESULT = re.compile(
    r"^SELFTEST result phrases=.*? dropped=(\d+)\b(.*)"
)
DOWNSTREAM_LOSS = re.compile(r"\b(downstream_dropped_(?:blocks|samples))=(\d+)\b")
STARTUP = re.compile(r"^SELFTEST recognition startup model_load_ms=(\d+) injected_delay_ms=(\d+)\b")
CAPTURE_STARTUP = re.compile(r"^SELFTEST capture startup start_ms=(\d+) sample_rate=(\d+) channels=(\d+)")
RESAMPLE = re.compile(r"^SELFTEST resample calls=(\d+) total_us=(\d+) max_us=(\d+)")
MT_STARTUP = re.compile(r"translation worker ready, model loaded in (\d+) ms\b")
MT_QUEUE = re.compile(r"\btranslation queue_ms=(\d+) line=\d+\.\d+\b")
VAD_PASS = re.compile(r"whisper_vad_detect_speech: vad time = ([\d.]+) ms\b")
VAD_REUSE = re.compile(r"whisper_vad_detect_speech: reused (\d+) of (\d+) VAD chunks\b")
ASR_LOG = re.compile(r"^\[.*\b(DEBUG|INFO|WARN)\s+\S+::asr\]\s+(.*)")
INFERENCE = re.compile(r"^inference=(\d+)ms\b")
SKIPPED_SEGMENT = re.compile(r"^translation is behind; skipped segment \d+\.\d+\b")
SKIPPED_TOTAL = re.compile(r"^SELFTEST translation skips=(\d+)\b")
TRANSLATION_TARGET = re.compile(r"^SELFTEST translate model=\S+ target=(\S+)")


def read_log(path):
    phrases, units, translating, translated = [], [], {}, []
    partial_times = []
    asr_passes, vad_passes, vad_wall, mt_queues = [], [], [], []
    diagnostics = {}
    native_events, frames = {}, {}
    skipped_total = None
    vad_total = 0.0
    vad_reused, vad_chunks = 0, 0
    for line in open(path, errors="replace"):
        if line.startswith(("PERF event ", "PERF frame ")):
            _, kind, data = line.split(" ", 2)
            record = json.loads(data)
            key = (record["stage"], record["line"], record.get("seq"))
            if kind == "event":
                native_events.setdefault(key, record["timing"])
            else:
                frames.setdefault(key, record)
        elif line.startswith("SELFTEST unpaced PCM"):
            diagnostics["pcm_replay"] = True
        elif match := SKIPPED_TOTAL.match(line):
            skipped_total = int(match.group(1))
        elif match := TRANSLATION_TARGET.match(line):
            diagnostics["target_language"] = match.group(1)
        elif match := PHRASE.search(line):
            phrases.append((float(match.group(1)), int(match.group(2)), match.group(3)))
        elif match := PARTIAL.search(line):
            if match.group(2).strip() or match.group(3).strip():
                partial_times.append(float(match.group(1)))
        elif match := UNIT.search(line):
            units.append((float(match.group(1)), int(match.group(2)), match.group(3)))
        elif match := TRANSLATING.search(line):
            key = (int(match.group(2)), int(match.group(3)))
            translating.setdefault(key, float(match.group(1)))
        elif match := TRANSLATED.search(line):
            translated.append({
                "t": float(match.group(1)),
                "line": (int(match.group(2)), int(match.group(3))),
                "first_word_ms": int(match.group(4)),
                "total_ms": int(match.group(5)),
                "source": match.group(6),
                "text": match.group(7),
            })
        elif match := TRANSLATED_OLD.search(line):
            translated.append({
                "t": float(match.group(1)),
                "line": (len(translated), 0),
                "first_word_ms": int(match.group(2)),
                "total_ms": int(match.group(3)),
                "source": match.group(4),
                "text": match.group(5),
            })
        elif match := RESULT.match(line):
            diagnostics["capture_dropped_samples"] = int(match.group(1))
            for key, value in DOWNSTREAM_LOSS.findall(match.group(2)):
                diagnostics[key] = int(value)
        elif match := STARTUP.match(line):
            diagnostics["recognition_model_load_ms"] = int(match.group(1))
            diagnostics["recognition_injected_delay_ms"] = int(match.group(2))
        elif match := CAPTURE_STARTUP.match(line):
            for key, value in zip(("capture_start_ms", "capture_sample_rate", "capture_channels"), match.groups()):
                diagnostics[key] = int(value)
        elif match := RESAMPLE.match(line):
            for key, value in zip(("resample_calls", "resample_total_us", "resample_max_us"), match.groups()):
                diagnostics[key] = int(value)
        elif match := MT_STARTUP.search(line):
            diagnostics["translation_model_load_ms"] = int(match.group(1))
        elif match := MT_QUEUE.search(line):
            mt_queues.append(int(match.group(1)))
        elif match := VAD_PASS.search(line):
            # whisper.cpp reports the accumulated VAD time on every call.
            total = float(match.group(1))
            vad_passes.append(round(total - vad_total, 2) if total >= vad_total else total)
            vad_total = total
        elif match := VAD_REUSE.search(line):
            vad_reused += int(match.group(1))
            vad_chunks += int(match.group(2))
        elif match := ASR_LOG.match(line):
            level, message = match.groups()
            diagnostics.setdefault("translation_skipped_segments", 0)
            if level == "DEBUG" and (match := INFERENCE.match(message)):
                asr_passes.append(int(match.group(1)))
            elif level == "DEBUG" and message.startswith("vad_elapsed_us="):
                vad_wall.append(int(message.removeprefix("vad_elapsed_us=")) / 1000)
            elif level == "WARN" and SKIPPED_SEGMENT.match(message):
                diagnostics["translation_skipped_segments"] += 1
    for stage, passes in (
        ("asr_pass", asr_passes), ("vad_pass", vad_passes), ("vad_wall", vad_wall), ("mt_queue", mt_queues)
    ):
        if passes:
            diagnostics.update(stage_timings(stage, passes))
    if vad_chunks:
        diagnostics["vad_reused_chunks"] = vad_reused
        diagnostics["vad_chunks"] = vad_chunks
    if skipped_total is not None:
        diagnostics["translation_skipped_segments"] = skipped_total
    diagnostics.update(performance_statistics(native_events, frames))
    text_times = partial_times + [time for time, _, text in phrases if text.strip()]
    # The self-test emits 0.00 for text received before its playback clock starts.
    first_asr_text = min((time for time in text_times if time > 0), default=None)
    if first_asr_text is not None:
        diagnostics["first_asr_text"] = first_asr_text
    return phrases, units, translating, translated, diagnostics


def median(values):
    return statistics.median(values) if values else None


def stage_timings(stage, values):
    p95 = (
        statistics.quantiles(values, n=20, method="inclusive")[18] if len(values) > 1 else values[0]
    )
    return {
        f"{stage}_count": len(values),
        f"{stage}_p50_ms": statistics.median(values),
        f"{stage}_p95_ms": p95,
        f"{stage}_total_ms": sum(values),
    }


def performance_statistics(events, frames):
    """Use each segment's own timing and ignore captions that were off-screen."""
    series = {}

    def add(name, value):
        if isinstance(value, (int, float)):
            series.setdefault(name, []).append(value)

    def delta(name, end, start):
        if isinstance(end, (int, float)) and isinstance(start, (int, float)):
            add(name, end - start)

    for (stage, line, seq), timing in events.items():
        audio_end = timing.get("audioEndMs")
        if stage == "mt_final":
            delta("audio_to_mt_queued", timing.get("queuedMs"), audio_end)
            delta("stable_to_mt_queued", timing.get("queuedMs"), timing.get("stableMs"))
            delta("mt_queue_trace", timing.get("startedMs"), timing.get("queuedMs"))
            for name in ("tokenizeMs", "prefillMs", "firstTokenMs", "decodeMs"):
                add(f"mt_worker_{name[:-2]}", (timing.get("worker") or {}).get(name))
            if ("mt_first", line, seq) not in events:
                delta("audio_to_mt_first_event", timing.get("firstVisibleMs"), audio_end)
        stamp = timing.get({"mt_first": "firstVisibleMs", "mt_final": "finishedMs"}.get(stage, "emittedMs"))
        delta(f"audio_to_{stage}_event", stamp, audio_end)

    for (stage, line, seq), frame in frames.items():
        timing = events.get((stage, line, seq), {})
        if not timing and stage == "mt_first":
            timing = events.get(("mt_final", line, seq), {})
        field = {"mt_first": "firstVisibleMs", "mt_final": "finishedMs"}.get(stage, "emittedMs")
        stamp = frame.get("eventAtMs", timing.get(field))
        audio_end = frame.get("audioEndMs", timing.get("audioEndMs"))
        delta(f"audio_to_{stage}_frame", frame.get("frameAtMs"), audio_end)
        delta(f"{stage}_ipc", frame.get("receivedAtMs"), stamp)
        delta(f"{stage}_dom", frame.get("domAtMs"), frame.get("receivedAtMs"))
        delta(f"{stage}_frame_wait", frame.get("frameAtMs"), frame.get("domAtMs"))
        add("webview_clock_error", frame.get("clockErrorMs"))

    return {key: value for stage, values in series.items() for key, value in stage_timings(stage, values).items()}


# --------------------------------------------------------------------- timing

def spoken_estimate(reference, hypothesis_lines, duration):
    """When each line finished being spoken.

    Position in the *reference* is what maps onto time, not position in the
    hypothesis. Measuring against the hypothesis instead looks reasonable and
    is a trap: a run that dropped a third of the words spreads the rest over
    the whole clip and scores as though it were fast.

    The fixtures are synthesised at a constant rate, so a reference word index
    converts to a time directly. A caption's words are matched forward through
    the reference, and words the recognizer lost simply advance the cursor.
    """
    estimates, cursor = [], 0
    for text in hypothesis_lines:
        for word in words_of(text):
            window = reference[cursor:cursor + LOOKAHEAD]
            if word in window:
                cursor += window.index(word) + 1
        estimates.append(min(cursor, len(reference)) / len(reference) * duration)
    return estimates


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("name")
    parser.add_argument("log")
    parser.add_argument("--fixtures", default=FIXTURES)
    parser.add_argument("--json", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    name = args.name

    manifest_path = os.path.join(args.fixtures, "manifest.json")
    metadata = {}
    if os.path.exists(manifest_path):
        with open(manifest_path, encoding="utf-8") as manifest:
            metadata = next((entry for entry in json.load(manifest) if entry["name"] == name), {})
    metric = metadata.get("metric")
    tokenize = unicode_words if metric == "wer" else words_of
    with open(os.path.join(args.fixtures, f"{name}.txt"), encoding="utf-8") as transcript:
        reference_text = transcript.read()
    reference = tokenize(reference_text)
    russian_path = os.path.join(args.fixtures, f"{name}.ru.txt")
    russian = ""
    if os.path.exists(russian_path):
        with open(russian_path, encoding="utf-8") as translation:
            russian = translation.read().strip()
    with wave.open(os.path.join(args.fixtures, f"{name}.wav")) as clip:
        duration = clip.getnframes() / clip.getframerate()

    phrases, units, translating, translated, diagnostics = read_log(args.log)
    if diagnostics.get("target_language", "ru") != "ru":
        russian = ""

    hypothesis_text = " ".join(text for _, _, text in phrases)
    hypothesis = tokenize(hypothesis_text)
    errors = edit_distance(reference, hypothesis)
    reference_chars = characters_of(reference_text)
    if not reference_chars:
        parser.error(f"{name}: reference has no letters or numbers")
    char_errors = edit_distance(reference_chars, characters_of(hypothesis_text))
    result = {
        "clip": name,
        "wer": errors / len(reference) if metric != "cer" and reference else None,
        "cer": char_errors / len(reference_chars),
        "lines": len(phrases),
        "words": len(hypothesis),
        "inference_ms_median": median([ms for _, ms, _ in phrases]),
    }

    # Every translated unit joined back together: the reader sees a stream, and
    # what matters is whether the whole stream says what the speaker said.
    joined = " ".join(item["text"] for item in translated).strip()
    if russian:
        result["chrf"] = chrf(russian, joined)
        result["cyrillic"] = cyrillic_ratio(joined)
    result["translated_units"] = len(translated)
    result["translation_ms_median"] = median([item["total_ms"] for item in translated])
    result["first_word_ms_median"] = median([item["first_word_ms"] for item in translated])
    if translated:
        result.update(stage_timings("mt_unit", [item["total_ms"] for item in translated]))
        result.update(stage_timings("mt_first_word", [item["first_word_ms"] for item in translated]))

    # End-to-end: from the moment a line finished being spoken to the moment its
    # first translated word was on screen. This is the number the reader feels.
    spoken = []
    if reference and metadata.get("estimate_spoken", True) and not diagnostics.get("pcm_replay"):
        spoken = spoken_estimate(reference, [text for _, _, text in phrases], duration)
    asr_lag = [t - estimate for (t, _, _), estimate in zip(phrases, spoken)]
    result["asr_lag_median"] = median(asr_lag)

    # Translation units may be finer than caption lines, so a unit is timed
    # against the caption whose text contains it.
    e2e_first, e2e_full = [], []
    for item in translated:
        estimate = spoken_for(item["source"], phrases, spoken) if spoken else None
        if estimate is None:
            continue
        start = translating.get(item["line"], item["t"])
        e2e_first.append(start - estimate)
        e2e_full.append(item["t"] - estimate)
    result["e2e_first_word_median"] = median(e2e_first)
    result["e2e_complete_median"] = median(e2e_full)

    # Three numbers that need no alignment at all, and so carry none of its
    # guesswork: the clock starts when playback starts and the clip length is
    # known exactly.
    shown = dict(translating)
    for item in translated:
        shown.setdefault(item["line"], item["t"])
    starts = sorted(shown.values())
    result["first_subtitle"] = starts[0] if starts else None
    result["refresh_median"] = median([b - a for a, b in zip(starts, starts[1:])])
    result["tail_lag"] = (
        translated[-1]["t"] - duration if translated and not diagnostics.get("pcm_replay") else None
    )
    result.update(diagnostics)

    print(json.dumps(result, ensure_ascii=False))

    out = sys.stderr
    if result["wer"] is not None:
        print(f"  {name}: WER {result['wer'] * 100:.1f}%  "
              f"({errors} errors in {len(reference)} words, {len(phrases)} lines)", file=out)
    print(f"  {name}: CER {result['cer'] * 100:.1f}%  "
          f"({char_errors} errors in {len(reference_chars)} characters)", file=out)
    if russian:
        print(f"  chrF {result['chrf'] * 100:.1f}  cyrillic {result['cyrillic'] * 100:.0f}%  "
              f"units {len(translated)}", file=out)
    details = []
    if "first_asr_text" in diagnostics:
        details.append(f"first ASR text {diagnostics['first_asr_text']:.2f} s")
    if "asr_pass_count" in diagnostics:
        details.append(
            f"ASR passes {diagnostics['asr_pass_count']} "
            f"(p50 {diagnostics['asr_pass_p50_ms']:.1f} ms, "
            f"p95 {diagnostics['asr_pass_p95_ms']:.1f} ms)"
        )
    if "vad_pass_count" in diagnostics:
        details.append(
            f"VAD passes {diagnostics['vad_pass_count']}"
            f" (p50 {diagnostics['vad_pass_p50_ms']:.1f} ms, p95 {diagnostics['vad_pass_p95_ms']:.1f} ms)"
        )
    for name in ("audio_to_mt_queued", "audio_to_mt_first_event", "audio_to_mt_first_frame"):
        if f"{name}_p50_ms" in diagnostics:
            details.append(f"{name} p50 {diagnostics[f'{name}_p50_ms']:.1f} ms")
    for key in ("capture_dropped_samples", "downstream_dropped_blocks", "downstream_dropped_samples",
                "recognition_model_load_ms", "recognition_injected_delay_ms", "translation_model_load_ms",
                "translation_skipped_segments"):
        if key in diagnostics:
            details.append(f"{key}={diagnostics[key]}")
    if details:
        print("  " + "  ".join(details), file=out)
    for t, ms, text in phrases:
        print(f"    ASR  t={t:6.2f} [{ms:4d} ms] {text}", file=out)
    for item in translated:
        start = translating.get(item["line"])
        began = f"{start:6.2f}" if start is not None else "     -"
        print(f"    MT   t={item['t']:6.2f} (first word t={began}) {item['text']}", file=out)
    return 0


def spoken_for(source, phrases, spoken):
    """The estimated end time of the caption a translation unit came from."""
    needle = " ".join(words_of(source))
    if not needle:
        return None
    for (_, _, text), estimate in zip(phrases, spoken):
        if needle in " ".join(words_of(text)):
            return estimate
    return spoken[-1] if spoken else None


if __name__ == "__main__":
    sys.exit(main())
