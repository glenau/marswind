# Tests

Rust unit tests cover the audio ring, resampler, word agreement, sentence
boundaries and model catalog. Build the translation sidecar first on a fresh
checkout and after changing the worker.

```bash
npm run build:sidecar
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path translator/Cargo.toml
```

The shell and Python 3 harnesses play fixtures through the macOS system output
and capture them through the app's normal audio path. Use a signed app bundle
with system audio recording permission. Recognition requires Whisper and
Silero VAD. Translation needs an additional model.

```bash
npm run dev:macos
```

Quit the app window opened by the build before starting the harness. Set
`MARSWIND_BIN` to the executable inside `Marswind.app/Contents/MacOS/` to test a
signed release or a bundle built with a custom `CARGO_TARGET_DIR`. The pipeline
harness stores self-test history next to the logs. Set
`MARSWIND_SELFTEST_HISTORY_DIR` to use another directory.

## Capture fidelity

```bash
tests/run-capture.sh
```

The capture test plays a 440 Hz reference tone and checks the resulting
recording's peak amplitude, frequency and harmonic energy.

## Recognition accuracy

```bash
tests/run-asr.sh
tests/run-asr.sh --runs 5 news-bulletin
tests/run-asr.sh --model small
```

The harness measures word error rate (WER) and compares the median of three runs
per clip by default with the limits in the
[fixture manifest](fixtures/manifest.json). Live capture timing changes the
recognition windows between runs. Use repeated runs to evaluate small changes.

## Pipeline benchmarks

```bash
RUST_LOG=info,marswind_lib::asr=debug,marswind_lib::translate=debug \
  MARSWIND_SELFTEST_LANGUAGE=auto \
  tests/run-pipeline.sh --profile --runs 3 --label qwen \
  --out /tmp/marswind-qwen

RUST_LOG=info,marswind_lib::asr=debug,marswind_lib::translate=debug \
  MARSWIND_SELFTEST_LANGUAGE=auto \
  tests/run-pipeline.sh --profile --runs 3 --mt-model hy-mt3-1.8b-q4 \
  --label hy --out /tmp/marswind-hy

python3 tests/report.py /tmp/marswind-qwen /tmp/marswind-hy
```

By default, the script runs each clip once, using Whisper Large v3 Turbo Q5_0
and Qwen3 4B Instruct Q4_K_M with fixed English input and Russian output.
`--model` and `--mt-model` accept catalog IDs. To supply candidate weight
files, use `MARSWIND_SELFTEST_ASR_MODEL_PATH` or
`MARSWIND_SELFTEST_MT_MODEL_PATH`. For a controlled comparison, keep the app
build, fixtures, language setting and other GPU load consistent. Record cold
loads separately from warm runs. [Measured results](../docs/PERFORMANCE.md)

The harness reports WER, character error rate (CER) and, for translation,
chrF against a single Russian reference. chrF is a character n-gram score and
can vary with phrasing. Timings use events emitted for the interface.

| Column | Measures |
| --- | --- |
| `1st ASR` | Playback start to the first nonempty recognition event |
| `1st sub` | Playback start to the first translation update |
| `refresh` | Median interval between the first updates of consecutive translated segments |
| `MT 1st` | Median time from a translation request to its first visible text |
| `tail` | Clip end to the final translation completion |
| `e2e 1st` / `e2e all` | Estimated end of source speech to the first or final translation update |

The `e2e` estimates align recognized words with the reference transcript and
use the assumption that synthetic speech has a roughly constant rate. The
score JSON includes model loading, dropped samples at capture and at 16 kHz,
translation skips, and stage timings when available. ASR debug logs include
Whisper encoder frames, VAD call time and reused chunks. `--profile` adds audio
resampling timing and a `*.profile` JSON file per run with separate app and
worker CPU and RSS samples and whole-device GPU activity when available.

Profiled runs also report the time from the model's estimated end of each
recognized audio segment to queueing, the first translation event, and the
first WebView frame estimate. The audio clock is anchored to delivery of
resampled samples. A visible caption records event receipt, DOM update, and
the following frame opportunity, with browser clock uncertainty. Keep the
transcript visible for frame samples. Hidden or off-screen rows leave backend
timings only. Worker timings distinguish prompt tokenization, prefill, and
generation. The structured `PERF` records contain timings and identifiers.
The self-test logs and saved history also contain the recognized and
translated text.

For faster comparisons, `--pcm` feeds mono signed 16-bit, 16 kHz WAV files
straight to recognition in fixed blocks and appends two seconds of silence.
It uses the same recognition and translation logic without real-time playback.
Use it to compare output and work performed. Measure user-facing timing with
live Core Audio playback.

