#!/usr/bin/env bash
#
# Builds the translation worker and places it where Tauri expects a sidecar.
#
# The worker is a separate binary because whisper.cpp and llama.cpp cannot share
# a process - see translator/Cargo.toml.

set -euo pipefail

cd "$(dirname "$0")/.."
source scripts/macos-build.sh

TRIPLE=$(rustc -vV | awk '/^host:/ {print $2}')
TARGET_DIR=$(cargo_target_dir translator)

echo "==> building the translation worker for $TRIPLE"
(cd translator && cargo build --locked --release)

mkdir -p src-tauri/binaries
SIDECAR="src-tauri/binaries/marswind-translator-$TRIPLE"
if ! cmp -s "$TARGET_DIR/release/marswind-translator" "$SIDECAR"; then
	cp "$TARGET_DIR/release/marswind-translator" "$SIDECAR"
fi

echo "==> $SIDECAR"
