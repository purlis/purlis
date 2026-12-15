#!/bin/sh
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# **A git repository with MIB mebibytes of history** (#9340, D9.4): one commit per MiB on `main`,
# each adding a file of random bytes, so nothing compresses and a whole bundle of `main` is about
# MIB MiB. Made with `git fast-import`, in DIR, which must not exist yet. The reproduction matrix
# of a whole first send (`crates/purlis-core/tests/it/a_whole_first_send_reaches_*`) sends it.
#
#     history-of-size.sh MIB DIR
set -eu

if [ "$#" -ne 2 ]; then
  echo "usage: history-of-size.sh MIB DIR" >&2
  exit 2
fi
mib=$1
dir=$2
case $mib in
  '' | *[!0-9]*) echo "history-of-size.sh: MIB is a whole number of mebibytes" >&2; exit 2 ;;
esac
if [ -e "$dir" ]; then
  echo "history-of-size.sh: $dir is there already" >&2
  exit 2
fi

git init -q -b main "$dir"
i=0
while [ "$i" -lt "$mib" ]; do
  i=$((i + 1))
  printf 'blob\nmark :%d\ndata 1048576\n' "$i"
  head -c 1048576 /dev/urandom
  printf '\ncommit refs/heads/main\ncommitter History <history@example.invalid> %d +0000\ndata <<END\npart %d\nEND\nM 100644 :%d part-%05d.bin\n\n' \
    "$((1700000000 + i))" "$i" "$i" "$i"
done | git -C "$dir" fast-import --quiet