| Self-test setting | Comparison |
| --- | --- |
| `MARSWIND_SELFTEST_FLASH_ATTENTION=0` or `1` | Disable or enable Flash Attention |
| `MARSWIND_SELFTEST_AUDIO_CONTEXT=full` | Use Whisper's full encoder context |
| `MARSWIND_SELFTEST_AUDIO_CONTEXT=conservative`, `balanced` or `compact` | Force a shorter context on a build without Core ML |
| `MARSWIND_SELFTEST_VAD_PREFIX=0` | Disable CPU VAD prefix reuse on Apple Silicon |
| `MARSWIND_SELFTEST_MT_GPU_LAYERS=0` | Use CPU-only translation |
| `MARSWIND_SELFTEST_SEGMENTS=early` or `legacy` | Compare experimental earlier punctuation boundaries with the standard segment policy |
| `MARSWIND_SELFTEST_FLUSH_MS=500` | Compare a shorter end-of-phrase pause with the standard 700 ms |
| `MARSWIND_SELFTEST_COMPACT_ASR=1` | Compare experimental grapheme recognition units in scripts written without spaces |
| `MARSWIND_SELFTEST_MT_RETAIN=0` | Disable keeping an idle translation worker between sessions |

Explicit shortened contexts bypass the normal Auto language check. In normal
operation, the standard Metal build on Apple Silicon uses the shorter context
with either Turbo model for English and retries with the full context when a
shortened pass detects another language. Core ML uses the full context.

### Translation replay

Replay reference text with the bundled translation worker and verified
GGUFs to compare models on identical inputs. Pass `--live-log CLIP=LOG` for each
completed pipeline log to replay the recognized segments instead. The report
keeps the requests, output, first visible text time and completion latency.

```bash
python3 tests/run-translation.py \
  --worker /path/to/Marswind.app/Contents/MacOS/marswind-translator \
  --model qwen=/path/to/qwen.gguf --model hy=/path/to/hy.gguf \
  --runs 3 --out /tmp/marswind-replay
```

### Startup audio

Use an explicit recognition delay to measure whether opening audio remains
available when the model starts reading. The log reports model loading and the
injected delay separately. Check the first recognized phrase against the
start of the fixture and check both audio drop counters. Omit the delay to
measure normal startup. Each run starts a fresh process, and filesystem caches
can remain warm across runs.

For back-to-back translation starts in one process, run the signed executable
with `MARSWIND_SELFTEST=mt-restart`. It submits the same request in each session
and compares the output and time from start to completion. Repeat with
`MARSWIND_SELFTEST_MT_RETAIN=0` as a control.

```bash
MARSWIND_SELFTEST_ASR_DELAY_MS=8000 MARSWIND_SELFTEST_LANGUAGE=en \
  tests/run-pipeline.sh --asr-only --label startup --runs 3 \
  --out /tmp/marswind-startup news-bulletin
```

## Fixtures

| Clip | Coverage |
| --- | --- |
| `news-bulletin` | Clear speech at broadcast pace |
| `named-entities` | Proper nouns, numbers and dates |
| `fast-conversational` | Fast speech, long sentences and few pauses |
| `two-speakers` | Alternating voices |
| `tone-440` | Capture fidelity |

The speech clips use macOS synthesized English and human Russian reference
translations. To regenerate them, update the
[manifest](fixtures/manifest.json) and corresponding transcripts, then run
`tests/generate-fixtures.sh` with the voices in the manifest installed.

## Real multilingual speech

The optional corpus covers Welsh speech, Welsh–English switches and Japanese
speech. The fetch script verifies the recordings and writes the fixtures
outside the checkout when given the output directory below. The
[source manifest](quality-corpus.json) lists licenses, credits and edits.

```bash
python3 tests/fetch-quality-fixtures.py --out /tmp/marswind-quality
MARSWIND_SELFTEST_LANGUAGE=auto tests/run-pipeline.sh --asr-only \
  --fixtures /tmp/marswind-quality --runs 3 --label auto \
  --out /tmp/marswind-quality-auto
```

Add `--clip NAME` to fetch a single case and pass its name to the pipeline
script. To compare Auto with fixed Japanese, run again with
`MARSWIND_SELFTEST_LANGUAGE=ja` and `japanese-audiobook-long`. The corpus uses
CER for Japanese and also reports Unicode WER for Welsh. Word-position timing
is disabled for these variable-rate recordings.

The stress fixtures use the clean primary transcript as the reference. Signal
ratios are measured across the full clip.

| Variant | Added signal |
| --- | --- |
| `welsh-english-overlap` | Welsh speech at +6 dB speech-to-interference ratio |
| `japanese-audiobook-music` | Generated music at +10 dB signal-to-noise ratio |
| `japanese-audiobook-street` | Berlin traffic at +10 dB signal-to-noise ratio, decoded with `afconvert` |

The street mix retains the traffic recording's CC BY-SA 4.0 terms on
redistribution.
