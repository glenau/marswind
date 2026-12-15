# Performance and disk audit

The measurements below were taken on Apple Silicon (M4 Pro). The fixtures
use synthesized English speech with Russian reference translations.

## Checkout size

| What was measured | Size |
| --- | ---: |
| File sizes summed by path before cleanup | 39.44 GB |
| Allocated blocks summed by path before cleanup | 39.66 GB |
| Checkout blocks with hard links counted once, before cleanup | 16.90 GB |
| Checkout blocks with hard links counted once, after cleanup | 0.23 GB |
| Tracked files before the audit | 9.11 MB |
| Installed app bundle | 27.9 MB |
| Installed model weights in Application Support | 3.07 GB |

Finder's figure was reproduced by summing each path. 68,096 paths shared
9,594 inodes, mostly in the Rust debug build. Use `du -sk .` for the
hard-link-aware allocation and `du -lsk .` to count links separately. The
block figures do not account for any sharing or snapshots below the filesystem
inode layer.

Removed the reproducible Rust outputs under `src-tauri/target` and
`translator/target`. The app bundles, disk images, checksum, bundled sample
audio and test fixtures were retained. Models, transcripts and recordings live
outside the checkout. The desktop crate now only builds the Rust library
format used by the desktop binary. Dev builds keep line tables and omit
incremental codegen. The build scripts accept `CARGO_TARGET_DIR` for keeping
these outputs outside the checkout.

On clean targets, the same `cargo test --locked --manifest-path
src-tauri/Cargo.toml` command used 2.79 GB before these changes and 1.73 GB
afterward, a 38% reduction in allocated blocks. A source build and signed
install on the same machine took 104 seconds with the Cargo dependencies
and release worker already cached.

## Reproducing timing and quality measurements

Use the [signed app and existing fixtures](../tests/README.md). Run one app at
a time, use the same binary and model files for both conditions, and compare
the same clips and spoken language. The self-test defaults to fixed English.
Measure Auto as its own condition using `MARSWIND_SELFTEST_LANGUAGE=auto`.

```bash
RUST_LOG=info,marswind_lib::asr=debug \
  MARSWIND_SELFTEST_HISTORY_DIR=/tmp/marswind-test-history \
  MARSWIND_SELFTEST_FLASH_ATTENTION=0 \
  tests/run-pipeline.sh --label metal-baseline --runs 3 --out /tmp/marswind-baseline
```

For comparison repeat with `MARSWIND_SELFTEST_FLASH_ATTENTION=1`, a new label
and output directory, then use `python3 tests/report.py DIR1 DIR2`. Collect
model load time, median and p95 of the per-pass inference log, first subtitle,
WER, chrF, capture and downstream losses, and translation segments skipped.
For relative GPU load, sample `Device Utilization %` from
`ioreg -r -d 1 -w 0 -c IOAccelerator` in the same part of playback. This is
whole-device activity. Sample the app and worker RSS separately and report
the time window, as RSS can double-count shared pages. Record the first cold
start separately from steady-state runs.

## Local results

The 440 Hz reference tone was captured from a 48 kHz stereo device and
resampled to 16 kHz mono. It measured 440 Hz, steady amplitude 0.3499
against 0.35, and 0.000% harmonic energy at the test's display precision.
The capture callback reported zero lost samples.

### Frozen English-to-Russian replay

The translation worker processed 32 identical segments captured from the
four bundled clips in the 0.2.0 pipeline. Each model ran on Metal with its
normal chat template. The measurements exclude model load and warmup. This
was one replay per model.

| Model | First visible, p50 | Completion, p50 | Metal model buffer | chrF | Exact critical facts |
|---|---:|---:|---:|---:|---:|
| Qwen3 4B Instruct Q4_K_M | 130 ms | 294 ms | 2,376 MiB | 60.05 | 21/33 |
| Hy-MT3 1.8B Q4_K_M | 61 ms | 183 ms | 1,281 MiB | 65.22 | 20/33 |
| Hy-MT3 1.8B Q8_0 | 67 ms | 214 ms | 1,815 MiB | 64.31 | 19/33 |

Hy-MT3 Q4 had the shortest processing time. On the clean English reference
segments it preserved all 33 critical facts. With identical ASR words grouped
into longer passages, it preserved 25 of the 33 facts. That replay waited for
more source text and does not measure live subtitle latency. It shows how
segmentation influences translation quality independently of word error rate.

Reusing decoded answer tokens in the worker's KV cache produced the same
answers and streamed fragments in a paired 19-request replay. Median
completion went from 202 ms to 198 ms in that short run.

