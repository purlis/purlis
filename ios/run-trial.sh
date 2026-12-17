#!/bin/sh
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# The iPhone trial on a simulator (#9761). Run it in Terminal:
#
#   sh ios/run-trial.sh
#
# It builds the app, makes a simulator of its own, starts the app six times to time it, has UI
# tests press, swipe and read the page, and writes what it found to ios/dist/results/results.txt. It
# deletes its simulator and Xcode's output at the end. It installs nothing. Where it stops, its
# last line says why.
set -eu

cd "$(dirname "$0")"
bundle=dev.purlis.phone.trial
runs=6
out="$PWD/dist/results"
derived="$PWD/dist/xcode"
results="$out/results.txt"
udid=""

stop() { echo "Stopped: $1" >&2; exit 1; }

# Stops on the first line of the log `$2` that says what went wrong, or its last line.
stop_on() {
  why=$(grep -m 1 -E '^Stopped: |error: |error\[|Error Domain|not found' "$2" || tail -n 1 "$2")
  stop "$1: ${why#Stopped: } (all of it: $2)"
}

say() { printf '%s\n' "$*" | tee -a "$results"; }

tidy() {
  if [ -n "$udid" ]; then
    xcrun simctl shutdown "$udid" >/dev/null 2>&1 || true
    xcrun simctl delete "$udid" >/dev/null 2>&1 || true
  fi
  rm -rf "$derived"
}

# A moment the app measured, in whole milliseconds.
moment() { plutil -extract "$1" raw -o - "$kept" 2>/dev/null | cut -d. -f1; }

xcodebuild -version >/dev/null 2>&1 ||
  stop "Xcode is not the selected developer folder. See: xcode-select -p"
xcrun simctl list runtimes 2>/dev/null | grep -q '^iOS ' ||
  stop "no iOS simulator is installed, or it does not answer. See Xcode > Settings > Components."

# The load and the disk the trial was told to keep to. FORCE=1 goes on over the load.
load=$(sysctl -n vm.loadavg | awk '{ print int($2) }')
free=$(df -g . | awk 'END { print $4 }')
[ "$free" -ge 25 ] || stop "$free GB of disk is free, and the trial needs 25."
[ "$load" -le 20 ] || [ "${FORCE:-}" = 1 ] ||
  stop "the load is $load, over 20, so times would mean little. Try later, or put FORCE=1 first."

rm -rf "$out" "$derived"
mkdir -p "$out"
trap tidy EXIT
trap 'exit 1' INT TERM

echo "1 of 4: the page and the Rust library"
sh build.sh aarch64-apple-ios-sim >"$out/build.log" 2>&1 || stop_on "step 1" "$out/build.log"

echo "2 of 4: the app"
udid=$(xcrun simctl create "purlis trial" "${DEVICE:-iPhone 17}" 2>"$out/create.log") ||
  stop_on "no simulator could be made" "$out/create.log"
xcodebuild build-for-testing -quiet -project Purlis.xcodeproj -scheme Purlis \
  -configuration Release -destination "id=$udid" -derivedDataPath "$derived" \
  >"$out/xcodebuild.log" 2>&1 || stop_on "step 2, the Xcode build" "$out/xcodebuild.log"
app="$derived/Build/Products/Release-iphonesimulator/Purlis.app"
[ -d "$app" ] || stop "step 2: Xcode built no app at $app"

say "iPhone trial, $(date '+%Y-%m-%d %H:%M')"
say "macOS $(sw_vers -productVersion) on $(sysctl -n machdep.cpu.brand_string), load $load, $(xcodebuild -version | head -1)"
say "$(xcrun simctl list devices | grep "$udid" | sed 's/^ *//')"
say "$(xcrun simctl list runtimes | grep '^iOS ' | tail -1)"
say ""
say "Size, in KB"
say "  app bundle     $(du -sk "$app" | cut -f1)"
say "  page in it     $(du -sk "$app/web" | cut -f1)"
say "  program in it  $(du -k "$app/Purlis" | cut -f1)"
ditto -c -k --keepParent "$app" "$derived/app.zip"
say "  zipped         $(du -k "$derived/app.zip" | cut -f1)"

echo "3 of 4: starting the app $runs times"
xcrun simctl bootstatus "$udid" -b >"$out/boot.log" 2>&1 ||
  stop_on "the simulator did not start" "$out/boot.log"
xcrun simctl install "$udid" "$app" >"$out/install.log" 2>&1 ||
  stop_on "the app did not install" "$out/install.log"
home=$(xcrun simctl get_app_container "$udid" "$bundle" data 2>"$out/install.log") ||
  stop_on "the installed app has no folder" "$out/install.log"
kept="$home/Documents/measured.json"
say ""
say "Start, in ms since the process began (run 1 is the first after the install)"
run=1
while [ "$run" -le "$runs" ]; do
  rm -f "$kept"
  xcrun simctl launch "$udid" "$bundle" -measure >"$out/launch.log" 2>&1 ||
    stop_on "the app did not start" "$out/launch.log"
  waited=0
  # The page's last measure is its scrolling.
  until grep -q '"scrolling"' "$kept" 2>/dev/null || [ "$waited" -ge 40 ]; do
    sleep 1
    waited=$((waited + 1))
  done
  [ "$run" -gt 1 ] || xcrun simctl io "$udid" screenshot "$out/inbox.png" >/dev/null 2>&1 || true
  if [ -f "$kept" ]; then
    cp "$kept" "$out/measured-$run.json"
    say "  run $run: $(moment app-started) app started, $(moment page-loaded) page loaded, $(moment page-drawn) page drawn"
  else
    say "  run $run: the app wrote nothing"
  fi
  xcrun simctl terminate "$udid" "$bundle" >/dev/null 2>&1 || true
  run=$((run + 1))
done
say ""
say "What the last run measured"
if [ -f "$out/measured-$runs.json" ]; then say "$(cat "$out/measured-$runs.json")"; fi

echo "4 of 4: pressing, swiping and reading the page"
say ""
code=0
xcodebuild test-without-building -project Purlis.xcodeproj -scheme Purlis \
  -configuration Release -destination "id=$udid" -derivedDataPath "$derived" \
  -resultBundlePath "$out/touch.xcresult" >"$out/touch.log" 2>&1 || code=$?
say "Tests on the page (xcodebuild ended with $code)"
say "$(grep -E "^Test Case .*(passed|failed)|error: " "$out/touch.log" | sed 's/^/  /')"
xcrun xcresulttool export attachments --path "$out/touch.xcresult" \
  --output-path "$out/pictures" >/dev/null 2>&1 || true

echo
echo "Done. The results are in $results"
