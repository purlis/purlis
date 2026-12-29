#!/bin/sh
# PROTOTYPE (#10909), throwaway. One build of the one page, into prototype/dist/one.html.
cd "$(dirname "$0")/../.." || exit 1
WHOLE_ONLY=1 perl -e 'alarm 280; exec @ARGV' node node_modules/vite/bin/vite.js build --config prototype/one/vite.config.ts > "${TMPDIR:-/tmp}/build.log" 2>&1
code=$?
grep -iE "error|warn|not exported|built in" "${TMPDIR:-/tmp}/build.log" | grep -v inlineDynamic | cut -c1-300 | head -12
exit $code