### Live English-to-Russian comparison

The installed 0.2.0 release and the optimized build each ran the four
bundled samples three times on Apple Silicon (M4 Pro). Both captured system
audio and used automatic source-language detection. The recognition weights
were Whisper Large v3 Turbo Q5_0 throughout. The release used Qwen3 4B
Instruct Q4_K_M. The optimized build used the bounded Whisper encoder
context for English, Silero prefix reuse and Hy-MT3 1.8B Q4_K_M.

| Clip | WER, release → optimized | chrF, release → optimized | Human fidelity, release → optimized | First Russian text, release → optimized |
|---|---:|---:|---:|---:|
| News bulletin | 19.5 → 7.8% | 60.9 → 75.3 | 86.5 → 86.5% | 5.94 → 4.77 s |
| Names and numbers | 17.5 → 19.3% | 59.8 → 77.2 | 78.8 → 92.3% | 6.08 → 5.35 s |
| Fast speech | 14.3 → 5.7% | 54.6 → 65.1 | 76.7 → 93.3% | 5.92 → 3.71 s |
| Two speakers | 19.3 → 22.8% | 59.8 → 71.7 | 63.3 → 70.0% | 7.77 → 4.85 s |

Each cell is a per-clip median. Human fidelity scores the English meaning
preserved in the final Russian text. Equal weighting across the four clips
raised that score from 76.35% to 85.55%. Exactly preserved critical facts went
from 66 of 99 to 76 of 99. The optimized news translations still read less
naturally, and literal WER rose on the names and dialogue clips. Both groups
reported zero lost audio samples and zero translation queue overflows.

The compact test context produced about 198 ms per Whisper pass, while
its names clip lost several critical facts. The 500 ms recognition cadence
and existing subtitle segmentation gave the best quality balance among the
tested settings for compressed Turbo. Longer translation fragments did well
with fixed input text. The live test with longer fragments, a 650 ms cadence
and more overlap lost names, dates, and a monetary amount.

In a separate three-run names-and-numbers comparison, full-precision Turbo preserved
28 of 36 critical facts. Compressed Turbo preserved 30 in the same comparison.
Full-precision Turbo used 1,625 MB of weights compared with 574 MB for compressed
Turbo. It had a shorter median recognition pass in this comparison. The first
Russian subtitle arrived at 5.34 s, compared with 4.85 s for compressed Turbo.
These results favor keeping the compressed weights as the default.

An additional profiled release run per clip measured Whisper pass medians of
598–619 ms, compared with 288–292 ms with the optimized build. Mean summed
Whisper pass time across the clips fell from 20.2 s to 11.5 s. Whole-device GPU
activity during playback averaged 98.5% and 94.5% respectively. Median peak
translation-worker RSS across the four clips fell from 2.71 to 1.47 GiB.
Median summed active VAD time moved from 192 to 188 ms per clip, and
resampling from 37 to 42 ms. The optimized capture reproduced the 440 Hz
reference at amplitude 0.3499 with zero dropped samples. In a separate
resampler test, six rate and block-size combinations produced bit-identical
output. At 48 kHz, removing the intermediate copy saved about 4% of
resampling time in isolation.

On the names and fast clips, CPU-only translation took 260 and 220 ms per
fragment in separate control runs, compared with medians of 174 and 179 ms
on Metal. The worker consumed about 11–12% CPU with CPU-only translation
and about 1% on Metal. The measured whole-device GPU activity did not fall
in either control, so the app still uses automatic Metal offload.

### Silero prefix reuse and the language check

The CPU VAD can reuse the recurrent state at the last complete chunk of an
identical audio prefix. It computes the partial chunk again and starts from
empty state when the window moves or the prefix changes. In a separate
four-clip CPU probe, all 399 comparisons produced bit-identical probabilities
and segment boundaries. The mixed growth and trim replay used 929 ms of wall
time with prefix reuse, compared with 1,748 ms from empty state each time.
In live playback controls the total VAD call time went from 350 to 236 ms
on news and 219 to 197 ms on fast speech. Each control ran once without
the cache and was compared with the median cached run for that clip.

A shortened encoder context raised the Japanese audiobook sample's CER to
46.4% in one replay. Marswind uses the shorter context for English and
discards the first shortened hypothesis when Auto detects another language.
The full-context control scored 25.0% CER and the guarded run scored 22.6%.
The first recognition text arrived at 2.68 s with the retry and at 2.38 s
in the full-context control. These are individual runs of the
`japanese-audiobook-long` quality fixture.

