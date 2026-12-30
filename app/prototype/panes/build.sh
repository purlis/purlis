#!/bin/sh
# PROTOTYPE (#10909), throwaway. One build of panes.html, into prototype/dist/panes.html.
cd "$(dirname "$0")/../.." || exit 1
log="${TMPDIR:-/tmp}/panes-build.log"
WHOLE_ONLY=1 perl -e 'alarm 280; exec @ARGV' node node_modules/vite/bin/vite.js build --config prototype/panes/vite.config.ts > "$log" 2>&1
code=$?
[ $code -eq 0 ] && mv prototype/dist/prototype/panes/panes.html prototype/dist/panes.html && rmdir prototype/dist/prototype/panes prototype/dist/prototype
grep -iE "error|warn|not exported|built in" "$log" | grep -v inlineDynamic | cut -c1-300 | head -12
exit $code
