#!/usr/bin/env python3
"""Turns the JSON scores in a run directory into one table.

Usage: report.py <directory> [<directory> ...]

With several directories the columns are grouped by label, which is how a
change is judged: the same clips, before and after.
"""
import glob
import json
import os
import statistics
import sys


def median(values):
    values = [v for v in values if v is not None]
    return statistics.median(values) if values else None


def load(directory):
    runs = {}
    failed = False
    for path in sorted(glob.glob(os.path.join(directory, "*.json"))):
        try:
            with open(path) as handle:
                score = json.load(handle)
            clip = score["clip"]
            suffix = "-" + clip
            stem = os.path.splitext(os.path.basename(path))[0]
            label_and_clip, _, run = stem.rpartition("-")
            if not run.isdigit() or not label_and_clip.endswith(suffix):
                raise ValueError(f"expected a filename ending in {suffix}-<run>.json")
            if not any(isinstance(score.get(key), (int, float)) for key in ("wer", "cer")):
                raise ValueError("expected a numeric WER or CER")
        except (OSError, ValueError, TypeError, KeyError) as error:
            print(f"{path}: could not read score ({error})", file=sys.stderr)
            failed = True
            continue
        label = label_and_clip[:-len(suffix)]
        runs.setdefault((label, clip), []).append(score)
    return runs, failed


def spread(values):
    """Every WER behind a median. One number hides how wide the range is, and on
    this corpus the range is the story."""
    if len(values) < 2:
        return ""
    return "   (" + ", ".join(f"{value * 100:.1f}%" for value in sorted(values)) + ")"


def cell(value, scale=1.0, unit="", width=7):
    if value is None:
        return "-".rjust(width)
    return f"{value * scale:.1f}{unit}".rjust(width)


def main():
    runs = {}
    failed = False
    for directory in sys.argv[1:]:
        loaded, directory_failed = load(directory)
        failed |= directory_failed
        for key, scores in loaded.items():
            runs.setdefault(key, []).extend(scores)

    if not runs:
        print("no scores found")
        return 1

    header = (
        f"{'LABEL':<10} {'CLIP':<20} {'WER':>7} {'CER':>7} {'chrF':>7} {'1st ASR':>8} {'1st sub':>8} "
        f"{'refresh':>8} {'MT 1st':>8} {'tail':>8} {'e2e 1st':>8} {'e2e all':>8} {'units':>6}"
    )
    print(header)
    print("-" * len(header))

    for (label, clip), scores in sorted(runs.items()):
        units = median([s.get("translated_units") for s in scores])
        word_errors = [s["wer"] for s in scores if s.get("wer") is not None]
        print(
            f"{label:<10} {clip:<20} "
            f"{cell(median(word_errors), 100, '%')} "
            f"{cell(median([s.get('cer') for s in scores]), 100, '%')} "
            f"{cell(median([s.get('chrf') for s in scores]), 100)} "
            f"{cell(median([s.get('first_asr_text') for s in scores]), 1, 's', 8)} "
            f"{cell(median([s.get('first_subtitle') for s in scores]), 1, 's', 8)} "
            f"{cell(median([s.get('refresh_median') for s in scores]), 1, 's', 8)} "
            f"{cell(median([s.get('first_word_ms_median') for s in scores]), 0.001, 's', 8)} "
            f"{cell(median([s.get('tail_lag') for s in scores]), 1, 's', 8)} "
            f"{cell(median([s.get('e2e_first_word_median') for s in scores]), 1, 's', 8)} "
            f"{cell(median([s.get('e2e_complete_median') for s in scores]), 1, 's', 8)} "
            f"{units if units is not None else '-':>6}"
            + spread(word_errors)
        )

    for label in sorted({label for label, _ in runs}):
        scores = [s for (l, _), group in runs.items() if l == label for s in group]
        print(
            f"\n{label}: WER median {cell(median([s.get('wer') for s in scores]), 100, '%', 0)}, "
            f"CER median {cell(median([s.get('cer') for s in scores]), 100, '%', 0)}, "
            f"chrF median {cell(median([s.get('chrf') for s in scores]), 100, width=0)}, "
            f"first ASR text {cell(median([s.get('first_asr_text') for s in scores]), 1, 's', 0)}, "
            f"first subtitle {cell(median([s.get('first_subtitle') for s in scores]), 1, 's', 0)}, "
            f"refresh {cell(median([s.get('refresh_median') for s in scores]), 1, 's', 0)}, "
            f"line to first translated word "
            f"{cell(median([s.get('first_word_ms_median') for s in scores]), 0.001, 's', 0)}"
        )
        load_ms = median([score.get("recognition_model_load_ms") for score in scores])
        injected_ms = median([score.get("recognition_injected_delay_ms") for score in scores])
        capture_loss = median([score.get("capture_dropped_samples") for score in scores])
        downstream_samples = median([score.get("downstream_dropped_samples") for score in scores])
        downstream_blocks = median([score.get("downstream_dropped_blocks") for score in scores])
        if load_ms is not None:
            print(f"  Whisper model load {load_ms} ms, injected delay {injected_ms} ms")
        if downstream_samples is not None:
            print(f"  Dropped samples: {capture_loss} at capture, {downstream_samples} at 16 kHz")
        elif downstream_blocks is not None:
            print(f"  Dropped audio: {capture_loss} capture samples, {downstream_blocks} downstream blocks")
        for key, description in (
            ("audio_to_mt_queued", "Source end to queued translation"),
            ("audio_to_mt_first_event", "Source end to first translation event"),
            ("audio_to_mt_first_frame", "Source end to first translation frame estimate"),
        ):
            p50 = median([score.get(f"{key}_p50_ms") for score in scores])
            p95 = median([score.get(f"{key}_p95_ms") for score in scores])
            if p50 is not None and p95 is not None:
                print(f"  {description}, median run p50/p95 {p50:.0f}/{p95:.0f} ms")
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
