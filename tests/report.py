#!/usr/bin/env python3
"""Turns the JSON scores in a run directory into one table.

Usage: report.py <directory> [<directory> ...]

With several directories the columns are grouped by label, which is how a
change is judged: the same clips, before and after.
"""
import glob
import json
import os
import sys


def median(values):
    values = [v for v in values if v is not None]
    if not values:
        return None
    ordered = sorted(values)
    return ordered[len(ordered) // 2]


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
            if not isinstance(score["wer"], (int, float)):
                raise ValueError("expected a numeric WER")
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
        f"{'LABEL':<10} {'CLIP':<20} {'WER':>7} {'chrF':>7} {'1st sub':>8} "
        f"{'refresh':>8} {'wait':>8} {'tail':>8} {'e2e 1st':>8} {'e2e all':>8} {'units':>6}"
    )
    print(header)
    print("-" * len(header))

    for (label, clip), scores in sorted(runs.items()):
        units = median([s.get("translated_units") for s in scores])
        print(
            f"{label:<10} {clip:<20} "
            f"{cell(median([s['wer'] for s in scores]), 100, '%')} "
            f"{cell(median([s.get('chrf') for s in scores]), 100)} "
            f"{cell(median([s.get('first_subtitle') for s in scores]), 1, 's', 8)} "
            f"{cell(median([s.get('refresh_median') for s in scores]), 1, 's', 8)} "
            f"{cell(median([s.get('first_word_ms_median') for s in scores]), 0.001, 's', 8)} "
            f"{cell(median([s.get('tail_lag') for s in scores]), 1, 's', 8)} "
            f"{cell(median([s.get('e2e_first_word_median') for s in scores]), 1, 's', 8)} "
            f"{cell(median([s.get('e2e_complete_median') for s in scores]), 1, 's', 8)} "
            f"{units if units is not None else '-':>6}"
            + spread([s["wer"] for s in scores])
        )

    for label in sorted({label for label, _ in runs}):
        scores = [s for (l, _), group in runs.items() if l == label for s in group]
        print(
            f"\n{label}: WER median {cell(median([s['wer'] for s in scores]), 100, '%', 0)}, "
            f"chrF median {cell(median([s.get('chrf') for s in scores]), 100, width=0)}, "
            f"first subtitle {cell(median([s.get('first_subtitle') for s in scores]), 1, 's', 0)}, "
            f"refresh {cell(median([s.get('refresh_median') for s in scores]), 1, 's', 0)}, "
            f"line to first translated word "
            f"{cell(median([s.get('first_word_ms_median') for s in scores]), 0.001, 's', 0)}"
        )
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