### Original streaming comparisons

The following pairs used the same signed dev app, Whisper large-v3-turbo
Q5_0, Qwen3 4B Q4_K_M and the original 500 ms step and 64-block audio queue.
Each condition was run once per clip. The GPU column is the mean sampled
device activity between process age 3 s and the clip duration. WER and chrF
vary with where the live capture divides audio into windows.

| Clip | Spoken language | Whisper p50, off → on | Whisper p95, off → on | WER, off → on | chrF, off → on | GPU, off → on |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Named entities | English | 672 → 621 ms | 890 → 793 ms | 19.3 → 12.3% | 63.8 → 60.9 | 98.5 → 98.6% |
| Two speakers | English | 665 → 606 ms | 865 → 755 ms | 12.3 → 15.8% | 73.0 → 62.8 | 94.1 → 94.9% |
| Fast conversational | English | 682 → 613 ms | 909 → 777 ms | 7.1 → 12.9% | 51.5 → 55.1 | 95.9 → 98.4% |
| Fast conversational | Auto | 1,382 → 1,249 ms | 1,645 → 1,529 ms | 10.0 → 5.7% | 52.5 → 57.9 | 95.8 → 96.1% |

With Flash Attention enabled, warm runs showed lower median time per
Whisper pass, while the pipeline continued to saturate the GPU. WER and chrF
moved in both directions. The cold news baseline is excluded from the table:
loading Whisper took 6.54 s, loading translation took 9.14 s and the audio
subscriber dropped 230 blocks. On warm launches the measured model loads
were roughly 0.17 s for Whisper and 0.31 s for translation. The Auto runs
dropped 66 and 37 downstream blocks respectively, despite zero dropped
samples at the capture callback.

The CPU VAD also revisits the overlapping window. Its time is outside the
Whisper inference timings in the table. The native VAD log reports time
accumulated since its model was loaded. The scorer takes the difference
between successive entries to measure each pass.

On the revised release build, a warm Auto pass of `fast-conversational`
with the 256-block queue and 1,750 ms step reported zero losses. A cold Auto
run at 500 ms still lost 27 blocks while Whisper loaded in 6.20 s. On the
warm English news clip, raising the step from 500 to 1,000 ms reduced the
number of passes from 38 to 27 and increased first-subtitle time from 5.9 s
to 6.7 s. Sampled GPU activity remained about 96–97%. The default step
stays at 500 ms. Flash Attention is enabled on Apple Silicon. The level
indicator's animations and smoothing timer run only during capture.

The standalone recognition suite's single-run WER was 10.4% on news,
14.0% on names and 17.1% on fast speech, all within their limits. Its
first two-speaker run scored 29.8% with a 20% limit. On the existing
three-run protocol with Flash Attention enabled, WER was 12.3%, 19.3%
and 15.8%, with a median of 15.8%. With it disabled the three scores were
21.1%, 15.8% and 3.5%, for the same median.

### Translation-only comparison

The same locked llama.cpp ran 47 clauses from the English fixture text
using model-specific prompt formats, greedy decoding, 2,048 context tokens
and prompt-prefix cache reuse. Inputs were the fixture reference transcripts.
The French translation had one scratch reference for the
named-entities fixture. The Russian score is the mean of four fixture scores.

| Metric | Qwen3 4B Q4_K_M | Hy-MT3 1.8B Q4_K_M |
| --- | ---: | ---: |
| Median time to first generated token | 103 ms | 31 ms |
| Median generation time | 282 ms | 173 ms |
| p95 generation time | 434 ms | 257 ms |
| Generation rate | 67.3 token/s | 115.8 token/s |
| Russian chrF | 70.0 | 80.2 |
| French chrF, named entities | 78.0 | 87.1 |
| Metal model buffer | 2,376 MiB | 1,281 MiB |

Hy-MT3 scored higher on three of the four Russian references. It preserved
the date and time in the named-entities clip and sometimes used incorrect
Russian case endings. These are translation-only measurements from one run
per model.

### Translation in the signed app

Both workers were warmed before running the final release app with
Flash Attention, the 256-block audio queue and the 500 ms step.
Each model ran each clip once, using the same Whisper weights.

| Clip | chrF, Qwen3 → Hy-MT3 | First translated subtitle | Median wait to first translated word | Mean GPU activity |
| --- | ---: | ---: | ---: | ---: |
| Named entities, fixed English | 64.0 → 73.4 | 6.10 → 5.98 s | 378 → 374 ms | 96.2 → 98.6% |
| Fast conversational, Auto | 58.8 → 63.0 | 5.92 → 5.70 s | 341 → 177 ms | 99.1 → 98.9% |

