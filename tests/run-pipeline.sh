#!/usr/bin/env bash
#
# The whole chain against the fixture corpus: capture, recognition, translation.
#
# Each clip is played through the system output and comes back through the real
# pipeline, so this measures what a user gets. Recognition is scored with word
# error rate, translation with chrF against a reference Russian translation, and
# both are timed against an estimate of when each line was spoken.
#
# Recognition varies run to run - see tests/README.md - so a single run is a
# smoke test and a moved median across several runs is a result.
#
# Usage: tests/run-pipeline.sh [--model ID] [--mt-model ID] [--runs N]
#                              [--label NAME] [--out DIR] [--fixtures DIR]
#                              [--asr-only] [--profile] [--pcm] [name ...]

set -uo pipefail

cd "$(dirname "$0")/.." || exit 1

MODEL=${MARSWIND_TEST_MODEL:-large-v3-turbo-q5_0}
MT_MODEL=${MARSWIND_TEST_MT_MODEL:-qwen3-4b-instruct-q4}
RUNS=1
LABEL=run
OUT=""
FIXTURES=tests/fixtures
MODE=pipeline
PROFILE=0
PCM=0
names=()

while [ $# -gt 0 ]; do
	case "$1" in
	--model) MODEL=$2; shift 2 ;;
	--mt-model) MT_MODEL=$2; shift 2 ;;
	--runs) RUNS=$2; shift 2 ;;
	--label) LABEL=$2; shift 2 ;;
	--out) OUT=$2; shift 2 ;;
	--fixtures) FIXTURES=$2; shift 2 ;;
	--asr-only) MODE=asr; shift ;;
	--profile) PROFILE=1; shift ;;
	--pcm) PCM=1; shift ;;
	*) names+=("$1"); shift ;;
	esac
done

if [[ ! "$RUNS" =~ ^[1-9][0-9]*$ ]]; then
	echo "--runs expects a positive integer" >&2
	exit 1
fi
if [[ "$LABEL" == */* ]]; then
	echo "--label cannot contain a slash" >&2
	exit 1
fi

BIN=${MARSWIND_BIN:-src-tauri/target/debug/bundle/macos/Marswind.app/Contents/MacOS/marswind}
if [ ! -x "$BIN" ]; then
	echo "No app bundle at $BIN"
	echo "Build and sign one first: npm run dev:macos"
	exit 1
fi

if [ ${#names[@]} -eq 0 ]; then
	fixtures=$(python3 -c "
import json, sys
with open(sys.argv[1], encoding='utf-8') as manifest:
    print(' '.join(entry['name'] for entry in json.load(manifest)))
" "$FIXTURES/manifest.json") || exit 1
	IFS=' ' read -r -a names <<< "$fixtures"
fi

OUT=${OUT:-$(mktemp -d)}
mkdir -p -- "$OUT" || exit 1
echo "logs in $OUT"

failures=0
run_numbers=$(seq 1 "$RUNS") || exit 1
for name in "${names[@]}"; do
	if [[ "$name" == */* ]]; then
		echo "$name: expected a fixture name without a slash" >&2
		failures=$((failures + 1))
		continue
	fi
	audio="$FIXTURES/$name.wav"
	if ! seconds=$(python3 -c "
import wave, sys
with wave.open(sys.argv[1]) as w:
    print(int(w.getnframes() / w.getframerate()) + 8)
" "$audio"); then
		echo "$name: could not read fixture $audio" >&2
		failures=$((failures + 1))
		seconds=""
	fi

	for run in $run_numbers; do
		result="$OUT/$LABEL-$name-$run"
		log="$result.log"
		# An earlier score for the same run must not survive a failed rerun.
		rm -f -- "$result.json" "$result.detail" "$result.profile" || exit 1
		if [ -z "$seconds" ]; then
			continue
		fi
		app_status=0
		launcher=("$BIN")
		if [ "$PROFILE" -eq 1 ]; then
			launcher=(python3 tests/profile-pipeline.py "$result.profile" "$audio" "$BIN")
		fi
		input=("MARSWIND_SELFTEST_PLAY=$audio")
		if [ "$PCM" -eq 1 ]; then
			input=("MARSWIND_SELFTEST_PCM=$audio")
		fi
		MARSWIND_SELFTEST="$MODE:$seconds" \
			MARSWIND_SELFTEST_MODEL="$MODEL" \
			MARSWIND_SELFTEST_MT_MODEL="$MT_MODEL" \
			MARSWIND_SELFTEST_PROFILE="$PROFILE" \
			MARSWIND_SELFTEST_HISTORY_DIR="${MARSWIND_SELFTEST_HISTORY_DIR:-$OUT/history}" \
			env -u MARSWIND_SELFTEST_PLAY -u MARSWIND_SELFTEST_PCM "${input[@]}" "${launcher[@]}" >"$log" 2>&1 || app_status=$?
		if [ "$app_status" -ne 0 ] || ! grep -Fxq 'SELFTEST PASS' "$log"; then
			echo "$name run $run: self-test failed (exit $app_status, see $log)" >&2
			failures=$((failures + 1))
			continue
		fi

		if score=$(python3 tests/score.py "$name" "$log" --fixtures "$FIXTURES" 2>"$result.detail"); then
			printf '%s\n' "$score" >"$result.json" || exit 1
		else
			echo "$name run $run: scoring failed (see $result.detail)" >&2
			failures=$((failures + 1))
		fi
		cat "$result.detail" >&2
	done
done

report_status=0
python3 tests/report.py "$OUT" || report_status=$?
if [ "$failures" -gt 0 ]; then
	echo "$failures pipeline test error(s)" >&2
	exit 1
fi
exit "$report_status"
