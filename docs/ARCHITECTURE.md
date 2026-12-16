# Architecture

Marswind is a Tauri 2 desktop app with a SvelteKit and TypeScript frontend.
The Rust backend captures system audio, recognizes speech and streams
subtitles. Inference runs locally. Model downloads and updates are initiated
from Settings.

## Processes and threads

```text
Core Audio process tap
  → mono PCM → bounded queue → FFT resampler → 16 kHz ring buffer
  → Silero VAD → whisper.cpp → committed words and draft text
                              → translation segments → marswind-translator
                              → Tauri events → transcript and history
```

| Context | Work |
|---|---|
| Core Audio callback | Downmixes device samples to mono and writes to a lock-free queue without allocating |
| Audio pump | Resamples to 16 kHz, measures the level and writes to the ring buffer |
| Recognition thread | Runs Silero on the CPU and whisper.cpp with Metal on macOS |
| Translation thread | Receives committed segments and exchanges JSON lines with the llama.cpp sidecar |
| UI thread | Handles window state, commands and events |

The release bundles contain the app and `marswind-translator`. whisper.cpp
and llama.cpp each include their own ggml. Separate processes keep those
implementations isolated and allow a translation failure to leave recognition
running.

The frontend uses typed wrappers in [api.ts](../src/lib/api.ts). The main
events are `audio://level`, `pipeline://state`, `asr://transcript`,
`translate://partial`, `translate://line`, `translate://skipped` and
`models://progress`.

## Audio capture

The [macOS backend](../src-tauri/src/audio/macos.rs) uses Core Audio process
taps on macOS 14.4 or newer. It attaches a system or per-process tap to a
private aggregate device and delivers PCM from the device callback. Capture
requires system audio recording permission. The Windows and Linux backends
currently report capture as unavailable.

Downmixing in the callback reduces the amount of data sent to the pump.
The FFT resampler writes directly into a reusable output buffer. Input
already at 16 kHz passes through without resampling.

Each capture starts with an empty ring that holds up to 30 seconds. Audio
can accumulate while Whisper, Silero and the translation worker load.
Recognition reads from an absolute sample position and processes the retained
audio in order. The recorder and optional translator subscribe before
recognition starts publishing. The status bar distinguishes overflow in the
capture queue from samples overwritten in the 16 kHz ring. On a gap in that
ring, recognition closes the preceding row and starts a fresh window.

## Speech recognition

[Recognition](../src-tauri/src/asr/mod.rs) uses whisper.cpp through whisper-rs.
Silero detects speech and pauses. The idle path skips digital silence, and
pauses can flush a caption that is still open. On Apple Silicon, Silero uses
one CPU thread. If the audio window grows with an identical prefix, Silero
can reuse the probabilities and recurrent state through the last complete VAD
chunk. It recomputes any partial chunk and resets when the window shifts or
the prefix changes.

### Streaming captions

Whisper receives overlapping audio windows. The normal cadence requires at
least 500 ms of new audio between passes. LocalAgreement-2 commits words
when consecutive hypotheses agree. The interface renders the unstable tail
as draft text. The last two words of a hypothesis stay provisional until
there is more evidence or the phrase closes. Recognition keeps the model's
word boundaries and original spacing when it groups a phrase.

Committed audio is trimmed using timestamps from the current window.
Recognition retains a short overlap to protect words at the boundary, and
uses both text and timing to remove reread words from that overlap. When a
hypothesis loops, the engine discards it and keeps the uncaptioned audio.
Raw token bytes are assembled before decoding UTF-8 so characters split
across tokens survive.

### Automatic language detection and encoder work

Auto detects the language on the current audio window. When detection and
transcription use the same starting point and encoder context, the built-in
Whisper encoder can reuse its output for the first transcription window.
External encoders use the standard Whisper path.

Apple Silicon builds enable Flash Attention. Builds without Core ML also
use a bounded encoder context for English with either Large v3 Turbo model.
The context grows with the input and includes right padding. In Auto,
a shortened pass that detects a language other than English is retried
with full context before it can publish captions. A fixed language other
than English uses full context from the start.

