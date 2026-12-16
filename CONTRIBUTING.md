# Contributing to Marswind

Open an issue before starting a substantial change. Small fixes can go
straight to a pull request. Consult the [architecture](docs/ARCHITECTURE.md)
and [measurements](docs/PERFORMANCE.md) when changing the pipeline.

## Setting up

Use macOS 14.4 or newer and install the Xcode Command Line Tools
(`xcode-select --install`), stable [Rust](https://rustup.rs),
[Node.js](https://nodejs.org) 20 or newer with npm, and
[CMake](https://cmake.org) (`brew install cmake` if you use Homebrew). The
first build compiles whisper.cpp and llama.cpp from source.

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/dev-macos.sh
```

The script installs the locked frontend dependencies as needed and launches a
signed debug bundle. Core Audio process taps use the bundle's signature and
usage description. You can also run the script with `npm run dev:macos`.

## Build files and disk space

Cargo puts native build output in `src-tauri/target/` and `translator/target/`
by default. These directories hold build caches, binaries and bundles. You can
keep native build output outside the checkout by setting `CARGO_TARGET_DIR`
to an absolute path before running any build commands.

To reclaim the default native build caches, first quit any copy of Marswind
running from the checkout and move any `.dmg` files you want to keep out of
`src-tauri/target/`. Then run the following from the checkout root.

```bash
cargo clean --manifest-path src-tauri/Cargo.toml
cargo clean --manifest-path translator/Cargo.toml
```

If you set `CARGO_TARGET_DIR`, `cargo clean` clears that directory. Use a
Marswind-specific output directory to keep other projects' build caches.
`node_modules/` can be recreated with `npm ci`. The app stores downloaded
models in `~/Library/Application Support/com.marswind.app/models/`. Manage
them from **Settings → Models**. [Model storage details](docs/MODELS.md#where-they-live)

## Checks

Run checks locally. Build the translation sidecar before Cargo commands
that build the app, since Tauri validates the bundled sidecar path.

```bash
npm run check
npm run build:sidecar
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo fmt --manifest-path translator/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path translator/Cargo.toml
```

For changes to capture, recognition or translation, compare three runs per
clip before and after the change. Use the same input, settings and machine,
and include the scores and transcript observations in the pull request.
The [test harness](tests/README.md) documents setup, conditions and reporting.

```bash
tests/run-capture.sh
tests/run-asr.sh
tests/run-pipeline.sh --runs 3
```

If dependencies change, run `npm run licenses` to regenerate the notices
bundled with the app.

## Commits

[Conventional Commits](https://www.conventionalcommits.org): `type: summary`,
in the imperative, no full stop.

```
feat: translate a row before recognition closes it
fix: stop the translating indicator on a dropped segment
docs: record the segment-size measurements
```

Types in use: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`,
`chore`.

The body is for **why**, not what - the diff already says what. If a change
came out of a measurement, put the measurement in the body.

## Pull requests

- One change per pull request. A formatting sweep mixed into a bug fix is two
  pull requests.
- Say what you measured, or say that you measured nothing. Both are fine; a
  claim with nothing behind it is not.
- Update [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) if you changed a decision
  it describes, and the README if a user would notice.
- Screenshots for anything visible.

## What review looks for

In roughly this order:

1. **Is it true?** Claims in comments and docs are checked against the code. A
   comment that describes behaviour the code no longer has is a defect.
2. **Does it hold up when things go wrong?** Audio arrives on a real-time
   thread, models take seconds to load, the translator is a separate process
   that can die. Every new path gets asked what happens when its neighbour
   fails.
3. **Does it fit the shapes already here?** One control height, one spacing
   scale, one type scale; strings go through `src/lib/i18n.ts` and are declared
   in `src/lib/locales/en.ts`; Rust commands get a typed wrapper in
   `src/lib/api.ts`.
4. **Comments explain the decision, not the syntax.** The convention in this
   codebase is that a comment says why the obvious approach was not taken. If
   nothing surprising happened, no comment is needed.
5. **No dead ends left behind.** Code that is commented out, a flag with one
   value, a branch that cannot be reached - delete it. Git remembers.

Review is not a gate you have to be perfect for. Push what you have and say
what you are unsure about.

## Architecture

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) is the map: what each process is
for, why translation is a separate binary, and where the boundaries are. Worth
reading before a first change to the pipeline.

## License

By contributing you agree that your work is licensed under the
[MIT License](LICENSE), the same as the rest of the project.
