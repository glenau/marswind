<div align="center">

<img src="src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**Live subtitles and translation for your computer's audio. Fully offline.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#platform-support)
[![Version](https://img.shields.io/badge/version-0.2.1-brightgreen.svg)](#)

**English** ·
[Русский](docs/readme/README.ru.md) ·
[Deutsch](docs/readme/README.de.md) ·
[Español](docs/readme/README.es.md) ·
[Français](docs/readme/README.fr.md) ·
[Italiano](docs/readme/README.it.md) ·
[Português](docs/readme/README.pt.md) ·
[Polski](docs/readme/README.pl.md) ·
[Türkçe](docs/readme/README.tr.md) ·
[Українська](docs/readme/README.uk.md) ·
[中文](docs/readme/README.zh.md) ·
[日本語](docs/readme/README.ja.md) ·
[한국어](docs/readme/README.ko.md)

<img src="docs/screenshot.png" alt="The Marswind window: the original transcript on the left, its Spanish translation on the right" width="900">

</div>

Marswind listens to whatever is playing on your machine - a YouTube video, a
Google Meet, Teams or Zoom call, a local video file - recognizes the speech, and
translates it into the language of your choice as the speaker talks.

No API keys, no accounts, no internet. Models are downloaded once and then run
locally; your audio stays in memory and is never written to disk or sent
anywhere.

## What it does

- **Captures system audio** with no virtual audio driver - everything the
  machine plays, or a single application such as your browser
- **Recognizes speech** with whisper.cpp on the GPU, captions growing as they
  are spoken instead of being rewritten under the reader
- **Translates as the speaker talks** - words go to the translator as soon as
  they are committed, not once the sentence is finished, and the translation
  streams in a word at a time
- **Manages models** from inside the app: six recognition models and three
  translation models, every one of them MIT or Apache-2.0, downloaded with
  progress and SHA-256 verification
- **Records every session** - browse past ones and export them as text,
  subtitles (`.srt`) or JSON with the timings behind them
- **Ships sample clips** so it can be tried without going to find a video
- **Speaks thirteen languages** - the same ones it translates into - in a light
  or dark theme, with a text size that scales the whole interface rather than
  only its text

### Languages

English, Russian, German, Spanish, French, Italian, Portuguese, Polish, Turkish,
Ukrainian, Chinese, Japanese and Korean, both as translation targets and as the
language of the window itself. Recognition works out the spoken language from
the audio by default, and covers everything whisper does.

## How it works

```
System audio  →  resample to 16 kHz mono  →  voice activity detection (Silero)
              →  speech recognition (whisper.cpp)
              →  translation (llama.cpp, in a separate process)
              →  transcript: original on the left, translation beside it
```

Everything below the interface runs in Rust on dedicated threads, and
translation runs in a separate binary because whisper.cpp and llama.cpp cannot
share one process. The design and the reasoning behind it are in
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). See
[docs/PERFORMANCE.md](docs/PERFORMANCE.md) for disk usage, benchmarks and the
performance work plan.

Measured on Apple Silicon with the default models, on the synthetic fixture
corpus in [tests/](tests/README.md) - medians of three runs per clip: the first
subtitle about 6 seconds into a clip, a new one every 2-3 seconds after that,
and a word error rate between 4% on a clear read and 23% on a clip of proper
nouns and figures. Recognition is not deterministic and a single run varies by
around twenty points, so those are medians and not results; how the numbers are
produced is documented alongside the harness.

## Platform support

| Platform | State |
|---|---|
| **macOS 14.4+** | Supported - Core Audio process taps, Metal |
| **Windows** | In development - WASAPI loopback |
| **Linux** | In development - PipeWire |

The app builds and runs on Windows and Linux today, but audio capture reports
itself unavailable there, which makes it a window with nothing to listen to.
Everything above capture is platform-independent and already works.

A virtual audio driver such as BlackHole is **not** required on any platform:
capture goes through the native OS APIs.

## Requirements

| | |
|---|---|
| macOS | 14.4 or newer, Apple Silicon or Intel |
| Memory | 8 GB for recognition alone, 16 GB with translation |
| Disk | About 80 MB to 6.7 GB for one recognition model and optional translation |

## Install

### Download it

Download the `arm64.dmg` for Apple Silicon or `x86_64.dmg` for Intel from the
[latest release](https://github.com/glenau/marswind/releases/latest). Open the
image and drag Marswind to Applications.

Marswind is ad-hoc signed and ships without Apple notarization. If macOS
blocks the first launch because it cannot verify the developer, follow these
steps after verifying the download.

1. Open it once and let it be blocked. Press **Done** - not "Move to Bin".
2. **System Settings → Privacy & Security**, scroll down to **Security**. There
   is a line saying Marswind was blocked, and an **Open Anyway** button beside
   it.
3. Press it, authenticate, and confirm once more.

macOS asks once and remembers. The button only appears after a blocked launch
and lasts about an hour; if it is not there, try opening the app again.

Right-clicking the app and choosing Open is the older shortcut for this and
still works on macOS 14. macOS 15 removed it, so the route through Settings is
the one that works everywhere.

### Or build it

Install the Xcode Command Line Tools (`xcode-select --install`), stable
[Rust](https://rustup.rs), [Node.js](https://nodejs.org) 20 or newer with npm,
and [CMake](https://cmake.org) (`brew install cmake` if you use Homebrew). Then
run these commands in Terminal.

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

The script checks your tools, installs the locked npm dependencies as needed,
builds the worker and app, and signs and verifies the bundle before copying it
to `/Applications/Marswind.app`. The first build downloads dependencies and
compiles whisper.cpp and llama.cpp. To install in your own Applications
folder, run `bash scripts/install-macos.sh "$HOME/Applications"`.

### First run

1. Open Marswind from Applications.
2. In **Settings → Models**, install a recognition model. Marswind installs
   the small Silero voice detection model with it. For translation, also
   install a translation model. On a Mac with 16 GB or
   more, the recommended pair is `Large v3 Turbo (compressed)` and
   `Qwen3 4B Instruct` (about 3.1 GB). The recommended pair for 8 GB is
   `Small` and `Qwen3 1.7B` (about 1.8 GB). On Apple Silicon with 16 GB or
   more, Marswind recommends `Hy-MT3 1.8B` for Russian subtitles. It uses
   about 1.9 GB with Whisper Turbo and Silero. Downloads are verified by checksum.
   The default **Automatic** selection follows the recommendation once that
   model is installed. You can also choose a specific model in **Settings → General**.
   [Model sizes and licenses](docs/MODELS.md)
3. Press **Start listening** and allow system audio recording when macOS asks.
   You can change this permission in **System Settings → Privacy & Security →
   Screen & System Audio Recording**. [Apple's audio permission guide](https://support.apple.com/guide/mac-help/mchld6aa7d23/mac)
4. Play something with speech, such as one of the four sample clips in Settings.

Two things worth knowing about a copy you built yourself:

- **It is ad-hoc signed.** The signature is stable for a given build, so the
  audio permission persists - but rebuilding produces a new identity and macOS
  asks for the permission again. A Developer ID certificate is what removes
  this, and there is none yet.
- Quit Marswind before updating a source build, then rerun the install script
  with the same destination.

### Updating

**Settings → About → Check for updates.** It asks GitHub whether there is a
newer release; if there is, it downloads that image into Downloads, checks it
against the checksum published beside it, and shows it in Finder. Installing it
is the same drag as the first time.

Nothing checks on its own. There is no timer and no check at launch, because the
app makes no network request you did not press a button for.

A copy you built yourself updates the way it was installed. Update your
checkout, then rerun `bash scripts/install-macos.sh` with the same destination.

### Building a disk image

```bash
npm run build:dmg
```

Builds the release bundle, signs it and packs it into
`src-tauri/target/Marswind-<version>-<arch>.dmg` - the same image that is
attached to a release, and it carries the same Gatekeeper caveat as the one
above. [docs/RELEASING.md](docs/RELEASING.md) is the checklist around it.

## Development

Build, sign and launch a debug bundle with the following command. Core Audio
process taps require the bundle's signature and usage description.

```bash
npm run dev:macos
```

For checkout layout and build cache cleanup, see
[CONTRIBUTING.md](CONTRIBUTING.md#build-files-and-disk-space).
Apple Silicon users can build with the optional
[Core ML encoder for Whisper Turbo](docs/MODELS.md#optional-core-ml-encoder-on-apple-silicon).

| Command | What it does |
|---|---|
| `npm run dev:macos` | build, sign and launch a debug bundle |
| `npm run install:macos` | build a release bundle and install it |
| `npm run check` | Svelte and TypeScript types |
| `npm run build:dmg` | a signed `.dmg` to hand to somebody else |
| `npm run build:sidecar` | the translation worker on its own |
| `npm run build:icons` | redraw the app icon from `scripts/make-icon.py` |
| `npm run build:social` | redraw the social preview card GitHub shows on a link |
| `npm run licenses` | regenerate `THIRD-PARTY-NOTICES.md` from the lockfiles |

There is no CI: whisper.cpp and llama.cpp are compiled from source and the
pipeline harness plays audio through the system output, so every check is a
local command. [CONTRIBUTING.md](CONTRIBUTING.md) lists them.

## Tests

Unit tests cover the pure logic; the scripts in [tests/](tests/README.md) play
audio through the system output and score what comes back out of the real
pipeline - recognition, translation and latency together.

```bash
npm run build:sidecar
cargo test --manifest-path src-tauri/Cargo.toml
```

Build the sidecar before running Cargo directly on a fresh checkout. The
macOS app build scripts do this automatically.

The pipeline scripts need a built and signed bundle, and models installed:

```bash
npm run dev:macos
tests/run-capture.sh
tests/run-asr.sh
tests/run-pipeline.sh
```

A single run on the fixture corpus varies by around twenty points of word error
rate, so one number on its own means nothing. Compare medians across runs, and
read the transcripts and not only the scores.

## Privacy

- Audio is captured, resampled and recognized **in memory**. It is never written
  to disk and never sent anywhere.
- The only network traffic is what you press a button for: downloading a model,
  or checking for a new version. Nothing runs on a timer or at launch.
- No telemetry, no analytics, no crash reporting, no account.
- Transcripts are written to your app data directory and nowhere else, so the
  History view has something to show. Delete them from inside the app.

## Contributing

Bug reports, ideas and pull requests are welcome.
[CONTRIBUTING.md](CONTRIBUTING.md) covers the setup, the checks, the commit
convention and what review looks for. Please open an issue before starting
anything large - several obvious improvements have already been tried and
reverted with the measurements recorded.

- [Code of Conduct](CODE_OF_CONDUCT.md)
- [Security policy](SECURITY.md) - report vulnerabilities privately, not in an
  issue

## Built on

| | | |
|---|---|---|
| [whisper.cpp](https://github.com/ggml-org/whisper.cpp) | MIT | recognition, and the Silero VAD implementation with it |
| [llama.cpp](https://github.com/ggml-org/llama.cpp) | MIT | translation, in the sidecar |
| [ggml](https://github.com/ggml-org/ggml) | MIT | the tensor library and Metal backend under both |
| [whisper-rs](https://codeberg.org/tazz4843/whisper-rs) | Unlicense | the Rust binding to whisper.cpp |
| [llama-cpp-2](https://github.com/utilityai/llama-cpp-rs) | MIT / Apache-2.0 | the Rust binding to llama.cpp |
| [Silero VAD](https://github.com/snakers4/silero-vad) | MIT | the model that finds phrase boundaries |
| [Tauri](https://tauri.app) | MIT / Apache-2.0 | the window and the process boundary |
| [Svelte](https://svelte.dev) | MIT | the interface |
| [rubato](https://github.com/HEnquist/rubato) | MIT | the FFT resampler in front of whisper |

Everything in the dependency graph, with the license each package is published
under, is in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) - generated from
the lockfiles, and shipped inside the app alongside the license itself.

Models download from Hugging Face when you choose to install them and retain
their publishers' terms. Whisper and Silero use MIT. Qwen3 and Hy-MT3 use
Apache-2.0. Settings shows each license before the download starts.
[Model licenses](docs/MODELS.md)

## License

MIT - see [LICENSE](LICENSE). That covers this repository; it does not cover the
models, and the notices above are not a substitute for the licenses they point
at.
