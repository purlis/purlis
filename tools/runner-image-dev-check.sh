#!/usr/bin/env bash
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0
# **A dev-lane runner builds** (#9610): IMAGE, run as a Docker pool runs its runner
# (`Runner::create_args_for`: its own user, every capability dropped, no new privileges, the
# runner's seccomp profile, private IPC and cgroup namespaces, a read-only root, `/tmp` a
# `noexec` tmpfs, its home a volume of its own, and a pool's default limits: two CPUs, 4 GiB,
# 1024 processes), with no network, holds the toolchain `runner-image/dev.Dockerfile` adds, at the versions the
# repository names: `rustc` at `rust-toolchain.toml`'s channel, with rustfmt and clippy, and
# `node` at `.nvmrc`'s major, and `unzip`, which `tools/story-baselines-pull.mjs` needs. It compiles C with `cc` and builds a crate with cargo, and a second
# runner on the same home volume finds that build fresh: the home is where a lane's caches and
# `target/` stay.
# Usage: tools/runner-image-dev-check.sh IMAGE   (from the repository's root; needs docker)
#
# Each script a runner is handed is in single quotes on purpose: it expands there, not here.
# shellcheck disable=SC2016
set -euo pipefail
image=${1:?usage: tools/runner-image-dev-check.sh IMAGE}
rust=$(sed -nE 's/^channel *= *"([^"]+)".*/\1/p' rust-toolchain.toml)
node=$(tr -d '[:space:]' < .nvmrc)
[ -n "$rust" ] && [ -n "$node" ] || { echo "::error::read no channel from rust-toolchain.toml or no major from .nvmrc"; exit 1; }
home=$(docker image inspect --format '{{range .Config.Env}}{{println .}}{{end}}' "$image" | sed -n 's/^HOME=//p')
[ -n "$home" ] || { echo "::error::$image sets no HOME"; exit 1; }
volume="purlis-dev-check-$$"
trap 'docker volume rm --force "$volume" >/dev/null' EXIT
docker volume create "$volume" >/dev/null

# `runner SCRIPT`: SCRIPT, by `sh -s`, in a runner of IMAGE confined as a pool's, on the volume,
# with only `PATH` and `HOME` of the image's environment: a chat starts from an empty one and the
# variables `chatenv.rs` keeps, so a toolchain found through any other variable is not a chat's.
runner() {
  docker run --rm -i --init --read-only --cap-drop ALL --security-opt no-new-privileges \
    --security-opt "seccomp=crates/purlis-core/src/dockerpool/seccomp.json" \
    --network none --ipc private --cgroupns private --shm-size 1024m \
    --cpus 2 --memory 4096m --memory-swap 4096m --pids-limit 1024 \
    --tmpfs /tmp:rw,nosuid,nodev,noexec,size=1024m \
    --mount "type=volume,source=$volume,target=$home" \
    --env "WANT_RUST=$rust" --env "WANT_NODE=$node" \
    --entrypoint /bin/sh "$image" \
    -c 'exec env -i PATH="$PATH" HOME="$HOME" WANT_RUST="$WANT_RUST" WANT_NODE="$WANT_NODE" /bin/sh -s' \
    <<< "$1"
}

echo "== the toolchain, at the repository's versions, and a first build"
runner '
set -eu
fail() { echo "::error title=The dev-lane image::$*"; exit 1; }
test "$(id -u)" != 0 || fail "it runs as root"
for program in cargo rustc rustfmt cargo-clippy cc make pkg-config curl unzip node npm; do
  command -v "$program" >/dev/null || fail "no $program on PATH"
done
cargo --version
rustc --version | grep "^rustc $WANT_RUST " || fail "rustc is $(rustc --version), rust-toolchain.toml names $WANT_RUST"
cargo fmt --version
cargo clippy --version
cc --version | head -n 1
pkg-config --version
node --version | grep "^v$WANT_NODE\." || fail "node is $(node --version), .nvmrc names $WANT_NODE"
npm --version
! command -v corepack >/dev/null || fail "corepack is on PATH, and reaches a package manager the repository does not use"
node -e "process.exit(1 + 1 === 2 ? 0 : 1)" || fail "node did not run a line"

cd "$HOME"
printf "int main(void) { return 0; }\n" > hello.c
cc -o hello-c hello.c && ./hello-c || fail "cc did not build a program that runs"

mkdir -p hello/src
printf "[package]\nname = \"hello\"\nversion = \"0.1.0\"\nedition = \"2024\"\n" > hello/Cargo.toml
printf "fn main() {\n    println!(\"built on a dev-lane runner\");\n}\n" > hello/src/main.rs
cd hello
cargo build --offline || fail "cargo did not build a crate"
./target/debug/hello
cargo fmt --check || fail "cargo fmt did not run"
cargo clippy --offline -- -D warnings || fail "cargo clippy did not run"
'

echo "== a second runner on the same home finds the build fresh"
runner '
set -eu
cd "$HOME/hello"
out=$(cargo build --offline 2>&1) || { echo "$out"; echo "::error title=The dev-lane image::the second build failed"; exit 1; }
echo "$out"
if echo "$out" | grep -q Compiling; then
  echo "::error title=The dev-lane image::the second runner compiled again: the home volume did not keep target/"
  exit 1
fi
'
echo "$image builds as a dev-lane runner: rust $rust, node $node"
