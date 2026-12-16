<div align="center">

<img src="src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**Offline live subtitles and translation for your Mac’s audio.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#platform-support)
[![Version](https://img.shields.io/badge/version-0.2.2-brightgreen.svg)](https://github.com/glenau/marswind/releases/latest)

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

Marswind transcribes the audio playing on your Mac and shows the translation
beside the original as the speaker talks. It can listen to all system audio or
a single application, such as a browser or video player. Once the models are
installed, recognition and translation run offline on your Mac.

## What it does

- Captures system audio through Core Audio process taps without a virtual driver.
- Detects the spoken language by default. Subtitles show a live draft and keep
  confirmed words stable.
- Streams translation as confirmed fragments become available, even while the
  original subtitle is still growing.
- Installs and removes models in Settings. The catalog offers six Whisper
  models, four translation models and Silero for voice activity detection.
- Keeps session transcripts in History, where you can export them as text,
  SRT or JSON.
- Includes four sample clips, light and dark themes, and adjustable
  interface size.

### Languages

The interface and translation support English, Russian, German, Spanish,
French, Italian, Portuguese, Polish, Turkish, Ukrainian, Chinese, Japanese
and Korean. Speech recognition supports the languages available in Whisper.
On first launch the interface and translation target use the first supported
system language, with English as the fallback.

## How it works

```text
System audio → 16 kHz mono → Silero VAD → whisper.cpp → original subtitles
                                                   ↘ llama.cpp → translation
```

The audio buffer starts filling while the models load. Whisper runs on Metal
on macOS, and translation runs in a separate llama.cpp process. On Apple
Silicon, Silero can reuse its work as an audio window grows, and the standard
build uses a shorter encoder context for English speech with Large v3 Turbo.

- [Architecture and streaming pipeline](docs/ARCHITECTURE.md)
- [Benchmark results for latency, recognition and translation](docs/PERFORMANCE.md)

## Platform support

System audio capture is available on macOS 14.4 or newer, on Apple Silicon and
Intel. The Windows and Linux backends currently report capture as unavailable.

## Requirements

| | |
|---|---|
| macOS | 14.4 or newer |
| Recommended memory | 8 GB for recognition, 16 GB with translation |
| Model storage | About 80 MB to 6.7 GB for one recognition model, Silero and optional translation |

## Install

### Download it

Get the `-arm64.dmg` for Apple Silicon or `-x86_64.dmg` for Intel from the
[latest release](https://github.com/glenau/marswind/releases/latest). Open
the image and drag Marswind to Applications.

Release bundles are ad-hoc signed and distributed without Apple notarization.
If Gatekeeper blocks the first launch, verify the image against its published
SHA-256, then go to **System Settings → Privacy & Security → Open Anyway** and
confirm.

### Or build it

Install the Xcode Command Line Tools (`xcode-select --install`), stable
[Rust](https://rustup.rs), [Node.js](https://nodejs.org) 20 or newer with npm,
and [CMake](https://cmake.org).

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

The script installs locked frontend dependencies as needed, builds the
translation worker and app, then signs and verifies the bundle before copying
it to `/Applications/Marswind.app`. To install in your own Applications
folder, run `bash scripts/install-macos.sh "$HOME/Applications"`.

### First run

1. Open Marswind. In **Settings → Models**, install a recognition model.
   Marswind downloads Silero with it. Install a translation model if you
   want translated subtitles. Model downloads are verified with SHA-256.
2. Use **Automatic** to follow the recommended installed model. With 16 GB
   or more, the recommended pair is **Large v3 Turbo (compressed)** and
   **Qwen3 4B Instruct** (about 3.1 GB on disk). With 8 to under 16 GB,
   it is **Small** and **Qwen3 1.7B** (about 1.8 GB). If the recommended
   model is absent, Automatic uses the first installed model of that kind.
   Choose a specific model in **Settings → General**, where you can also turn
   translation off. [Model sizes and licenses](docs/MODELS.md)
3. Press **Start listening** and grant system audio recording permission when
   macOS asks. You can manage this under **System Settings → Privacy &
   Security → Screen & System Audio Recording**.
4. Play something with speech. **Settings → General** includes sample clips
   for a quick check.

### Updating

In **Settings → About**, choose **Check for updates**. If an update is
available, choose **Download**. Marswind downloads the image matching the
running app's architecture, verifies its SHA-256 and reveals it in Downloads.
Open the image and replace the app in Applications.

For a source install, quit Marswind, update your checkout and rerun the
install script with the same destination. A new ad-hoc signed build may ask
for audio recording permission again.

## Development

```bash
npm run dev:macos
```

This builds, signs and launches a debug bundle with the usage description
required for Core Audio capture.

| Command | What it does |
|---|---|
| `npm run check` | Check Svelte and TypeScript |
| `npm run build:sidecar` | Build the translation worker for direct Cargo commands |
| `npm run build:dmg` | Build a signed disk image and its SHA-256 file |
| `npm run build:icons` | Regenerate app icons |
| `npm run build:social` | Regenerate the GitHub social preview |
| `npm run licenses` | Regenerate third-party notices from the lockfiles |

See [CONTRIBUTING.md](CONTRIBUTING.md) for local checks and build cache
management, [RELEASING.md](docs/RELEASING.md) for packaging, and
[MODELS.md](docs/MODELS.md#optional-core-ml-encoder-on-apple-silicon) for the
optional Core ML encoder.

## Tests

Run the unit tests after building the sidecar.

```bash
npm run build:sidecar
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path translator/Cargo.toml
```

The [test harness](tests/README.md) runs the signed app against system audio
and measures capture, recognition, translation and latency.

## Privacy

- During normal use, captured audio stays in memory. Audio and transcripts
  are processed locally.
- Model downloads and update checks or downloads start from user actions.
  There are no scheduled checks, accounts, telemetry or crash reports.
- Session transcripts and their exports are stored in the app data directory.
  You can delete transcripts from History.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup and pull requests,
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) for participation, and
[SECURITY.md](SECURITY.md) for private vulnerability reporting.

## License

Marswind is distributed under the [MIT License](LICENSE).
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) lists dependency licenses.
Model weights are downloaded from their publishers and use the terms shown in
[MODELS.md](docs/MODELS.md).
