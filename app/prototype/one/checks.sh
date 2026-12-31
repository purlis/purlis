#!/bin/sh
# PROTOTYPE (#10909), throwaway. Every check of the one page, one browser at a time, on a copy of the build, so the
# next one can be built meanwhile. `sh one/checks.sh [name ...]`; what was wrong is printed, and a line for each.
cd "$(dirname "$0")/.." || exit 1
DIST="$PWD/dist/held"; export DIST
mkdir -p "$DIST" && cp dist/one.html "$DIST/one.html"
echo "build $(cat one/build.json)"
all="round14 round13 edges seen axe2 round6 round7 round8 round9 round10 round11 round12 round5 round4 round4-pane round2 round3 round1 agree ring wcag attack-list attack-pane settings-press settings-mend tabs mend rules try findings yes heard commands words places done pieces truth jumps bars shifts turns nothing twice writer judge calmlist ruled hour runsout onething"
# LANES=3: three parts beside each other, each with a browser of its own. Without it one at a time.
if [ -z "$1" ] && [ "${LANES:-1}" -gt 1 ]; then
  n=0; for one in $all; do eval "p$((n % LANES))=\"\$p$((n % LANES)) $one\""; n=$((n + 1)); done
  n=0; while [ $n -lt "$LANES" ]; do eval "sh one/checks.sh \$p$n &"; n=$((n + 1)); done
  wait; exit
fi
for one in ${*:-$all}; do
  case $one in
    round4-pane) set -- one/round4.mjs pane ;;
    round4) set -- one/round4.mjs list ;;
    attack-*) set -- notices/attack.mjs "${one#attack-}" ;;
    settings-*) set -- "settings/${one#settings-}.mjs" ;;
    tabs) set -- whole/tabchecks.mjs head ;;
    mend|rules|try) set -- "notices/$one.mjs" ;;
    *) set -- "one/$one.mjs" ;;
  esac
  node "$@" > "$DIST/$one.txt" 2>&1; code=$?
  echo "== $one: ended $code, $(grep -c '^ *ok' "$DIST/$one.txt") ok, $(grep -c 'BAD' "$DIST/$one.txt") bad. $(tail -1 "$DIST/$one.txt" | cut -c1-140)"
  grep 'BAD\|Error:' "$DIST/$one.txt" | cut -c1-300 | head -12
done
echo "every check is over"
