#!/bin/sh
# PROTOTYPE (#10909), throwaway. The three prototypes' own press scripts on the one page, one browser at a
# time: `sh prototype/one/scripts.sh`, or with names. Each says how long it took.
cd "$(dirname "$0")/../.." || exit 1
out="${TMPDIR:-/tmp}/one-scripts"; mkdir -p "$out"
run() { name=$1; shift; from=$(date +%s); perl -e 'alarm 280; exec @ARGV' node "$@" > "$out/$name.log" 2>&1; echo "== $name ended $? after $(($(date +%s) - from)) s: $(grep -cE '^ok' "$out/$name.log") ok"; grep -vE '^ok' "$out/$name.log" | cut -c1-260 | head -40; }
for one in ${*:-press settings-press settings-mend mend rules try attack}; do
  case $one in
    press) run press prototype/one/press.mjs ;;
    settings-press) run settings-press prototype/settings/press.mjs c ;;
    settings-mend) run settings-mend prototype/settings/mend.mjs c ;;
    *) run "$one" "prototype/notices/$one.mjs" ;;
  esac
done
