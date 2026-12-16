# Releasing

Marswind publishes a macOS disk image and a SHA-256 file for each architecture
on GitHub Releases. Build and verify the assets locally on macOS.

## Version numbers

Update the version in the four manifests.

| File | Used by |
|---|---|
| `src-tauri/tauri.conf.json` | App bundle and disk image |
| `package.json` | Frontend package |
| `src-tauri/Cargo.toml` | App crate |
| `translator/Cargo.toml` | Translation worker crate |

Sync `package-lock.json` and both Cargo lockfiles. Update the version badges
in the main and translated READMEs. The About panel reads the bundle version.
The build script stamps the Git commit count into `Info.plist`.

## Before building

Run the [local checks](../CONTRIBUTING.md#checks). If dependencies changed,
regenerate and review `THIRD-PARTY-NOTICES.md` before bundling.

```bash
npm ci
npm run check
npm run build:sidecar
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path translator/Cargo.toml
```

Build and launch the signed debug app. Quit the window before running the
[harness](../tests/README.md) so a second copy does not compete for audio
capture and GPU time.

```bash
npm run dev:macos
# Quit Marswind before running the checks below.
tests/run-capture.sh
tests/run-pipeline.sh --runs 3
```

Review the transcripts and per-clip scores.

## Building the image

```bash
npm run build:dmg
```

The script builds the worker and app, stamps the build number, ad-hoc
signs and verifies the bundle, then packages it with `hdiutil`. The output is
`src-tauri/target/Marswind-<version>-<arch>.dmg` and a matching
`.dmg.sha256`. If set, `CARGO_TARGET_DIR` is the output directory. A native
build produces `arm64` on Apple Silicon or `x86_64` on Intel.

### Intel cross-build on Apple Silicon

Use the `x86_64-apple-darwin` Rust standard library for the active toolchain.
Build both binaries with that target. The sidecar filename must include
the target triple.

```bash
rustup target add x86_64-apple-darwin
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

From the same shell, package the signed bundle and digest.

```bash
version=$(node -p "require('./src-tauri/tauri.conf.json').version")
image="Marswind-$version-x86_64.dmg"
stage=$(mktemp -d)
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
hdiutil create -volname "Marswind $version" -srcfolder "$stage" \
  -fs HFS+ -format UDZO "$CARGO_TARGET_DIR/$image"
(cd "$CARGO_TARGET_DIR" && shasum -a 256 "$image" > "$image.sha256")
```

Rosetta can verify launch and source enumeration on Apple Silicon. Verify
audio permissions, capture and inference performance on a physical Intel Mac.

## Checking the image

For each architecture, open Terminal in the asset directory. Run
`shasum -c` with the matching `.dmg.sha256` filename. Mount the image and
run `codesign --verify --deep --strict` with the path to the mounted
`Marswind.app`. Use a separate Mac or account to test first launch.

1. Mount the image, drag Marswind to Applications and open it. If Gatekeeper
   blocks launch, use **System Settings → Privacy & Security → Open Anyway**.
   Release bundles are ad-hoc signed and are distributed without notarization.
2. Install a recognition model and a translator in **Settings → Models**.
   Verify that Silero installs with the recognition model.
3. Press **Start listening**, grant system audio recording permission and
   play a sample clip from **Settings → General**. Confirm that the original
   captions and their translation appear.
4. Open **Settings → About → Third-party licenses**.
5. Quit while listening, reopen and confirm the transcript appears in History.

To verify download cancellation and retry, run the signed app with an
isolated model directory.

```bash
app=/path/to/Marswind.app/Contents/MacOS/marswind
MARSWIND_SELFTEST_MODELS_DIR="$(mktemp -d)" MARSWIND_SELFTEST=retry-download:tiny "$app"
```

Look for `SELFTEST cancelled tiny` and `SELFTEST PASS installed`.

## Publishing

Put the two images and their two SHA-256 files in one directory and set
`release_dir` to that path. Use the version from the checked-out manifest.

```bash
release_dir=/path/to/release-assets
version=$(node -p "require('./src-tauri/tauri.conf.json').version")
tag="v$version"
git tag -a "$tag" -m "$tag"
git push origin "$tag"
gh release create "$tag" \
  "$release_dir/Marswind-$version-arm64.dmg" \
  "$release_dir/Marswind-$version-arm64.dmg.sha256" \
  "$release_dir/Marswind-$version-x86_64.dmg" \
  "$release_dir/Marswind-$version-x86_64.dmg.sha256" \
  --title "Marswind $version" \
  --notes-file notes.md
```

The in-app updater requires the checksum named after the image with
`.sha256` appended. In the release notes, describe the user-facing changes,
the macOS 14.4 minimum, how to choose the right architecture, the Gatekeeper
step and the first-run model download.
