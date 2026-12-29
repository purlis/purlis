#!/bin/sh
# PROTOTYPE (#10909), throwaway. Type-checks the prototype's own files.
cd "$(dirname "$0")/../.." || exit 1
perl -e 'alarm 170; exec @ARGV' node node_modules/typescript/bin/tsc --noEmit -p prototype/tsconfig.json > "${TMPDIR:-/tmp}/types.log" 2>&1
code=$?
grep -E '^prototype/(one|whole|notices|settings|calm)' "${TMPDIR:-/tmp}/types.log" | cut -c1-300 | head -20
echo "types: tsc ended with $code, $(grep -c 'error TS' "${TMPDIR:-/tmp}/types.log") errors in all"
