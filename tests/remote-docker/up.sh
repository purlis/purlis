#!/usr/bin/env bash
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# **Docker on another machine, behind an sshd, for the remote parity job** (#6266, ADR 0123
# Testing): docker:dind as the other machine's engine, an sshd sharing its /var/run on
# 127.0.0.1:2222 with simulated latency and loss, a key in an agent this job's ssh signs with,
# and the parity image of this build pushed to a registry inside dind, so the engine there pulls
# it by digest. Run from the repository's root once the image is built and pushed to this
# machine's own registry: `up.sh <image> <variable>` copies <image> (a tag in this machine's
# Docker) into dind and names its digest there in `$GITHUB_ENV` as <variable>, beside what the
# tests read. Docker's TLS API is served beside it (#6267): dind's own port 2376, with the CA it
# generates, its client files copied to this machine and a second CA made beside them for the
# mismatch. Nothing is published but the sshd's port and that TLS port, on loopback.
#
# **A second machine** (#7836, as #7188 rules B5: two runners, each on a machine of its own): a
# second dind behind a second sshd on 127.0.0.1:2223, the same image in a registry inside it,
# named by its digest there in `REMOTE_DOCKER_TEST_SECOND_IMAGE` and reached by
# `REMOTE_DOCKER_TEST_SECOND_ROUTE`, with the same latency and loss and a host key of its own. It
# has no TLS port and none of the faults' images: only B5 uses it. Its copy runs beside the first
# machine's.
set -euo pipefail
source_image=${1:?the image to copy into the other machine}
image_variable=${2:?the variable to name its digest there in}
docker volume create dind-run >/dev/null
# Its socket for the SSH route, and Docker's TLS API on 2376 for the TLS route: with no --host
# named, dind's entrypoint serves both, the second verified against the CA it generates in
# /certs, which no route but TLS reaches.
docker run --detach --privileged --name dind --env DOCKER_TLS_CERTDIR=/certs \
  --publish 127.0.0.1:2376:2376 \
  --volume dind-run:/var/run docker:28-dind@sha256:2a232a42256f70d78e3cc5d2b5d6b3276710a0de0596c145f627ecfae90282ac
docker volume create dind-two-run >/dev/null
docker run --detach --privileged --name dind-two \
  --volume dind-two-run:/var/run docker:28-dind@sha256:2a232a42256f70d78e3cc5d2b5d6b3276710a0de0596c145f627ecfae90282ac
# The sshd's image, pulled by digest (`tools/fixture-images.mjs prepare-all`, #7983).
docker image inspect remote-docker-sshd >/dev/null 2>&1 \
  || { echo "::error::no remote-docker-sshd image here: run node tools/fixture-images.mjs prepare-all first" >&2; exit 1; }
mkdir -p "$RUNNER_TEMP/remote-ssh/authorized"
ssh-keygen -q -t ed25519 -N '' -C remote-parity -f "$RUNNER_TEMP/remote-ssh/id"
cp "$RUNNER_TEMP/remote-ssh/id.pub" "$RUNNER_TEMP/remote-ssh/authorized/pool"
cp "$RUNNER_TEMP/remote-ssh/id.pub" "$RUNNER_TEMP/remote-ssh/authorized/outsider"
docker run --detach --name sshd --cap-add NET_ADMIN --publish 127.0.0.1:2222:22 \
  --volume dind-run:/var/run --volume "$RUNNER_TEMP/remote-ssh/authorized:/etc/ssh/authorized-src:ro" \
  remote-docker-sshd
docker run --detach --name sshd-two --cap-add NET_ADMIN --publish 127.0.0.1:2223:22 \
  --volume dind-two-run:/var/run --volume "$RUNNER_TEMP/remote-ssh/authorized:/etc/ssh/authorized-src:ro" \
  remote-docker-sshd
for _ in $(seq 60); do
  if docker exec dind docker info >/dev/null 2>&1 && ssh-keyscan -p 2222 127.0.0.1 >/dev/null 2>&1 \
    && docker exec dind-two docker info >/dev/null 2>&1 && ssh-keyscan -p 2223 127.0.0.1 >/dev/null 2>&1; then
    break
  fi
  sleep 1
done
docker exec dind docker info --format '{{.ID}} {{.ServerVersion}}'
docker exec dind-two docker info --format '{{.ID}} {{.ServerVersion}}'
# A host key of the second machine's own: the image's is made when it is built, so both sshds
# would otherwise answer with one key, and the machines would differ by their engines alone.
docker exec sshd-two sh -c "rm -f /etc/ssh/ssh_host_ed25519_key /etc/ssh/ssh_host_ed25519_key.pub \
  && ssh-keygen -q -t ed25519 -N '' -f /etc/ssh/ssh_host_ed25519_key && kill -HUP 1"
for _ in $(seq 30); do
  if [ "$(ssh-keyscan -t ed25519 -p 2223 127.0.0.1 2>/dev/null | cut -d' ' -f3)" \
    = "$(docker exec sshd-two cut -d' ' -f2 /etc/ssh/ssh_host_ed25519_key.pub)" ]; then
    second_key=new
    break
  fi
  sleep 1
done
[ "${second_key:-}" = new ] || { echo "::error::the second sshd did not answer with its new host key" >&2; exit 1; }
# The TLS route's files: dind's client CA, certificate and key, and a second CA that signed
# nothing of dind's.
tls_dir="$RUNNER_TEMP/remote-tls"
rm -rf "$tls_dir"
docker cp dind:/certs/client "$tls_dir"
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -sha256 -days 2 \
  -subj /CN=another-ca -keyout "$tls_dir/other-ca-key.pem" -out "$tls_dir/other-ca.pem" 2>/dev/null
