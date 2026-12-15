#!/usr/bin/env bash
#
# Builds and launches a debug .app bundle on macOS.
#
# `npm run tauri dev` runs a bare executable with no Info.plist and no code
# signature. Core Audio process taps refuse to work in that shape: the
# permission prompt is keyed to a signing identity and its usage description, so
# capture always fails. This script produces a real bundle, ad-hoc signs it, and
# launches it.
#
# Note that an ad-hoc signature changes on every build, so macOS treats each
# build as a new app and asks for the Audio Recording permission again. A
# Developer ID certificate is what removes that.

set -euo pipefail

cd "$(dirname "$0")/.."
source scripts/macos-build.sh

prepare_macos_build
APP="$(cargo_target_dir src-tauri)/debug/bundle/macos/Marswind.app"
build_macos_app "$APP" --debug

echo "==> Launching"
open "$APP"
echo "Logs: log stream --predicate 'process == \"Marswind\"' --level info"
