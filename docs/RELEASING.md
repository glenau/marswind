# Releasing

Cutting a release is a `.dmg` and a GitHub release page. There is no CI to do
any of it - the build compiles whisper.cpp and llama.cpp from source and the
pipeline harness plays audio through the system output, so every step below runs
on a Mac somebody is sitting at.

## Version numbers

The version is written in four files, and they have to agree:

| File | What reads it |
|---|---|
| `src-tauri/tauri.conf.json` | the bundle and the disk image name |
| `package.json` | npm |
| `src-tauri/Cargo.toml` | the crate |
| `translator/Cargo.toml` | the worker crate |

Keep the app version in sync in `package-lock.json` and both Cargo
lockfiles. Update the version badges in the main and translated READMEs and the
supported-versions table in `SECURITY.md`. The About panel reads the version
from the running bundle.

The build number beside it is the commit count, stamped into `Info.plist` by
`scripts/stamp-build.sh` on every bundled build. Nothing to bump.

```bash
grep -rn '"version"\|^version' package.json src-tauri/tauri.conf.json \
  src-tauri/Cargo.toml translator/Cargo.toml
```

## Before building

```bash
npm ci
npm run licenses          # THIRD-PARTY-NOTICES.md, if a dependency moved
npm run check
npm run build:sidecar     # cargo will not build src-tauri without it
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo fmt --manifest-path translator/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path translator/Cargo.toml
```

`npm run licenses` should leave the file unchanged unless a dependency actually
moved. It is generated from the lockfiles and reproducible across installs, so a
diff here means something in the graph changed and the notices shipped inside the
app were about to be wrong.

Then the pipeline, because unit tests cannot tell you that the app still hears
anything:

```bash
npm run dev:macos
# Quit the app window before running the harness.
tests/run-capture.sh
tests/run-pipeline.sh --runs 3
```

Read the transcripts, not only the scores. A single run varies by around twenty
points of word error rate, and nothing else may be on the GPU while it runs -
[tests/README.md](../tests/README.md) explains both.

## Building the image

```bash
npm run build:dmg
```

Produces `src-tauri/target/Marswind-<version>-<arch>.dmg`, around 13 MB. The
image and its checksum go under `CARGO_TARGET_DIR` when you set it. The
script builds the worker, builds the release bundle, stamps the build number,
ad-hoc signs the app **before** packing it, and lays the image out with
`hdiutil`. The order is the point: what a user copies out of the image is the
app, so the app is what has to be signed.

The release script builds for the host architecture and names the image from
`uname -m`. Apple Silicon produces `arm64` and Intel produces `x86_64`.

### Intel cross-build on Apple Silicon

Use an ARM-host Cargo and compiler with the `x86_64-apple-darwin` standard
library from the same Rust release. Build both binaries for the explicit
target, using the target triple in the sidecar's filename.

```bash
target=x86_64-apple-darwin
export MACOSX_DEPLOYMENT_TARGET=14.4
export CARGO_TARGET_DIR="$(mktemp -d)"
npm ci
cargo build --manifest-path translator/Cargo.toml --release --locked --target "$target"
mkdir -p src-tauri/binaries
cp "$CARGO_TARGET_DIR/$target/release/marswind-translator" \
  "src-tauri/binaries/marswind-translator-$target"
npm run tauri build -- --target "$target" --bundles app --no-sign -- --locked
app="$CARGO_TARGET_DIR/$target/release/bundle/macos/Marswind.app"
bash scripts/stamp-build.sh "$app"
codesign --force --deep --sign - --identifier com.marswind.app "$app"
codesign --verify --deep --strict --verbose=2 "$app"
file "$app"/Contents/MacOS/*
```

For the disk image, stage the signed app and an `Applications` symlink,
then use the `hdiutil create` and SHA-256 steps from the release script.
Xcode 27 ships ARM-host tools. Use Xcode 26 or earlier when building on a
physical Intel Mac. [Apple Xcode 27 release notes](https://developer.apple.com/documentation/xcode-release-notes/xcode-27-release-notes) · [Tauri sidecars](https://v2.tauri.app/develop/sidecar/)

On the M4 Pro, both the ARM and Intel DMGs passed image checksum and strict
bundle-signature verification. The Intel build launched through Rosetta
and enumerated Core Audio sources. Use a physical Intel Mac to verify capture
permission, audio capture and Metal performance. Record the scope of Intel
validation in the release notes.

## Checking the image

The build machine is the one computer where a signing problem cannot show
itself, so check it somewhere else - a second Mac, or at least a second account.

1. Mount the `.dmg`, drag Marswind to Applications.
2. Open it. **macOS should refuse**, because the image is not notarized. That is
   expected and documented; confirm the way through works - System Settings →
   Privacy & Security → **Open Anyway**, on the macOS version you are testing.
   Right-click → Open was the way through until macOS 15 removed it, so the
   instructions have to be checked against the newest macOS rather than the one
   you remember.
3. Say yes to the Audio Recording prompt.
4. Install a recognition model and a translation model from Settings.
5. Play a sample clip from Settings and watch subtitles and a translation
   appear.
6. Settings → About → **Third-party licenses** opens.
7. Quit while it is still listening. It should exit cleanly and the session
   should be in History afterwards.

Step 2 is the one people file issues about. Step 7 is the one that used to
crash.

For an isolated model download smoke test, point the signed app at an empty
directory. This cancels an active download, checks partial-file cleanup, and
verifies a second download against the catalog checksum.

```bash
app=/path/to/Marswind.app/Contents/MacOS/marswind
MARSWIND_SELFTEST_MODELS_DIR="$(mktemp -d)" MARSWIND_SELFTEST=retry-download:tiny "$app"
```

Look for `SELFTEST cancelled tiny` and `SELFTEST PASS installed`.

## Publishing

```bash
git tag -a v0.2.0 -m "v0.2.0"
git push origin v0.2.0
gh release create v0.2.0 \
  src-tauri/target/Marswind-0.2.0-arm64.dmg \
  src-tauri/target/Marswind-0.2.0-arm64.dmg.sha256 \
  src-tauri/target/Marswind-0.2.0-x86_64.dmg \
  src-tauri/target/Marswind-0.2.0-x86_64.dmg.sha256 \
  --title "Marswind 0.2.0" \
  --notes-file notes.md
```

**Both files, every time.** The in-app update check refuses a release whose
image has no `.sha256` beside it, because a download it cannot verify is one it
should not save. Leave the digest off and everyone on the previous version is
told there is nothing new.

The release notes should carry, every time:

- **what changed**, in the language a user would use;
- **the requirement**: macOS 14.4 or newer, Apple Silicon or Intel;
- **the Gatekeeper step**, spelled out rather than linked. Somebody who has just
  downloaded a `.dmg` and been told it is damaged does not go looking for a
  README;
- **which architecture** the image was built for;
- **that models are downloaded on first run**, around 3 GB, and that the app is
  a window with nothing to say until they are.

## Not notarized

Every release carries the Gatekeeper caveat because there is no paid Apple
Developer ID certificate behind this project. If one is ever added, the change
is `codesign` with the identity instead of `-`, then `xcrun notarytool submit`
and `xcrun stapler staple` in `scripts/build-dmg.sh` - and the reward is that
the Audio Recording permission survives a rebuild, since the permission record
is keyed to the signing identity. Ad-hoc signing gives every build a new one.