for _ in $(seq 30); do
  if docker --host tcp://localhost:2376 --tlsverify --tlscacert "$tls_dir/ca.pem" \
    --tlscert "$tls_dir/cert.pem" --tlskey "$tls_dir/key.pem" info --format '{{.ID}}' 2>/dev/null; then
    break
  fi
  sleep 1
done
# Latency and loss on the other machine's side of every connection to it (QA-15, #598).
docker exec sshd tc qdisc add dev eth0 root netem delay 40ms 10ms loss 1%
docker exec sshd-two tc qdisc add dev eth0 root netem delay 40ms 10ms loss 1%
# The parity image, by digest, in a registry inside each dind: the second machine's copied in the
# background while the first's is, and waited for below.
for engine in dind dind-two; do
  docker exec "$engine" docker run --detach --publish 127.0.0.1:5000:5000 --name registry \
    registry:3@sha256:01cd312e67026f06f5d89c3e133a4a9adc7cb9eeb9b1194e0b2954dfd770efd2
done
{
  docker save "$source_image" | docker exec -i dind-two docker load
  docker exec dind-two docker push --quiet "$source_image"
} >/dev/null &
second_copy=$!
docker save "$source_image" | docker exec -i dind docker load
docker exec dind docker push "$source_image"
image=$(docker exec dind docker image inspect --format '{{index .RepoDigests 0}}' "$source_image")
echo "image there: $image"
# Doctor's faults of the image (#6272): one built for linux/riscv64 alone, from scratch, so no
# emulator is needed, and one of the parity image whose df says its disk is nearly full. Each is
# pushed to the registry inside dind and named there by its digest.
fault_dir=$(docker exec dind mktemp -d)
docker exec dind sh -c "cd $fault_dir && echo riscv > f && printf 'FROM scratch\nCOPY f /f\n' > Dockerfile \
  && docker build --quiet --platform linux/riscv64 --tag localhost:5000/doctor-riscv:fault . \
  && docker push --quiet localhost:5000/doctor-riscv:fault" >/dev/null
riscv=$(docker exec dind docker image inspect --format '{{index .RepoDigests 0}}' localhost:5000/doctor-riscv:fault)
docker exec dind sh -c "cd $fault_dir && printf '%s\n' '#!/bin/sh' \
  'echo \"Filesystem 1024-blocks Used Available Capacity Mounted on\"' \
  'echo \"overlay 1048576 946176 102400 91% /\"' > df \
  && printf 'FROM $image\nCOPY --chmod=0755 df /usr/local/bin/df\n' > Dockerfile \
  && docker build --quiet --tag localhost:5000/doctor-full-disk:fault . \
  && docker push --quiet localhost:5000/doctor-full-disk:fault" >/dev/null
full_disk=$(docker exec dind docker image inspect --format '{{index .RepoDigests 0}}' localhost:5000/doctor-full-disk:fault)
echo "doctor's fault images there: $riscv $full_disk"
# The fault suite's registry-down image (#7188): the parity image with one more layer, pushed to
# the registry inside dind and then removed from dind's own store, so its digest is in the
# registry and nowhere else. With the registry stopped (`tests/remote-faults/faults.sh
# break-registry`) it cannot be pulled.
docker exec dind sh -c "cd $fault_dir && printf 'FROM $image\nLABEL registry-down=1\n' > Dockerfile \
  && docker build --quiet --tag localhost:5000/registry-down:fault . \
  && docker push --quiet localhost:5000/registry-down:fault" >/dev/null
registry_down=$(docker exec dind docker image inspect --format '{{index .RepoDigests 0}}' localhost:5000/registry-down:fault)
docker exec dind docker rmi localhost:5000/registry-down:fault >/dev/null
echo "registry-down image there: $registry_down"
wait "$second_copy"
image_two=$(docker exec dind-two docker image inspect --format '{{index .RepoDigests 0}}' "$source_image")
echo "image on the second machine: $image_two"
# ssh signs with an agent, as a person's does.
eval "$(ssh-agent -s -a "$RUNNER_TEMP/remote-ssh/agent.sock")"
ssh-add "$RUNNER_TEMP/remote-ssh/id"
{
  echo "SSH_AUTH_SOCK=$SSH_AUTH_SOCK"
  echo "$image_variable=$image"
  echo "REMOTE_DOCKER_TEST_ROUTE=ssh://pool@127.0.0.1:2222"
  echo "REMOTE_DOCKER_TEST_OUTSIDER_ROUTE=ssh://outsider@127.0.0.1:2222"
  echo "REMOTE_DOCKER_TEST_SSHD=sshd"
  echo "REMOTE_DOCKER_TEST_DIND=dind"
  echo "REMOTE_DOCKER_TEST_MAY_WRITE_KNOWN_HOSTS=1"
  echo "REMOTE_DOCKER_TEST_TLS_ROUTE=tcp://localhost:2376"
  echo "REMOTE_DOCKER_TEST_TLS_DIR=$tls_dir"
  echo "REMOTE_DOCKER_TEST_RISCV_IMAGE=$riscv"
  echo "REMOTE_DOCKER_TEST_FULL_DISK_IMAGE=$full_disk"
  echo "REMOTE_DOCKER_TEST_REGISTRY_DOWN_IMAGE=$registry_down"
  echo "REMOTE_DOCKER_TEST_SECOND_ROUTE=ssh://pool@127.0.0.1:2223"
  echo "REMOTE_DOCKER_TEST_SECOND_IMAGE=$image_two"
} >> "$GITHUB_ENV"
