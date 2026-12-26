#!/usr/bin/env bash
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# **A pinned mise on the machine that boots systemd** (#10270), for the conformance rows of a
# project's declared tools: `mise.sh <machine>`, where <machine> is the container
# `up-systemd.sh` started. The release's own binary, by version, asset name and sha256, checked
# before it is copied in, at /usr/local/bin/mise.
set -euo pipefail

# The pin, all three from one release of https://github.com/jdx/mise/releases.
# TO BE FILLED IN BY A PERSON (#10270): with any of them empty this fails, and so do the rows
# that need it, which are ignored until then.
MISE_VERSION=
MISE_ASSET=
MISE_SHA256=

machine=${1:?the machine to put mise on}
if [ -z "$MISE_VERSION" ] || [ -z "$MISE_ASSET" ] || [ -z "$MISE_SHA256" ]; then
  echo "no mise is pinned: fill in MISE_VERSION, MISE_ASSET and MISE_SHA256 in tests/ssh-runner/mise.sh" >&2
  exit 1
fi
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
curl --fail --silent --show-error --location --retry 5 --output "$dir/mise" \
  "https://github.com/jdx/mise/releases/download/$MISE_VERSION/$MISE_ASSET"
echo "$MISE_SHA256  $dir/mise" | sha256sum --check --quiet
chmod 0755 "$dir/mise"
# In /root first: systemd mounts a tmpfs over /tmp, which hides what `docker cp` puts under it.
docker cp "$dir/mise" "$machine:/root/mise"
docker exec "$machine" install --owner root --group root --mode 0755 /root/mise /usr/local/bin/mise
docker exec "$machine" rm /root/mise
