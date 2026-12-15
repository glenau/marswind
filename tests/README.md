# Tests

Rust unit tests cover the pure logic - ring buffer, resampler, word agreement,
sentence boundaries, model catalog:

```bash
npm run build:sidecar
cargo test --manifest-path src-tauri/Cargo.toml
```

Run the first line on a fresh clone and after changes to the worker.
`src-tauri` needs the sidecar binary before Cargo can build or test the app.

Everything below is shell and `python3` with nothing but the standard library
behind it - no `pip install`, no virtualenv. The scoring is a hundred lines of
arithmetic and worth reading rather than trusting.

The scripts here cover what unit tests cannot: whether the app, running as a
real signed bundle, hears what the machine plays and turns it into the right
words. Both play audio through the system output and capture it back through
the tap, the resampler and the model - the same path a user gets.

They need a built and signed bundle:

```bash
npm run dev:macos
```

Quit the app window that the build script opens before running the harness.
The harness launches its own instance. **Capture** needs system audio recording
permission. **Recognition** also needs the selected Whisper model and Silero
VAD. **Pipeline** additionally needs the selected translation model.

Set `MARSWIND_BIN` to the full executable path inside `Marswind.app/Contents/MacOS/`
to test a signed release bundle or a build under a custom `CARGO_TARGET_DIR`.
The harness puts self-test history next to its logs. Set
`MARSWIND_SELFTEST_HISTORY_DIR` to keep that history in a different directory.

## Capture fidelity

```bash
tests/run-capture.sh
```

Plays the 440 Hz reference tone and checks the recording that comes back: same
amplitude, same frequency, no harmonics. A resampler that aliases, a downmix
that scales wrongly, or a tap that drops buffers all show up here immediately.

## Recognition accuracy

```bash
tests/run-asr.sh                      # every clip, three runs each
tests/run-asr.sh --runs 5             # more runs, tighter median
tests/run-asr.sh news-bulletin        # one clip
tests/run-asr.sh --model small        # a different model
```

Each clip is played, transcribed, and scored against its reference with word
error rate. Thresholds live in `fixtures/manifest.json`.

**Recognition is not deterministic.** The same clip scores anywhere from 5% to
35% on repeated runs - the pipeline decides when to run the model based on
arrival timing, so no two runs see the same windows. Each clip is therefore
measured several times and judged on the median, and thresholds are set well
above the median rather than at it. A single bad run means nothing; a moved
median means something.

Because of that spread, these tests catch regressions, not small improvements.
Anything under a few points of difference is noise, and needs more runs before
it means anything.

## The whole pipeline

```bash
tests/run-pipeline.sh                          # every clip, one run each
tests/run-pipeline.sh --runs 2 news-bulletin   # one clip, twice
tests/run-pipeline.sh --label after --out /tmp/after
RUST_LOG=info,marswind_lib::asr=debug,marswind_lib::translate=debug \
  tests/run-pipeline.sh --profile --runs 3 --out /tmp/profile
```

Same clips, same path, but translation runs too and one run scores everything at
once: recognition against the English reference, translation against the Russian
one, and the latency of both. Comparing a change means two directories and

```bash
python3 tests/report.py /tmp/before /tmp/after
```

Translation is scored with **chrF** - character n-gram F-score. Word-level
metrics are unusable here: Russian marks case with endings, so a correct
translation that picks a different construction scores as wrong. chrF against a
single reference still punishes an honest paraphrase, so treat it the way WER is
treated - a moved median, not a verdict.

Four of the timing columns need no reference at all, and are the ones to trust:

| Column | What it is |
|---|---|
| `1st sub` | When the first translated word reached the screen, from the start of the clip |
| `refresh` | How long the reader looks at one subtitle before the next arrives |
| `MT 1st` | From the start of a translation request to its first visible word |
| `tail` | How far past the end of the audio the last translation landed |

The two `e2e` columns estimate when each line was *spoken*, by matching its words
forward through the reference and converting the position to a time - the
fixtures are synthesised at a constant rate, so that holds. It breaks where
whisper writes "11:40" for "eleven forty", so read those columns as approximate.

The score JSON includes model startup and, when available, p50, p95 and
summed work for VAD, recognition, queue wait and translation. The `--profile`
option also times audio resampling and writes a `*.profile` JSON file per run
with sampled CPU and RSS for the app and translation worker. On macOS with
driver statistics available it records whole-device GPU activity during the
same playback interval. Use both the raw logs and profiles for comparisons.
The benchmark can take a verified candidate weight file through
`MARSWIND_SELFTEST_ASR_MODEL_PATH` or `MARSWIND_SELFTEST_MT_MODEL_PATH` even
when the catalog has no entry for that candidate.

On Apple Silicon, the regular Metal build bounds the encoder context for English
speech with either Turbo model. Set `MARSWIND_SELFTEST_AUDIO_CONTEXT=full` to compare against
Whisper's original context. The `balanced`, `conservative` and `compact`
values allow the same test to select a different size without changing the
app's default. The debug ASR log reports the number of encoder frames used by
each pass. Core ML uses the model's full context. Auto retries the first window
of detected non-English speech with the full context before emitting any text.
Use `MARSWIND_SELFTEST_VAD_PREFIX=0` to measure Silero without CPU prefix reuse.
The debug log includes full VAD call time, and the score JSON records reused
chunks alongside the native inference timer.

