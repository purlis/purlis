#!/bin/sh
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# Every test of the iPhone app (#9910): the launch screen's script, the bridge's Rust, and, on a
# simulator of its own, the app's unit and UI tests. CI's `ios` job runs it; so can a person, in
# Terminal:
#
#   sh ios/test.sh
#
# It builds for the simulator only, so it needs no signing. It deletes its simulator and Xcode's
# output at the end, and writes the test results to ios/dist/results. DEVICE names the simulator
# to make (an iPhone the installed Xcode has); by default, the newest iPhone it offers.
set -eu

cd "$(dirname "$0")"
out="$PWD/dist/results"
derived="$PWD/dist/xcode"
udid=""

stop() { echo "Stopped: $1" >&2; exit 1; }

tidy() {
  if [ -n "$udid" ]; then
    xcrun simctl shutdown "$udid" >/dev/null 2>&1 || true
    xcrun simctl delete "$udid" >/dev/null 2>&1 || true
  fi
  rm -rf "$derived"
}

xcodebuild -version >/dev/null 2>&1 ||
  stop "Xcode is not the selected developer folder. See: xcode-select -p"

echo "The launch screen's script, the page's own rules, and what an approval asks for"
node --test launch-ground.test.mjs page.test.mjs approvals.test.mjs

echo "The bridge's Rust"
PATH="$PATH:$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin" cargo test --locked -p purlis-phone-bridge ||
  bridge=failed

sh build.sh aarch64-apple-ios-sim

echo "The page as it was built"
node --test built-page.test.mjs

rm -rf "$out" "$derived"
mkdir -p "$out"
trap tidy EXIT
trap 'exit 1' INT TERM

# The newest iPhone that the newest installed iOS runtime runs, as `simctl list -j` names it.
# An iPod touch is in the iPhone family there, so a device is picked by its name.
device="${DEVICE:-$(xcrun simctl list runtimes -j |
  node -e 'const all = JSON.parse(require("fs").readFileSync(0, "utf8")).runtimes;
    const ios = all.filter((one) => one.platform === "iOS" && one.isAvailable);
    const phones = (ios.at(-1)?.supportedDeviceTypes ?? []).filter((one) =>
      one.name.startsWith("iPhone"));
    process.stdout.write(phones.at(-1)?.name ?? "")')}"
[ -n "$device" ] || stop "this Xcode offers no iPhone simulator. See Xcode > Settings > Components."
udid=$(xcrun simctl create "purlis tests" "$device") || stop "no $device simulator could be made."
echo "The app's tests, on a $device simulator"
xcodebuild test -project Purlis.xcodeproj -scheme Purlis -destination "id=$udid" \
  -derivedDataPath "$derived" -resultBundlePath "$out/tests.xcresult"
[ -z "${bridge:-}" ] || stop "the bridge's tests failed."
