# Performance

These measurements use an Apple Silicon Mac with an M4 Pro. The
[test harness](../tests/README.md) replays the same fixtures through macOS
system audio capture and times the caption events used by the interface.

## Live English-to-Russian captions

The 0.2.0 release and the optimized 0.2.1 pipeline each ran the four synthetic
English clips three times. Both used automatic source-language detection and
Whisper Large v3 Turbo Q5_0. The release used Qwen3 4B Instruct Q4_K_M. The
optimized build used the bounded English encoder context, Silero prefix reuse
and Hy-MT3 1.8B Q4_K_M. Hy-MT3 is an optional model in 0.2.1. Automatic
translation model selection uses Qwen3 according to
[the model recommendations](MODELS.md#automatic-selection).

| Clip | WER, 0.2.0 → optimized | Russian chrF, 0.2.0 → optimized | Human fidelity, 0.2.0 → optimized | First Russian subtitle, 0.2.0 → optimized |
| --- | ---: | ---: | ---: | ---: |
| News bulletin | 19.5% → 7.8% | 60.9 → 75.3 | 86.5% → 86.5% | 5.94 → 4.77 s |
| Names and numbers | 17.5% → 19.3% | 59.8 → 77.2 | 78.8% → 92.3% | 6.08 → 5.35 s |
| Fast speech | 14.3% → 5.7% | 54.6 → 65.1 | 76.7% → 93.3% | 5.92 → 3.71 s |
| Two speakers | 19.3% → 22.8% | 59.8 → 71.7 | 63.3% → 70.0% | 7.77 → 4.85 s |

Each cell is a per-clip median. Human fidelity scores the English meaning
preserved in the final Russian text. Exactly preserved critical facts rose from
66 of 99 to 76 of 99. Both configurations reported zero audio losses and zero
translation queue overflows. Timing and quality reflect the combined pipeline
and model changes.

| Metric in profiled playback | 0.2.0 | Optimized |
| --- | ---: | ---: |
| Range of per-clip Whisper pass medians | 598–619 ms | 288–292 ms |
| Mean summed Whisper pass time per clip | 20.2 s | 11.5 s |
| Mean whole-device GPU activity | 98.5% | 94.5% |
| Median peak translation worker RSS | 2.71 GiB | 1.47 GiB |

## Translation models

One Metal replay per model processed the same 32 recognized English segments
from the four clips. Each model used its production prompt format. Timing
excludes model loading and warmup.

| Model | First visible text, p50 | Completion, p50 | Metal model buffer | Russian chrF | Exact critical facts |
| --- | ---: | ---: | ---: | ---: | ---: |
| Qwen3 4B Instruct Q4_K_M | 130 ms | 294 ms | 2,376 MiB | 60.05 | 21/33 |
| Hy-MT3 1.8B Q4_K_M | 61 ms | 183 ms | 1,281 MiB | 65.22 | 20/33 |

The translation worker streams output and reuses matching decoded tokens
across requests. A paired 19-request replay produced identical output and
streamed fragments, with median completion going from 202 ms to 198 ms.

A paired Qwen3 4B worker test with one English input per target measured
first visible Japanese at 499 → 271 ms and Chinese at 387 → 195 ms after
enabling grapheme-based partial output. The final translations matched
exactly in both cases.

## Segment timing and restarts

Four profiled EN→RU replays used the same Whisper and Qwen3 4B configuration
on the M4 Pro, with one live replay per clip. The table shows medians of the
four per-clip p50 and p95 estimates. Timing starts at each segment's estimated
end in the captured audio. The WebView figure ends at a frame opportunity.

| Stage reached | p50 | p95 |
| --- | ---: | ---: |
| Translation queued | 1,874 ms | 2,793 ms |
| First translation event | 1,968 ms | 2,910 ms |
| First translation frame estimate | 1,994 ms | 2,937 ms |

On deterministic PCM, earlier confirmed punctuation and a 500 ms pause
were tested separately on all four clips. Source captions, translation
segments, and final translations matched the standard policy. The shorter
pause avoided one Whisper pass on the dialogue clip. The shipped cadence
remains 500 ms with a 700 ms pause to close a phrase.

In a separate paired PCM test on the long Japanese excerpt, trimming Whisper
windows at individual graphemes increased CER from 41.7% to 48.8%, with
repeated text after window boundaries. Production keeps the original word
boundaries for speech recognition.

In three paired-process runs per setting, the median time from a second
translation start to a finished Qwen3 4B response was 691 ms with a fresh
worker and 437 ms with retained weights. Both starts produced identical text.
[Reproducing the tests](../tests/README.md#pipeline-benchmarks)

## Recognition and capture

- **Whisper.** Automatic language detection can reuse the first encoder pass.
  On Apple Silicon, the standard Metal build shortens the encoder context
  for English with either Large v3 Turbo model. If a shortened pass detects
  another language, Whisper retries the window with full context before
  emitting text. The default recognition step is 500 ms. In one replay of
  the long Japanese audiobook fixture, character error rate was 22.6% with
  this retry and 25.0% with full context throughout.
- **Multibyte text.** Whisper token bytes are assembled before decoding UTF-8.
  In a paired warm replay of the short Japanese audiobook excerpt, this
  eliminated all seven replacement characters in the transcript. Character
  error rate changed from 25.8% to 19.4%, with first text at 2.35 and 2.37 s.
- **Silero VAD.** On Apple Silicon it runs on one CPU thread. It reuses state
  from complete chunks of an unchanged audio prefix and recomputes when the
  window moves or the prefix changes. In a four-clip CPU probe, all 399
  comparisons produced identical probabilities and boundaries. Reusing the
  prefix reduced wall time from 1,748 to 929 ms.
- **Startup audio.** A cursor in the 30-second audio ring lets recognition read
  samples captured while the model loads. With an injected 8 s startup delay,
  both runs using the ring reported zero downstream drops and recovered about
  2.55 s of opening audio previously lost by the queue.
- **Resampling.** Six rate and block-size combinations produced bit-identical
  output when the intermediate copy was removed. A 440 Hz tone captured at
  48 kHz stereo and converted to 16 kHz mono measured 440 Hz, 0.3499 peak
  amplitude against 0.35, and 0.000% harmonic energy at display precision.
  The capture reported zero dropped samples.

### Speech under interference

The [multilingual stress fixtures](../tests/README.md#real-multilingual-speech)
score the primary speaker against a clean reference. In the 0.2 release
checks, each fixture below ran once and reported zero audio losses.

| Clip | Recognition error | First recognition text |
|---|---:|---:|
| Welsh and English speech with an overlapping Welsh speaker | 97.6% WER | 2.39 s |
| Japanese audiobook with background music | 31.0% CER | 2.39 s |

## Core ML

Apple Silicon source builds can use the optional Core ML encoder for Large v3
Turbo with the full encoder context. The extracted encoder adds about 1.28 GB,
and the first initialization took 32.1 s on the M4 Pro. In one warm replay
of the fast speech clip with fixed English and compressed Turbo weights, a
Whisper pass took a median of 475 ms and mean whole-device GPU activity was
67.7%.
[Setup](MODELS.md#optional-core-ml-encoder-on-apple-silicon)

### Streaming Nemotron prototype

On the M4 Pro, a standalone FluidAudio 0.18.7 probe fed local WAVs to Nemotron
3.5 ASR Streaming 0.6B in 560 ms chunks. It used the full multilingual Core ML
variant, automatic language detection, and one pass per clip. The model loaded
in 9.93 s on the first process start and the bundle was 664 MB. Computation
took 12–15 ms per chunk (per-clip p50). The first fragment can be part of a word.
The probe measures direct PCM inference through Core ML. Live capture,
translation, and WebView timing are measured separately in Marswind.

| Clip | Input audio until first fragment | Recognition error |
| --- | ---: | ---: |
| News bulletin | 0.56 s | 0.0% WER |
| Names and numbers | 0.56 s | 8.8% WER |
| Fast speech | 0.56 s | 0.0% WER |
| Two speakers | 1.12 s | 1.8% WER |
| Japanese audiobook | 0.56 s | 29.8% CER |
| Welsh to English switch | 2.24 s | 80.5% WER |

The Japanese excerpt previously scored 22.6% CER in one live guarded Whisper
replay. Welsh is outside the Nemotron base model's documented coverage and the
Welsh portion produced text in several unrelated scripts. Whisper remains the
universal backend in Marswind. The prototype establishes the speed of streaming
inference on this hardware. A switch of defaults would require equivalent live
tests across languages and mixed-language speech.
[Core ML model revision](https://huggingface.co/FluidInference/Nemotron-3.5-ASR-Streaming-Multilingual-0.6b-CoreML/tree/a70b9d1c33594f1f4cf3f4eca9b4a0a8f44a9f59) · [NVIDIA language coverage](https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b#supported-languages)
