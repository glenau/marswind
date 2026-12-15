#!/usr/bin/env bash
#
# Builds a release Marswind.app and installs it into /Applications.
#
# Two things this does that `npm run tauri build` on its own does not:
#
#   - builds the translation worker first, because Tauri bundles it as a sidecar
#     and the build fails without it;
#   - ad-hoc signs the finished bundle. Core Audio process taps refuse to work
#     in an unsigned app: the permission record is keyed to a signing identity
#     and its usage description.
#
# An ad-hoc signature is stable as long as the binary is, so the Audio Recording
# permission granted to this build survives launches - but a rebuild is a new
# identity and macOS asks again. A Developer ID certificate is what removes that.
#
# Usage: bash scripts/install-macos.sh [INSTALL_DIR]

set -euo pipefail

cd "$(dirname "$0")/.."
source scripts/macos-build.sh

if [[ $# -gt 1 ]]; then
	echo "Usage: bash scripts/install-macos.sh [INSTALL_DIR]" >&2
	exit 2
fi

prepare_macos_build

INSTALL_DIR=${1:-/Applications}
mkdir -p -- "$INSTALL_DIR"
INSTALL_DIR=$(cd -- "$INSTALL_DIR" && pwd -P)
if [[ ! -w $INSTALL_DIR ]]; then
	echo "Cannot write to $INSTALL_DIR. Use: bash scripts/install-macos.sh \"\$HOME/Applications\"" >&2
	exit 1
fi
DESTINATION="$INSTALL_DIR/Marswind.app"
if [[ -e $DESTINATION && ! -d $DESTINATION ]]; then
	echo "Cannot install over $DESTINATION because it is a file." >&2
	exit 1
fi

APP="$(cargo_target_dir src-tauri)/release/bundle/macos/Marswind.app"
build_macos_app "$APP"

# Copy and verify before moving the old app. The temporary directory is on the
# destination volume so the final move does not have to copy anything.
STAGE=$(mktemp -d "$INSTALL_DIR/.marswind-install.XXXXXX")
rename_bundle() {
	# Unlike mv, rename fails if the destination is a nonempty directory. A
	# concurrent installation cannot make this one place an app inside it.
	node -e 'require("node:fs").renameSync(process.argv[1], process.argv[2])' "$1" "$2"
}
cleanup() {
	if [[ -e $STAGE/previous.app || -L $STAGE/previous.app ]]; then
		if [[ ! -e $DESTINATION && ! -L $DESTINATION ]]; then
			rename_bundle "$STAGE/previous.app" "$DESTINATION" || {
				echo "Previous app is available at $STAGE/previous.app" >&2
				return 1
			}
		fi
	fi
	rm -rf -- "$STAGE"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

echo "==> Installing to $DESTINATION"
ditto "$APP" "$STAGE/Marswind.app"
codesign --verify --deep --strict --verbose=1 "$STAGE/Marswind.app"
if [[ -e $DESTINATION || -L $DESTINATION ]]; then
	mv "$DESTINATION" "$STAGE/previous.app"
fi
rename_bundle "$STAGE/Marswind.app" "$DESTINATION"

echo
echo "Installed. Open it with:"
printf '    open %q\n' "$DESTINATION"
echo
echo "Allow Audio Recording when macOS asks. Open Settings and install a"
echo "recognition model for captions. Install a translation model if you want translation."
