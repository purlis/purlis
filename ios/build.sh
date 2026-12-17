#!/bin/sh
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# Makes what the Xcode project takes in, under ios/build: the page, the Rust library for one
# target, and the Swift that UniFFI generates for it. It installs nothing: run `npm ci` in app/
# first.
#
#   sh ios/build.sh [aarch64-apple-ios-sim | aarch64-apple-ios]
set -eu

cd "$(dirname "$0")"
target="${1:-aarch64-apple-ios-sim}"
jobs="${JOBS:-4}"
# The app's least iOS, which Xcode's project says too.
export IPHONEOS_DEPLOYMENT_TARGET=17.0

[ -d ../app/node_modules ] || { echo "Run npm ci in app/ first." >&2; exit 1; }
mkdir -p build/rust build/swift

echo "The page"
ln -sfn ../../app/node_modules web/node_modules
(cd web && node node_modules/typescript/bin/tsc --noEmit -p . &&
  node node_modules/vite/bin/vite.js build --config vite.config.ts --logLevel warn)

echo "The Rust library for $target"
cargo rustc --locked -j "$jobs" --release -p purlis-phone-bridge --lib \
  --crate-type staticlib --target "$target"
cp "target/$target/release/libpurlis_phone.a" build/rust/

echo "The Swift that calls it"
# Read from a build for this Mac: what a library exports is the same for every target.
env -u IPHONEOS_DEPLOYMENT_TARGET cargo rustc --locked -j "$jobs" -p purlis-phone-bridge \
  --lib --crate-type cdylib
env -u IPHONEOS_DEPLOYMENT_TARGET cargo run --locked -q -j "$jobs" -p purlis-phone-bridge \
  --features bindgen --bin uniffi-bindgen -- generate --library \
  target/debug/libpurlis_phone.dylib --language swift --no-format --out-dir build/swift
# Swift finds a C module by this name.
mv build/swift/purlis_phoneFFI.modulemap build/swift/module.modulemap