To compare translators on the same English text without competing ASR work,
pass the bundled translation worker and each verified GGUF to the replay
harness. Use `--live-log CLIP=LOG` once for each completed pipeline log you want
to replay. The report keeps the exact input and output of each request along
with steady-state first-word and completion latency.

```bash
python3 tests/run-translation.py \
  --worker /path/to/Marswind.app/Contents/MacOS/marswind-translator \
  --model qwen=/path/to/qwen.gguf --model hy=/path/to/hy.gguf \
  --runs 3 --out /tmp/translation-replay
```

An earlier version of that estimate measured position in the hypothesis instead
of the reference. It flattered exactly the runs it should have punished: a run
that dropped a third of the words spreads the rest across the whole clip and
scores as though it were fast.

### Nothing else may be on the GPU

Both models run on it, and a second copy of the app halves the machine. A run
made against one measured recognition at 2000 ms a pass where it is really 670,
and every conclusion drawn from it was wrong.

```bash
pkill -f "Marswind.app/Contents/MacOS/marswind"
```

Check `slowest_inference_ms` in the run's `SELFTEST result` line and compare
against a warm run with the same model and spoken language. Auto performs
language detection and can exceed a second per pass on the same hardware.
A cold model load or a downstream queue overflow can also affect the scores.
See the [performance audit](../docs/PERFORMANCE.md) for profiling and
comparison commands.

### Audio captured while Whisper loads

Run the same signed builds, models, audio source and spoken language with an
extra eight-second delay before Whisper reads its first samples. The harness
starts the fixture immediately after starting the workers.

```bash
MARSWIND_BIN=/path/to/Marswind.app/Contents/MacOS/marswind \
  MARSWIND_SELFTEST_ASR_DELAY_MS=8000 MARSWIND_SELFTEST_LANGUAGE=en \
  RUST_LOG=info,marswind_lib::asr=debug \
  tests/run-pipeline.sh --label startup --runs 3 --out /tmp/marswind-startup news-bulletin
```

Check the first recognized phrase against the start of the reference. The log
reports real model load time separately and counts dropped samples at capture
and at 16 kHz before recognition. Archived logs have downstream block counts
in place of sample counts. Run without the override to measure normal startup.
Each run starts a fresh process. Filesystem caches can remain warm across runs.

## The fixtures

| Clip | What it is for |
|---|---|
| `news-bulletin` | Clear read at broadcast pace - the baseline |
| `named-entities` | Proper nouns, numbers and dates |
| `fast-conversational` | Fast speech, long sentences, few pauses |
| `two-speakers` | Voice changes every sentence |
| `tone-440` | Capture fidelity, not recognition |

The speech is synthesised with the macOS speech synthesiser, so the clips are
ours to redistribute and the reference transcripts are exact - there is no
question about what was said. Each clip also has a `<name>.ru.txt`, a human
Russian translation, which is what the translation score is measured against.

The cost of that choice: **synthetic speech is easier than the real thing.**
These numbers are better than what a user gets on a live broadcast with music
beds, crosstalk and compression. Treat them as a regression signal, not as a
quality claim.

To rebuild or extend the corpus, add an entry to `fixtures/manifest.json` with a
matching `<name>.txt` and run:

```bash
tests/generate-fixtures.sh
```

The generated `.wav` files are committed so the tests run without needing the
macOS voices installed.

## Real multilingual speech

The optional corpus uses human recordings to exercise Welsh accents,
Welsh–English switches and Japanese recognition.
It downloads six small upstream recordings totaling about 1.7 MB, verifies
their SHA-256 digests, and keeps audio outside the checkout. The
[source manifest](quality-corpus.json) lists licenses, credits, and edits.

The three stress variants keep the clean primary transcript as the reference.
The ratios compare primary speech with the added signal across the full clip.

| Variant | Added signal |
| --- | --- |
| `welsh-english-overlap` | CC0 North-West Welsh recording starting 650 ms into the primary clip, at a +6 dB speech-to-interference ratio |
| `japanese-audiobook-music` | Locally generated arpeggio at +10 dB SNR |
| `japanese-audiobook-street` | Berlin traffic at +10 dB SNR, decoded with macOS `afconvert` |

The overlapping speech and music variants reuse the clean speech recordings.
The street mix retains the CC BY-SA 4.0 terms of the traffic recording if
redistributed.

```bash
python3 tests/fetch-quality-fixtures.py --out /tmp/marswind-quality
MARSWIND_SELFTEST_LANGUAGE=auto tests/run-pipeline.sh --asr-only \
  --fixtures /tmp/marswind-quality --runs 3 --label auto \
  --out /tmp/marswind-quality-auto
```

Add `--clip welsh-english-switch` to the fetch command to prepare only the
switching fixture. Add a clip name to the run command to run one case. A second
run can set `MARSWIND_SELFTEST_LANGUAGE=ja` and select
`japanese-audiobook-long` for the fixed-language comparison. `--asr-only`
uses the normal audio capture and recognition paths and needs only the
recognition model. This corpus has source transcripts and uses ASR metrics.

CER is edit distance divided by the number of reference characters after
Unicode normalization, ignoring punctuation and spaces. The Japanese clips use
CER for comparison. The Welsh clips also report Unicode WER. `1st ASR` is the
time from the playback clock to the first nonempty partial or final recognition
event, the same event that feeds the transcript UI. This measures when text
became available to the UI. The test does not observe when the frame was
painted. Timing based on inferred word positions is disabled for these
recordings because the speakers change pace.
