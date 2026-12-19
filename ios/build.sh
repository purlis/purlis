#!/bin/sh
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# Makes what the Xcode project takes in, under ios/dist: the page and its licence notices, the
# launch screen's colour, the Rust library for one target, and the Swift that UniFFI generates
# for it. It installs nothing, and says what is missing. `test.sh` runs it first.
#
#   sh ios/build.sh [aarch64-apple-ios-sim | aarch64-apple-ios]
set -eu

cd "$(dirname "$0")"
target="${1:-aarch64-apple-ios-sim}"
jobs="${JOBS:-4}"

stop() { echo "Stopped: $1" >&2; exit 1; }

# Homebrew's rustup and rustup's own installer each keep cargo in a folder that a Terminal may
# not look in.
PATH="$PATH:$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:/usr/local/bin"
export PATH
# A person's own settings would put the outputs somewhere else.
unset CARGO_BUILD_TARGET
export CARGO_TARGET_DIR="$PWD/target"
# The app's least iOS, which Xcode's project says too.
export IPHONEOS_DEPLOYMENT_TARGET=17.0

for tool in node rustup cargo xcrun; do
  command -v "$tool" >/dev/null 2>&1 || stop "$tool is not installed, or not on the PATH."
done
[ -d ../app/node_modules ] || stop "the page's packages are missing. Run: (cd app && npm ci)"
rustup target list --installed | grep -qx "$target" ||
  stop "Rust cannot build for $target yet. Run, in ios/: rustup target add $target"
rm -rf dist/web dist/Assets.xcassets
mkdir -p dist/rust dist/swift

echo "The page"
ln -sfn ../../app/node_modules web/node_modules
(cd web && node node_modules/typescript/bin/tsc --noEmit -p .) || stop "the page has a type error."
(cd web && node node_modules/vite/bin/vite.js build --config vite.config.ts --logLevel error) ||
  stop "the page did not build."
node ../tools/third-party-notices.mjs --phone --out dist/web/THIRD-PARTY-NOTICES >/dev/null ||
  stop "a package the app ships has no licence text. See: node tools/third-party-notices.mjs --phone"

echo "The launch screen"
node launch-ground.mjs dist || stop "the theme's ground could not be read."

echo "The Rust library for $target"
cargo rustc --locked -j "$jobs" --release -p purlis-phone-bridge --lib \
  --crate-type staticlib --target "$target" || stop "the Rust library did not build."
cp "target/$target/release/libpurlis_phone.a" dist/rust/

echo "The Swift that calls it"
# Read from a build for this Mac: what a library exports is the same for every target.
unset IPHONEOS_DEPLOYMENT_TARGET
cargo rustc --locked -j "$jobs" -p purlis-phone-bridge --lib --crate-type cdylib ||
  stop "the Rust library did not build for this Mac."
cargo run --locked -q -j "$jobs" -p purlis-phone-bridge --features bindgen \
  --bin uniffi-bindgen -- generate --library target/debug/libpurlis_phone.dylib \
  --language swift --no-format --out-dir dist/swift || stop "UniFFI wrote no Swift."
# Swift finds a C module by this name.
mv dist/swift/purlis_phoneFFI.modulemap dist/swift/module.modulemap
