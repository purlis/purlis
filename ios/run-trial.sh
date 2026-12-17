#!/bin/sh
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# The iPhone trial on a simulator (#9761). Run it in Terminal:
#
#   sh ios/run-trial.sh
#
# It builds the app, makes a simulator of its own, starts the app six times to time it, has a UI
# test press and swipe the page, and writes what it found to ios/build/results/results.txt. It
# deletes its simulator and Xcode's output at the end. It installs nothing.
set -eu

cd "$(dirname "$0")"
bundle=dev.purlis.phone.trial
runs=6
out="$PWD/build/results"
derived="$PWD/build/xcode"
results="$out/results.txt"
udid=""

stop() { echo "Stopped: $1" >&2; exit 1; }
say() { printf '%s\n' "$*" | tee -a "$results"; }

tidy() {
  if [ -n "$udid" ]; then
    xcrun simctl shutdown "$udid" >/dev/null 2>&1 || true
    xcrun simctl delete "$udid" >/dev/null 2>&1 || true
  fi
  rm -rf "$derived"
}

# The load and the disk the trial was told to keep to. FORCE=1 goes on over the load.
load=$(sysctl -n vm.loadavg | awk '{ print int($2) }')
free=$(df -g . | awk 'END { print $4 }')
[ "$free" -ge 25 ] || stop "$free GB of disk is free, and the trial needs 25."
[ "$load" -le 20 ] || [ "${FORCE:-}" = 1 ] ||
  stop "the load is $load, over 20, so times would mean little. Try later, or FORCE=1."
xcrun simctl list runtimes | grep -q '^iOS ' ||
  stop "no iOS simulator is installed yet. See Xcode > Settings > Components."

rm -rf "$out"
mkdir -p "$out"
trap tidy EXIT
trap 'exit 1' INT TERM

echo "1 of 4: the page and the Rust library"
sh build.sh aarch64-apple-ios-sim >"$out/build.log" 2>&1 || stop "see $out/build.log"

echo "2 of 4: the app"
udid=$(xcrun simctl create "purlis trial" "${DEVICE:-iPhone 17}")
xcodebuild build-for-testing -quiet -project Purlis.xcodeproj -scheme Purlis \
  -configuration Release -destination "id=$udid" -derivedDataPath "$derived" \
  >"$out/xcodebuild.log" 2>&1 || stop "see $out/xcodebuild.log"
app="$derived/Build/Products/Release-iphonesimulator/Purlis.app"

say "iPhone trial, $(date '+%Y-%m-%d %H:%M')"
say "$(sw_vers -productVersion) on $(sysctl -n machdep.cpu.brand_string), load $load, $(xcodebuild -version | head -1)"
say "$(xcrun simctl list devices | grep "$udid" | sed 's/^ *//')"
say "$(xcrun simctl list runtimes | grep '^iOS ' | tail -1)"
say ""
say "Size, in KB"
say "  app bundle     $(du -sk "$app" | cut -f1)"
say "  page in it     $(du -sk "$app/web" | cut -f1)"
say "  program in it  $(du -k "$app/Purlis" | cut -f1)"
(cd "$derived" && ditto -c -k --keepParent "$app" app.zip)
say "  zipped         $(du -k "$derived/app.zip" | cut -f1)"

echo "3 of 4: starting the app $runs times"
xcrun simctl bootstatus "$udid" -b >"$out/boot.log" 2>&1 || stop "see $out/boot.log"
xcrun simctl install "$udid" "$app"
kept="$(xcrun simctl get_app_container "$udid" "$bundle" data)/Documents/measured.json"
say ""
say "Start, in ms since the process began (run 1 is the first after the install)"
run=1
while [ "$run" -le "$runs" ]; do
  rm -f "$kept"
  xcrun simctl launch "$udid" "$bundle" -measure >>"$out/launch.log" 2>&1
  waited=0
  # The page's last measure is its scrolling.
  until grep -q '"scrolling"' "$kept" 2>/dev/null || [ "$waited" -ge 40 ]; do
    sleep 1
    waited=$((waited + 1))
  done
  [ "$run" -gt 1 ] || xcrun simctl io "$udid" screenshot "$out/inbox.png" >/dev/null 2>&1 || true
  if [ -f "$kept" ]; then
    cp "$kept" "$out/measured-$run.json"
    say "  run $run: $(plutil -extract app-started raw -o - "$kept" 2>/dev/null | cut -d. -f1) app started, $(plutil -extract page-loaded raw -o - "$kept" 2>/dev/null | cut -d. -f1) page loaded, $(plutil -extract page-drawn raw -o - "$kept" 2>/dev/null | cut -d. -f1) page drawn"
  else
    say "  run $run: the app wrote nothing"
  fi
  xcrun simctl terminate "$udid" "$bundle" >/dev/null 2>&1 || true
  run=$((run + 1))
done
say ""
say "What the last run measured"
if [ -f "$out/measured-$runs.json" ]; then say "$(cat "$out/measured-$runs.json")"; fi

echo "4 of 4: pressing and swiping the page"
say ""
if xcodebuild test-without-building -project Purlis.xcodeproj -scheme Purlis \
  -configuration Release -destination "id=$udid" -derivedDataPath "$derived" \
  -resultBundlePath "$out/touch.xcresult" >"$out/touch.log" 2>&1; then
  say "Touch test: passed"
else
  say "Touch test: FAILED"
  say "$(grep -E 'error:|failed' "$out/touch.log" | head -12)"
fi
xcrun xcresulttool export attachments --path "$out/touch.xcresult" \
  --output-path "$out/pictures" >/dev/null 2>&1 || true

echo
echo "Done. The results are in $results"
