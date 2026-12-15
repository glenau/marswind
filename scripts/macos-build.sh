#!/usr/bin/env bash
# Shared setup for the native macOS build scripts. Source from the checkout root.

# Tauri runs Cargo from src-tauri. Resolve any relative override before changing
# directories so Cargo and the shell scripts agree on where to find the bundle.
if [[ -n ${CARGO_TARGET_DIR:-} && $CARGO_TARGET_DIR != /* ]]; then
	export CARGO_TARGET_DIR="$PWD/$CARGO_TARGET_DIR"
fi

cargo_target_dir() {
	(cd "$1" && cargo metadata --format-version 1 --no-deps --locked) |
		node -p 'JSON.parse(require("node:fs").readFileSync(0, "utf8")).target_directory'
}

prepare_macos_build() {
	if [[ $(uname -s) != Darwin ]]; then
		echo "Building the Marswind app requires macOS." >&2
		return 1
	fi
	if ! command -v cargo >/dev/null || ! command -v rustc >/dev/null; then
		echo "Install stable Rust from https://rustup.rs and reopen your terminal." >&2
		return 1
	fi
	if ! command -v node >/dev/null || ! command -v npm >/dev/null ||
		! node -e 'process.exit(Number(process.versions.node.split(".")[0]) < 20 ? 1 : 0)'; then
		echo "Install Node.js 20 or newer with npm from https://nodejs.org." >&2
		return 1
	fi
	if ! xcrun --sdk macosx --find clang >/dev/null 2>&1; then
		echo "Install the Xcode Command Line Tools with: xcode-select --install" >&2
		return 1
	fi
	if ! command -v cmake >/dev/null; then
		echo "Install CMake from https://cmake.org or run: brew install cmake" >&2
		return 1
	fi
	if [[ ! -x node_modules/.bin/tauri || ! -f node_modules/.package-lock.json ||
		package.json -nt node_modules/.package-lock.json ||
		package-lock.json -nt node_modules/.package-lock.json ]]; then
		echo "==> Installing locked frontend dependencies"
		npm ci --include=dev
	fi
}

build_macos_app() {
	local app=$1
	shift

	if [[ ${MARSWIND_COREML:-0} == 1 ]]; then
		if [[ $(uname -m) != arm64 ]]; then
			echo "The Core ML build option requires Apple Silicon." >&2
			return 1
		fi
		set -- --features coreml "$@"
	fi

	echo "==> Building the translation worker"
	bash scripts/build-sidecar.sh

	echo "==> Building the macOS bundle"
	npm run tauri build -- --bundles app --no-sign "$@" -- --locked

	echo "==> Stamping the build number"
	bash scripts/stamp-build.sh "$app"

	echo "==> Ad-hoc signing"
	codesign --force --deep --sign - --identifier com.marswind.app "$app"
	codesign --verify --deep --strict --verbose=1 "$app"
}