All four runs had zero capture losses, downstream audio drops and skipped
translation segments. Peak worker RSS was about 2.73 GiB with Qwen3 and
1.50 GiB with Hy-MT3. The end-to-end measurements support choosing Hy-MT3
for a smaller working set. Lower sustained GPU utilization remains unverified.

## Work plan

1. **Make the default Auto mode cheaper.** The pinned Whisper code runs the
   encoder for language detection before the normal encoding pass. Evaluate
   reusing that encoding for the first decode window and retaining the
   same language switching behavior. Measure fixed-language, monolingual
   Auto and recordings with language changes before changing Auto. Profile
   incremental VAD separately and check where it closes phrases.
2. **Preserve speech through first launch.** Expose model readiness in the
   interface and test playback that starts while weights are loading. Measure
   startup time and drops separately from steady-state recognition.
3. **Measure translation and recognition separately.** Both current engines
   share Metal. Compare Qwen3 1.7B, Qwen3 4B and Hy-MT3 1.8B on the same
   short segments, including proper names, numbers and Russian inflection.
   Compare CPU and Metal offload for the smaller models with Whisper running,
   using time to first word and GPU activity to evaluate the trade-off.
   The official Hy-MT3 Q4_K_M is 1.35 GB, 46% smaller than the current 4B
   file, and needs its own prompt format. [Model card](https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF)
   [Prompt template](https://huggingface.co/tencent/Hy-MT3-1.8B/blob/main/chat_template.jinja)
4. **Test a Neural Engine route on its own.** Start with the existing Whisper
   encoder in Core ML and record the extra weight size, GPU occupancy and
   end-to-end delay. Qwen3-ASR-0.6B is a streaming candidate for a separate
   backend with a smaller language set. Compare on a real multilingual
   corpus before making a model or backend the default. [Whisper Core ML](https://github.com/ggml-org/whisper.cpp#core-ml-support)
   [Qwen3-ASR](https://huggingface.co/Qwen/Qwen3-ASR-0.6B)
5. **Broaden the quality corpus.** Add real speech with accents, music and
   overlapping speakers, and fixtures that switch language mid-stream. Add
   character error rate and first-visible-text timing for Chinese and
   Japanese, where word splitting on spaces misses typical subtitle text.
6. **Validate distribution on a clean Mac.** Check the download-and-install
   path on Apple Silicon and the source path on Intel. Verify first launch
   with an empty model directory, the first Core Audio permission prompt,
   model cancellation and retry, and capture after reopening. Keep unit
   tests, capture fidelity and the timed corpus as separate checks.

## Automatic language detection

The same signed release configuration, with Flash Attention and the same
Whisper weights, was measured before and after applying the native reuse
patch. Each row represents one live replay per build on the M4 Pro.

| Clip and mode | Whisper p50, before → after | First ASR text, before → after |
| --- | ---: | ---: |
| Fast conversational, Auto | 1,162 → 627 ms | 2.95 → 2.37 s |
| Fast conversational, fixed English | 587 → 628 ms | 2.37 → 2.37 s |
| Two speakers, Auto | 1,162 → 754 ms | 3.04 → 2.50 s |
| Fast conversational, Auto with Qwen3 4B | 1,318 → 721 ms | 3.04 → 2.48 s |

On the public Welsh/English clip the warmer pipeline committed 39 words after
the patch, up from 12 on that replay. The short Japanese clip retained its
25.8% character error rate and received initial text sooner (2.95 → 2.35 s).
The live window boundaries change when inference runs faster. Recognition
scores from single replays therefore reflect both the model and the window
schedule. The shorter Auto passes increased pass frequency, and the Metal
pipeline still averaged roughly 96–98% GPU activity on fast speech. The
translation run's first subtitle moved from 6.01 to 7.07 s, even though its
first ASR text arrived earlier.

## Core ML

An opt-in signed build used the published Turbo Core ML encoder, the same
quantized Whisper weights, and the same fast-conversational clip as the
unpatched Metal baseline. Each row represents one warm replay per mode.
Core ML allows the operating system to select the compute units. The GPU
numbers are whole-device samples.

| Mode | Whisper p50, Metal → Core ML | Mean GPU activity, Metal → Core ML |
| --- | ---: | ---: |
| Fixed English | 587 → 475 ms | 98.6 → 67.7% |
| Auto | 1,162 → 939 ms | 96.1 → 70.1% |
| Auto with Qwen3 4B | 1,318 → 928 ms | 96.2 → 76.4% |

The first initialization took 32.1 s on this machine. The encoder adds
1.28 GB when extracted, and warm translation quality varied with the live
caption windows. The build remains opt-in. The shipped Metal-only Auto
optimization has a lower per-pass time on this clip, while the Core ML
route had lower sampled GPU activity. [Setup](MODELS.md#optional-core-ml-encoder-on-apple-silicon)

## Startup audio

Two alternating pairs used the same signed release configuration, replay,
fixed English, and Hy-MT3. The recognition worker waited an extra eight
seconds before reading. Model loading itself took 171–200 ms after warming.
The injected delay makes queue behavior repeatable and also exercises the
interval where the app can capture audio while the models load.

| Metric | Queue, before | Ring cursor, after |
| --- | ---: | ---: |
| Downstream losses, each run | 40,527 and 41,211 samples | 0 and 0 samples |
| Median time to first ASR text | 8.830 s | 8.825 s |
| Median time to first translated subtitle | 9.880 s | 9.890 s |

The ring recovered about 2.55 s of opening audio, including the reference
phrase about a failure at a substation. Throughput and the time when the
first text became visible were similar. WER varied from 0.0% to 22.1% across
the two ring-cursor replays, so these runs support audio preservation and
provide a startup latency check.

## Voice activity detection

A CPU-only probe compared the pinned Silero implementation over all four
built-in speech clips. At a fixed window start, lowering VAD from four
threads to one reduced mean time per poll from 34.0 to 16.2 ms. Probabilities
and speech boundaries were bit-identical across 153 polls. The app now uses
one thread for Silero on Apple Silicon.

A stateful prototype averaged 2.1 ms with fixed window starts and the same
outputs. With moving window starts, it took 2.2 ms versus 11.4 ms for a full
recheck, but changed speech boundaries on 131 of 161 polls, with up to 440 ms
of end-boundary drift. The 250 ms speech and 700 ms trailing-silence gates
agreed on those clean fixtures. Production retains per-window VAD so the
boundary behavior remains defined for sliding windows.

## Translation offload

The worker translated 47 reference clauses with its production prompt and
streaming protocol. The Russian chrF column is the mean over the four Russian
references. Each row represents one session on the M4 Pro.

| Model and backend | First visible text p50 | Total translation p50 | Russian chrF |
| --- | ---: | ---: | ---: |
| Qwen3 4B, Metal | 120 ms | 273 ms | 70.0 |
| Qwen3 1.7B, Metal | 74 ms | 143 ms | 49.9 |
| Qwen3 1.7B, CPU | 159 ms | 261 ms | 49.3 |
| Hy-MT3 1.8B, Metal | 58 ms | 171 ms | 80.2 |
| Hy-MT3 1.8B, CPU | 144 ms | 286 ms | 80.8 |

With Whisper Auto running on Metal, moving Hy-MT3 to the CPU yielded
98.1% sampled GPU activity in both warm replays. Worker RSS increased from
1.50 to 2.55 GiB. Qwen3 1.7B showed 98.6% → 98.3% sampled GPU activity and
1.53 → 2.32 GiB worker RSS. Whisper alone used most of the GPU on this clip.
The benchmark verifies CPU-only translation using
`MARSWIND_SELFTEST_MT_GPU_LAYERS=0`; regular runs use automatic Metal offload.

## Split text tokens

The short Japanese audiobook excerpt was replayed on two warm builds with
the same Turbo model and Auto fast path. Before joining token bytes, the
final caption contained seven Unicode replacement characters. Assembling
the bytes before decoding removed all seven. CER changed from 25.8% to
19.4%, with first ASR text at 2.35 and 2.37 s respectively. The regression
test also checks a Cyrillic character split across token boundaries.

## Real speech under interference

One live replay per build used the published speech and the generated
backgrounds in the optional corpus. Both final runs reported zero audio
losses. The before build is the signed `a29e220` snapshot.

| Clip | Error metric, before → after | First ASR text, before → after |
| --- | ---: | ---: |
| Welsh/English with overlapping Welsh speech | WER 324.4 → 97.6% | 2.95 → 2.39 s |
| Japanese with a music bed | CER 29.8 → 31.0% | 2.95 → 2.39 s |

The older overlap replay emitted long repeated phrases, which inflated
WER above 100%. The remaining 97.6% WER makes this fixture a stress case for
overlapping speakers. The Japanese error score changed by one character.
Use these one-run comparisons to locate issues and repeat them before
making a general quality claim.