Cargo applies the
[encoder and VAD patches](../src-tauri/native/whisper-overlay.cmake) to the
whisper-rs-sys native build copy. The CMake overlay checks the original and
patched SHA-256 digests and keeps the registry copy intact.
[Optional Core ML setup](MODELS.md#optional-core-ml-encoder-on-apple-silicon)

### Rows and segments

A row can keep growing on screen while the translator works on confirmed
fragments from that row. Both use punctuation and word counts for boundaries.

| Unit | Sentence boundary after | Clause boundary after | Length limit |
|---|---:|---:|---:|
| Translation segment | 4 words | 5 words | 8 words |
| Transcript row | 4 words | 8 words | 16 words |

A phrase boundary can flush the remaining words. Segments carry a row ID and
sequence number so the UI can append their translations in order. The
translation subscriber queue holds 64 segments. An overflow or a failed
translation emits `translate://skipped` so the row can settle.

## Translation

The [translation worker](../translator/src/engine.rs) loads a Qwen3 model or
Tencent Hy-MT3 1.8B through llama.cpp. Qwen uses ChatML, and Hy-MT3 uses the
turn markers from its GGUF template. A request includes the target language,
the new segment and prior source and target pairs for context. The prompt
asks the model to translate each fragment as part of ongoing speech.

The worker compares the new prompt with the tokens already in its KV cache.
Matching tokens may include the previous answer if it appears unchanged in
history. The worker clears the cache from the first differing token and
decodes the remaining prompt, always including at least its final token
to produce logits. History grows to a character budget, then trims back to
the last two pairs. The app uses automatic Metal offload on macOS.

The sidecar buffers split UTF-8 characters and emits visible text at word
boundaries or after complete graphemes in scripts commonly written without
spaces. It holds back partial control markers and
reasoning text. The app forwards the accumulated visible prefix through
`translate://partial`, then emits the finished segment through
`translate://line`. History records finished segments.

On machines with at least 16 GiB of RAM, Stop can retain one idle translator
with weights up to 3 GiB for 20 seconds. The worker clears its KV cache and
the next session starts with fresh context. Stop cancels a worker that is
loading or generating. Expiry, model removal, a change of model, memory
pressure on macOS, and Quit release a retained worker.

[Model catalog and selection](MODELS.md) · [Performance measurements](PERFORMANCE.md)

## User interface

The live transcript shows recognition and translation side by side when
both columns are enabled. Settings and History are full-window views, and
the transcript stays mounted so it continues receiving events. Pipeline
controls are locked during listening. The status bar shows capture and model
state, including model loading and failures.

The interface and pipeline preferences are stored in WebView
`localStorage`. On first launch the interface follows the first supported
system language, or English, and the target language starts with the same
choice. A saved preference takes precedence on subsequent runs. The thirteen
interface locales share the keys in [en.ts](../src/lib/locales/en.ts), which
also supplies fallback strings.

## Data on disk

```text
~/Library/Application Support/com.marswind.app/
  models/                 downloaded Whisper, Silero and translation weights
  transcripts/<id>.json   saved session transcripts
  transcripts/exports/    text, SRT and JSON exports
  recordings/             WAV output from the explicit capture self-test
```

During normal listening, audio stays in memory. The session recorder listens
to the same events as the UI and saves completed rows, translations, relative
timings and skipped segment counts. On Stop or Quit, the app stops translation,
recognition and capture in that order, then finishes the session. A session
without any rows is discarded.

## Headless self-test

The signed app can run capture, recognition and pipeline checks through
`MARSWIND_SELFTEST`. The [test harness](../tests/README.md) documents fixtures,
scores and profiling, including separate controls for model loading and
inference. [RELEASING.md](RELEASING.md#checking-the-image) covers signing and
the isolated cancel-and-retry download test.

## Build and distribution

The macOS build scripts build the worker first and stage it in
`src-tauri/binaries/` with the target triple Tauri expects. They use locked
dependencies, bundle the app and ad-hoc sign it for Core Audio permission.
A new signature can require macOS to prompt for permission again.
`npm run build:dmg` adds a disk image and a SHA-256 file. Weights are installed
separately. The app bundle includes the license and third-party notices.
[Release workflow](RELEASING.md)

### Updating

**Settings → About → Check for updates** reads the latest GitHub release
when requested. The check finds the image for the running architecture and
requires its matching SHA-256 asset. With a separate press of **Download**,
Marswind verifies the downloaded image, saves it in Downloads and reveals
it in Finder for manual installation.
