#!/bin/sh
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# The operator's end-to-end tests on a kind cluster (#2054, #2237): a cluster of the oldest
# Kubernetes purlis supports, a registry beside it so images are named by digest as a Pool names
# them, doctor before and after the pinned upstream agent-sandbox (its controller by the digest
# recorded beside the vendored release, checked against the registry), then purlis's definitions,
# policy and operator installed by the Helm chart (charts/purlis-cluster-operator/), as
# docs/cluster-operator.md installs them. The cluster then shows the plain manifests in deploy/
# would change nothing, `tests/on_a_kind_cluster.rs` runs, and then the desktop's side: a chat on
# a cluster runner through the link (crates/purlis-core/tests/, #2056), and a real Claude Code chat
# held there as the parity job holds one on a Docker runner (#4083). Beside all of those, from
# `tests/on_a_kind_cluster.rs` on, Pool setup's own tests run on clusters of their own
# (`run_sides`). Everything it started is removed when it ends, unless KEEP=1.
#
#   operator/e2e/kind.sh <runner image> <operator image>
#
# Both images are local ones (`docker image ls`): the runner image (runner-image/Dockerfile, or
# any image that keeps its contract) and the operator's (operator/Dockerfile). Needs docker,
# kind, kubectl, helm (v4), cargo, node and openssl on PATH. `.github/workflows/operator.yml` runs it.

set -eu

runner_local=$1
operator_local=$2

here=$(cd "$(dirname "$0")/.." && pwd)
repo=$(cd "$here/.." && pwd)
cluster=${CLUSTER:-purlis-operator-e2e}
registry=$cluster-registry
port=${REGISTRY_PORT:-5001}
# The oldest Kubernetes purlis supports (spec #2041), as kind v0.33.0 publishes it: one copy,
# which Pool setup's walk on a cluster makes its cluster of too (tests/kind-cluster/up.sh).
node=$(cat "$here/e2e/kind-node.txt")
registry_image=registry:3@sha256:ddf754342cfc8acc51a56d5d0ab6af06826461864460636d8bd5c546dab2a7b8
# The pinned upstream release, applied as its kustomization there applies it: the vendored
# manifest with the controller named by the release's digest (#2261).
upstream=$here/vendor/agent-sandbox/v1.0.6
# The controller's image, tag and digest, as that record names them.
controller_image=$(sed -n 's/^ *- name: //p' "$upstream/kustomization.yaml")
controller_tag=$(sed -n 's/^ *newTag: //p' "$upstream/kustomization.yaml")
recorded=$(sed -n 's/^ *digest: //p' "$upstream/kustomization.yaml")
if [ -z "$controller_image" ] || [ -z "$controller_tag" ] || [ -z "$recorded" ]; then
  echo "$upstream/kustomization.yaml names no controller image, tag and digest" >&2
  exit 1
fi
context=kind-$cluster
# A kubeconfig of the run's own: the person's own is never read or written.
KUBECONFIG=$(mktemp "${TMPDIR:-/tmp}/purlis-operator-e2e.XXXXXX")
export KUBECONFIG
# Helm's homes of the run's own, likewise.
helm_home=$(mktemp -d "${TMPDIR:-/tmp}/purlis-operator-e2e-helm.XXXXXX")
export HELM_CACHE_HOME="$helm_home/cache" HELM_CONFIG_HOME="$helm_home/config" HELM_DATA_HOME="$helm_home/data"
# The install, pinned to the operator's image by digest, as the operator's image run records
# one for every image it publishes (tools/operator-install.mjs, #2281): the plain manifests
# and the chart, each placeholder replaced by the one tool.
install=$helm_home/install

# The two sides that run beside each other below: each one's stage, its exit status, and what Pool
# setup's side says, which is printed whole once it ends, or is ended.
sides=$(mktemp -d "${TMPDIR:-/tmp}/purlis-operator-e2e-sides.XXXXXX")
operator_pid=
setup_pid=

# Each stage says its name, and in a GitHub Actions run a failure names the stage it stopped in
# as an annotation, beside what it said.
stage=start
step() {
  stage=$1
  if [ -n "${side:-}" ]; then echo "$1" >"$sides/$side.stage"; fi
  echo "--- $1"
  memory
}
# The machine's memory at each stage, so a runner that dies of it shows that in its log (#10337).
memory() {
  if command -v free >/dev/null 2>&1; then
    free -m | awk '/^Mem:/ { printf "memory: %s MB used, %s MB available of %s MB\n", $3, $7, $2 }'
  fi
}
annotate() {
  if [ -n "${GITHUB_ACTIONS:-}" ]; then
    printf '::error title=%s::%s\n' "$1" "$(printf '%s' "$2" | tail -c 4000 | sed -e ':a' -e 'N' -e '$!ba' -e 's/%/%25/g' -e 's/\n/%0A/g')"
  fi
}

# Ends a side: its shell, and everything that shell started and has not ended.
stop_side() {
  running=$(ps -A -o pid= -o ppid= | awk -v top="$1" '
    { parent[$1] = $2 }
    END {
      for (pid in parent) {
        for (up = pid; up in parent && up != top && up > 1; up = parent[up]);
        if (up == top && pid in parent) print pid
      }
    }')
  # Each may end before its turn comes, and its parent with it.
  for pid in $running; do kill -TERM "$pid" 2>/dev/null || true; done
  tries=0
  for pid in $running; do
    while [ "$tries" -lt 50 ] && ps -o stat= -p "$pid" 2>/dev/null | grep -qv '^Z'; do
      tries=$((tries + 1))
      sleep 0.1
    done
    kill -KILL "$pid" 2>/dev/null || true
  done
  wait "$1" 2>/dev/null || true
}

say_setup_side() {
  echo "--- Pool setup's side, beside the operator's: all it said"
  cat "$sides/setup.log"
  if [ ! -f "$sides/setup.status" ]; then
    echo "--- Pool setup's side is ended here, in: $(cat "$sides/setup.stage" 2>/dev/null)"
  fi
}

# A side in a shell of its own, which stops at its first failure, its exit status kept in a file.
in_side() {
  side=$1
  began=$(date +%s)
  set +e
  (
    set -e
    "${side}_side"
  )
  code=$?
  echo "$(($(date +%s) - began))" >"$sides/$side.seconds"
  echo "$code" >"$sides/$side.code"
  mv "$sides/$side.code" "$sides/$side.status"
}

# Both sides at once. The first to fail ends the run with its own exit status, and `end` ends the
# other one.
run_sides() {
  in_side operator &
  operator_pid=$!
  in_side setup >"$sides/setup.log" 2>&1 &
  setup_pid=$!
  waiting=yes
  while [ -n "$waiting" ]; do
    waiting=
    for one in operator setup; do
      if [ ! -f "$sides/$one.status" ]; then
        waiting=yes
      elif [ "$(cat "$sides/$one.status")" -ne 0 ]; then
        stage="$(cat "$sides/$one.stage") (the $one side)"
        exit "$(cat "$sides/$one.status")"
      fi
    done
    [ -z "$waiting" ] || sleep 1
  done
  wait
  say_setup_side
  operator_pid=
  setup_pid=
  echo "the operator's side took $(cat "$sides/operator.seconds") s, and Pool setup's beside it $(cat "$sides/setup.seconds") s"
}

end() {
  status=$?
  # A second signal doesn't stop the clean-up.
  trap '' INT TERM
  if [ -n "$setup_pid" ]; then
    # The operator's side says everything as it goes, and Pool setup's before it is ended.
    stop_side "$operator_pid"
    say_setup_side
    stop_side "$setup_pid"
  fi
  if [ "$status" -ne 0 ]; then
    annotate "operator/e2e/kind.sh stopped with $status" "during: $stage"
    echo "--- what the cluster shows" >&2
    kubectl --context "$context" get pools,claims,sandboxclaims,sandboxes,pods -A -o wide >&2 || true
    # What upstream set on each runner's pod that the template did not say.
    kubectl --context "$context" get pods -A -l agents.x-k8s.io/sandbox-name-hash \
      -o jsonpath='{range .items[*]}{.metadata.namespace}/{.metadata.name} dnsPolicy={.spec.dnsPolicy} dnsConfig={.spec.dnsConfig} hostname={.spec.hostname} subdomain={.spec.subdomain}{"\n"}{end}' >&2 || true
    kubectl --context "$context" get pods -A -o jsonpath='{range .items[*]}{.metadata.namespace}/{.metadata.name} labels={.metadata.labels} dnsPolicy={.spec.dnsPolicy} dnsConfig={.spec.dnsConfig}{"\n"}{end}' >&2 || true
    # Each claim's conditions, its word on its runner's key included.
    kubectl --context "$context" get claims -A \
      -o jsonpath='{range .items[*]}{.metadata.namespace}/{.metadata.name}{range .status.conditions[*]}{"\n  "}{.type}={.status} {.reason}: {.message}{end}{"\n"}{end}' >&2 || true
    kubectl --context "$context" -n purlis-system logs deployment/purlis-cluster-operator --tail=100 >&2 || true
    kubectl --context "$context" -n purlis-system logs deployment/purlis-cluster-operator |
      grep -E 'left behind|leave behind|panicked|its claim has gone' | tail -n 30 >&2 || true
    kubectl --context "$context" -n agent-sandbox-system logs deployment/agent-sandbox-controller --tail=100 >&2 || true
    kubectl --context "$context" get events -A --sort-by=.lastTimestamp >&2 || true
  fi
  if [ "${KEEP:-}" != 1 ]; then
    kind delete cluster --name "$cluster" >/dev/null 2>&1 || true
    kind delete cluster --name "$cluster-setup" >/dev/null 2>&1 || true
    kind delete cluster --name "$cluster-older" >/dev/null 2>&1 || true
    docker rm -f "$registry" >/dev/null 2>&1 || true
    rm -f "$KUBECONFIG"
    rm -rf "$helm_home" "$sides"
  else
    echo "kept: the cluster $cluster, its registry, KUBECONFIG=$KUBECONFIG and Helm's homes in $helm_home; Pool setup's clusters, KUBECONFIG=$sides/kubeconfig" >&2
  fi
  exit "$status"
}
trap end EXIT
# A cancelled run cleans up too: with no trap of its own, a signal ends sh without the one above.
trap 'exit 130' INT
trap 'exit 143' TERM

# Every test binary and program the stages below run, compiled before any cluster is made (#10337):
# purlis-app's tests, compiled beside a running kind cluster, took the runner's memory, and
# GitHub stopped the job four times in two days with no test failed. Each command is the very one
# its stage runs (same package, target and flags, so the same features), with `--no-run`, so
# the stage finds it built and only runs it. A command changed below changes here too.
step "every test binary, compiled before the cluster"
mkdir -p "$repo/app/dist"
cargo test --manifest-path "$here/Cargo.toml" --locked --test on_a_kind_cluster --no-run
cargo test --manifest-path "$here/Cargo.toml" --locked --test minting_on_a_kind_cluster --no-run
cargo build --manifest-path "$repo/Cargo.toml" --locked -p purlis-cli
cargo test --manifest-path "$repo/Cargo.toml" --locked -p purlis-core --test it --no-run
cargo test --manifest-path "$repo/Cargo.toml" --locked -p purlis-app --lib --no-run
if [ "$(uname -s)" = Linux ]; then
  cargo build --manifest-path "$repo/Cargo.toml" --locked -p purlis-cli --bin purlis -p fake-harness --bin fake-harness
fi
memory
# Anything cargo still finds to compile beside the cluster (a command above out of step with its
# stage) builds on half the machine's cores, leaving the cluster room.
if [ -z "${CARGO_BUILD_JOBS:-}" ] && cores=$(nproc 2>/dev/null); then
  CARGO_BUILD_JOBS=$(((cores + 1) / 2))
  export CARGO_BUILD_JOBS
  echo "cargo builds on $CARGO_BUILD_JOBS of $cores cores while a cluster is up"
fi

step "a registry and a kind cluster"
docker run -d --restart=no -p "127.0.0.1:$port:5000" --name "$registry" "$registry_image" >/dev/null
# API_PORT fixes the API server's port on this machine, where kind would otherwise pick one.
printf 'kind: Cluster\napiVersion: kind.x-k8s.io/v1alpha4\nnetworking:\n  apiServerPort: %s\n' "${API_PORT:-0}" |
  kind create cluster --name "$cluster" --image "$node" --wait 120s --config -
for n in $(kind get nodes --name "$cluster"); do
  docker exec "$n" mkdir -p "/etc/containerd/certs.d/localhost:$port"
  printf '[host."http://%s:5000"]\n' "$registry" |
    docker exec -i "$n" cp /dev/stdin "/etc/containerd/certs.d/localhost:$port/hosts.toml"
done
docker network connect kind "$registry"
# As a cloud labels its nodes (#11092): from 1.35 on, Kubernetes copies these two onto each pod.
kubectl --context "$context" label node --all topology.kubernetes.io/region=eu-e2e-1 topology.kubernetes.io/zone=eu-e2e-1-AD-1

# Pushed, then named by the digest the registry holds.
by_digest() {
  docker tag "$1" "localhost:$port/$2:e2e"
  docker push -q "localhost:$port/$2:e2e" >/dev/null
  docker image inspect --format '{{range .RepoDigests}}{{println .}}{{end}}' "localhost:$port/$2:e2e" |
    grep "^localhost:$port/$2@sha256:" | head -n 1
}
runner=$(by_digest "$runner_local" purlis-runner)
operator=$(by_digest "$operator_local" purlis-cluster-operator)
echo "runner image: $runner"
echo "operator image: $operator"
node "$repo/tools/operator-install.mjs" "$install" "$operator"

# The commands of docs/cluster-pool-setup.md (#4537), run as the guide gives them, on this run's
# own kubeconfig, whose current context is the cluster's. tools/guide-commands.test.mjs holds the
# guide and these calls to each other.
guide_text() {
  name=$1
  shift
  node "$repo/tools/guide-commands.mjs" "$repo/docs/cluster-pool-setup.md" "$name" "$@"
}
guide_run() {
  kubectl config use-context "$context" >/dev/null
  commands=$(guide_text "$@")
  (cd "$repo" && sh -eu -c "$commands")
}

# Doctor (#2236) with the cluster's admin credentials, as a team admin runs it before installing.
doctor() {
  guide_run doctor
}

step "doctor on a bare cluster: upstream agent-sandbox is missing"
if found=$(doctor); then
  echo "$found" >&2
  echo "doctor found nothing missing on a cluster without upstream agent-sandbox" >&2
  exit 1
fi
echo "$found"
echo "$found" | grep -q "^missing: upstream agent-sandbox v1.0.6: not installed" || {
  echo "doctor did not name upstream agent-sandbox as missing" >&2
  exit 1
}

step "the recorded digest is what the registry holds under the pinned tag"
docker pull -q "$controller_image:$controller_tag" >/dev/null
published=$(docker image inspect --format '{{range .RepoDigests}}{{println .}}{{end}}' "$controller_image:$controller_tag" |
  grep "^$controller_image@sha256:" | head -n 1)
if [ "${published#*@}" != "$recorded" ]; then
  what="$controller_image:$controller_tag is ${published#*@} in the registry; the record beside the vendored release names $recorded"
  echo "$what" >&2
  annotate "the recorded controller digest is not the pinned release's" "$what"
  exit 1
fi

step "upstream agent-sandbox v1.0.6, its controller by digest"
guide_run upstream
running=$(kubectl --context "$context" -n agent-sandbox-system get deployment/agent-sandbox-controller \
  -o jsonpath='{.spec.template.spec.containers[0].image}')
case $running in
  "$controller_image@$recorded" | "$controller_image:$controller_tag@$recorded") echo "controller image: $running" ;;
  *)
    echo "upstream's controller runs $running, not $controller_image by $recorded" >&2
    exit 1
    ;;
esac

step "doctor with the pinned upstream: nothing missing"
doctor

step "purlis's definitions, policy and operator, by the chart"
# The release's namespace, in which only pods that meet the restricted Pod Security Standard are
# admitted, and the key the operator signs runners' link keys with (#2056), as the guide makes them.
guide_run key
# The chart's own default names the image, as in the install a person downloads.
# It names the one GitHub App key tests/on_a_kind_cluster.rs makes, and no other (#4204).
helm install purlis-cluster-operator "$install/charts/purlis-cluster-operator" --kube-context "$context" --namespace purlis-system \
  --set 'forge.keySecretNames[0]=e2e-forge-app-key' --wait --timeout 180s
kubectl --context "$context" wait --for=condition=Established --timeout=60s crd/pools.runners.purlis.dev crd/claims.runners.purlis.dev
guide_run installed

step "the guide's helm install makes what the chart above installed"
# Rendered from the checkout, with the guide's own values, against the install CI ran. The guide
# takes the published image the chart names by default, and kind runs the image it built.
guide_install=$(guide_text install --value "<operator digest>=${operator#*@}")
case $guide_install in
  "helm install "*) ;;
  *)
    echo "the guide's install no longer starts with helm install" >&2
    exit 1
    ;;
esac
guide_rendered=$(cd "$repo" && sh -eu -c "helm template ${guide_install#helm install } --set image.repository=${operator%@*}")
pinned_rendered=$(helm template purlis-cluster-operator "$install/charts/purlis-cluster-operator" --namespace purlis-system)
if [ "$guide_rendered" != "$pinned_rendered" ]; then
  printf '%s\n' "$guide_rendered" >"$helm_home/guide.yaml"
  printf '%s\n' "$pinned_rendered" >"$helm_home/pinned.yaml"
  diff "$helm_home/guide.yaml" "$helm_home/pinned.yaml" >&2 || true
  annotate "the guide's helm install is not what the chart installed" "see the log"
  exit 1
fi

step "the plain manifests are what the chart installed"
# `kubectl diff` exits 1 when applying them would change anything the chart made. Helm owns
# those fields, and the policy's match rules are one atomic field the server fills defaults
# into, so the dry run takes the fields over (`--force-conflicts`) to compare values only.
grep -qxF "          image: $operator" "$install/operator.yaml"
if ! diff=$(kubectl --context "$context" diff --server-side --force-conflicts \
  -f "$install/policy.yaml" -f "$install/crds.yaml" -f "$install/operator.yaml" 2>&1); then
  echo "$diff" >&2
  annotate "the plain manifests are not what the chart installed" "$diff"
  exit 1
fi

step "the operator's image trusts the public certificate authorities"
docker run --rm --entrypoint /bin/sh "$operator_local" -c 'test -s /etc/ssl/certs/ca-certificates.crt'

step "the operator asks a stand-in for GitHub"
# The cluster's gateway on kind's network, where tests/minting_on_a_kind_cluster.rs listens: no App
# of ours is on real GitHub for a pull request's run. Set after the diff above, since no install
# sets this.
fake_github_port=${FAKE_GITHUB_PORT:-18080}
gateway=$(docker exec "$cluster-control-plane" ip -4 route show default | sed -n 's/^default via \([0-9.]*\).*/\1/p' | head -n 1)
if [ -z "$gateway" ]; then
  echo "kind's node has no IPv4 default route" >&2
  exit 1
fi
kubectl --context "$context" -n purlis-system set env deployment/purlis-cluster-operator \
  "PURLIS_FORGE_API_URL=http://$gateway:$fake_github_port" \
  PURLIS_OPERATOR_STUCK_AFTER=90 PURLIS_OPERATOR_ORPHANS_EVERY=30 PURLIS_OPERATOR_RETENTION_FLOOR=1 >/dev/null
kubectl --context "$context" -n purlis-system rollout status deployment/purlis-cluster-operator --timeout=120s

step "the policy settles"
# The operator acts only on Claims made more than 30 seconds after the policy's binding
# (SETTLE in src/admission.rs); the tests make theirs at once.
sleep 32

# The operator's side: what runs on the cluster the chart installed.
operator_side() {
  step "the tests"
  kubectl config use-context "$context" >/dev/null
  PURLIS_RUNNER_IMAGE=$runner cargo test --manifest-path "$here/Cargo.toml" --locked \
    --test on_a_kind_cluster -- --ignored --test-threads=1 --show-output

  step "a vouched runner gets a token, and everyone else a refusal"
  FAKE_GITHUB_PORT=$fake_github_port PURLIS_RUNNER_IMAGE=$runner cargo test --manifest-path "$here/Cargo.toml" --locked \
    --test minting_on_a_kind_cluster -- --ignored --test-threads=1

  step "a chat runs on a cluster runner, through the link"
  # The desktop's side (#2056), from the root workspace: a Claim made as this kubeconfig's user,
  # the operator's statement checked against the key the Pool names, a pairing over kubectl exec
  # that must agree with it, then a link through kubectl exec and a chat on it.
  cargo build --manifest-path "$repo/Cargo.toml" --locked -p purlis-cli
  CLUSTER_POOL_TEST_PURLIS=$repo/target/debug/purlis \
  CLUSTER_POOL_TEST_IMAGE=$runner CLUSTER_POOL_TEST_CONTEXT=$context \
    "$repo/tools/tests-ran.sh" -- cargo test --manifest-path "$repo/Cargo.toml" --locked -p purlis-core \
    --test it -- a_chat_runs_on_a_cluster_runner_through_kubectl_exec:: --ignored --test-threads=1 --nocapture

  # **No step for "a whole chat on a Pool that mints, with its desktop away"** (ADR 0128 D9): with the
  # one login a runner takes no mint port, so that route is gone from every build that carries the
  # feature, which is every build that ships. Its test, `a_chat_mints_on_a_cluster_runner_with_its_desktop_away`,
  # is built only without it, and this script builds with it.

  step "a short task on a runner of its own, and its commits back before its claim goes"
  # The desktop's whole path (#4569), through the app's own chats: this runner image with a stand-in
  # `claude` that signs in and waits, since no model answers here. Before it waits, a chat asks the
  # forge as a person's chat would: `gh api user` and a dry-run push from the workspace's clone
  # `web`, which reach the desktop's stand-in forge through its route (#8734). What they print is
  # not read: the desktop's forge says what reached it.
  harness_image=$(mktemp -d "${TMPDIR:-/tmp}/purlis-operator-e2e-harness.XXXXXX")
  supported=$(cat "$repo/tests/fixtures/harness-versions/claude.txt")
  cat >"$harness_image/claude" <<STAND_IN
#!/bin/sh
[ "\$1" = --version ] && { echo '$supported'; exit 0; }
[ "\$1" = auth ] && [ "\$2" = status ] && exit 0
gh api user >/dev/null 2>&1
git -C web push --dry-run https://github.com/acme/app.git HEAD:refs/heads/purlis-fresh >/dev/null 2>&1
exec sleep 3600
STAND_IN
  chmod 0755 "$harness_image/claude"
  printf 'FROM %s\nUSER 0\nCOPY claude /usr/local/bin/claude\nUSER 10001:10001\n' "$runner_local" \
    | docker build --quiet --tag purlis-runner-harness:e2e --file - "$harness_image" >/dev/null
  rm -rf "$harness_image"
  mkdir -p "$repo/app/dist"
  CLUSTER_POOL_TEST_HARNESS_IMAGE=$(by_digest purlis-runner-harness:e2e purlis-runner-harness) \
  CLUSTER_POOL_TEST_CONTEXT=$context \
    "$repo/tools/tests-ran.sh" -- cargo test --manifest-path "$repo/Cargo.toml" --locked -p purlis-app \
    --lib -- behaviour::fresh_runner:: --ignored --test-threads=1 --nocapture

  step "a real Claude Code chat on a cluster runner, held as on a Docker runner"
  # The probe the parity job runs on a Docker pool (#4083), on this cluster's runner pod: the parity
  # job's image (tests/parity/runner.Dockerfile) on this runner image, with this build's fake
  # harness and `purlis` at the folder the test's build keeps them in, and the Claude Code purlis
  # supports, from npm with no install scripts run. No model is called, and no credential is used.
  # The image carries this machine's build, so it is made only where that is Linux's.
  if [ "$(uname -s)" != Linux ]; then
    echo "skipped: the probe's image carries this machine's build, and this is not Linux"
  else
    probe=$(mktemp -d "${TMPDIR:-/tmp}/purlis-operator-e2e-probe.XXXXXX")
    cargo build --manifest-path "$repo/Cargo.toml" --locked -p purlis-cli --bin purlis -p fake-harness --bin fake-harness
    cp "$repo/target/debug/purlis" "$repo/target/debug/fake-harness" "$probe/"
    version=$(sed 's/ .*//' "$repo/tests/fixtures/harness-versions/claude.txt")
    case $(uname -m) in
      x86_64 | amd64) cpu=x64 ;;
      aarch64 | arm64) cpu=arm64 ;;
      *)
        echo "no Claude Code build for $(uname -m)" >&2
        exit 1
        ;;
    esac
    package="@anthropic-ai/claude-code-linux-$cpu"
    # From the committed lockfile, so npm checks the tarball against its integrity; it names the
    # version claude.txt does, or the step stops here.
    mkdir -p "$probe/npm"
    cp "$repo/tests/fixtures/harness-versions/claude-code/package.json" \
      "$repo/tests/fixtures/harness-versions/claude-code/package-lock.json" "$probe/npm/"
    locked=$(node -p "require('$probe/npm/package-lock.json').packages['node_modules/$package'].version")
    if [ "$locked" != "$version" ]; then
      echo "the lockfile holds $package $locked and claude.txt says $version" >&2
      exit 1
    fi
    (cd "$probe/npm" && npm ci --ignore-scripts --no-audit --no-fund)
    cp "$probe/npm/node_modules/$package/claude" "$probe/claude-code"
    rm -rf "$probe/npm"
    docker build --quiet --file "$repo/tests/parity/runner.Dockerfile" \
      --build-arg "RUNNER=$runner_local" --build-arg "AT=$repo/target/debug" \
      --build-arg "ENGINE_NOW=$(node -p "require('$repo/crates/browser-engine/engine-pin.json').issued")" \
      --tag purlis-runner-probe:e2e "$probe" >/dev/null
    rm -rf "$probe"
    CLUSTER_POOL_TEST_PROBE_IMAGE=$(by_digest purlis-runner-probe:e2e purlis-runner-probe) \
    CLUSTER_POOL_TEST_CONTEXT=$context \
      "$repo/tools/tests-ran.sh" -- cargo test --manifest-path "$repo/Cargo.toml" --locked -p purlis-app \
      --lib -- behaviour::on_a_cluster_pool:: --ignored --test-threads=1 --nocapture
  fi

  step "the guide's pool, its key and a teammate's rights"
  guide_run pool --value "ghcr.io/purlis/purlis-runner@<runner digest>=$runner"
  # The key the guide has the admin give their teammates is read from the signing key's Secret, not
  # from the Pool's status (#4495): it is a key of the form a desktop pins, and the key an honest
  # operator's Pool names.
  admins_key=$(guide_run pool-key)
  case $admins_key in
    ed25519:????????????????????????????????????????????????????????????????) ;;
    *)
      echo "the guide's key is not ed25519: and 64 hex digits: $admins_key" >&2
      exit 1
      ;;
  esac
  tries=0
  until [ "$(kubectl --context "$context" get pools.runners.purlis.dev team --output jsonpath='{.status.signingKey}')" = "$admins_key" ]; do
    tries=$((tries + 1))
    if [ "$tries" -ge 60 ]; then
      echo "the guide's pool named no key, or another than the Secret's, within a minute" >&2
      exit 1
    fi
    sleep 1
  done
  guide_run teammate --value "<their name>=guide-teammate@example.com" --value "<their namespace>=guide-teammate"
  # The teammate's rights stop at their own namespace.
  if kubectl --context "$context" auth can-i delete claims.runners.purlis.dev --namespace default --as guide-teammate@example.com >/dev/null; then
    echo "the guide's teammate may delete Claims outside their own namespace" >&2
    exit 1
  fi

  step "uninstalled, the chart leaves the definitions and the policy"
  helm uninstall purlis-cluster-operator --kube-context "$context" --namespace purlis-system --wait
  kubectl --context "$context" get crd/pools.runners.purlis.dev crd/claims.runners.purlis.dev \
    validatingadmissionpolicy/purlis-claims-use-their-pool \
    validatingadmissionpolicybinding/purlis-claims-use-their-pool \
    validatingadmissionpolicy/purlis-forge \
    validatingadmissionpolicybinding/purlis-forge \
    validatingadmissionpolicy/purlis-operator-writes-only-a-runners-shape \
    validatingadmissionpolicybinding/purlis-operator-writes-only-a-runners-shape \
    validatingadmissionpolicy/purlis-operator-writes-what-its-pool-says \
    validatingadmissionpolicybinding/purlis-operator-writes-what-its-pool-says \
    validatingadmissionpolicy/purlis-operator-changes-only-a-sandboxs-mode \
    validatingadmissionpolicybinding/purlis-operator-changes-only-a-sandboxs-mode >/dev/null
}

# Pool setup's side, on clusters of its own, and so on a kubeconfig of its own: making a cluster
# changes the current context, which the operator's tests use. The registry is the one it shares.
setup_side() {
  KUBECONFIG=$sides/kubeconfig
  export KUBECONFIG

  step "Pool setup on a bare cluster of its own"
  # Pool setup's cluster path (#4492, #4493, #4494): its state read through kubectl on a second
  # cluster, with nothing of purlis on it, apart from the one the chart installed above, then its
  # Install pressed a part at a time, with the operator's image of this run, then a Pool of this
  # run's runner image made by its Pool step, and a Claim on it ready. Its nodes pull from the same
  # registry. Its kubelet gives every container that names no seccomp profile the runtime's default
  # one (`seccompDefault`), as a hardened cluster's does: upstream's controller names none.
  setup_cluster=$cluster-setup
  kind create cluster --name "$setup_cluster" --image "$node" --wait 120s --config - <<'CONFIG'
kind: Cluster
apiVersion: kind.x-k8s.io/v1alpha4
kubeadmConfigPatches:
  - |
    kind: KubeletConfiguration
    apiVersion: kubelet.config.k8s.io/v1beta1
    seccompDefault: true
CONFIG
  # Asked of the kubelet itself: a patch kind no longer applies would pass unseen.
  for n in $(kind get nodes --name "$setup_cluster"); do
    kubelet=$(kubectl --context "kind-$setup_cluster" get --raw "/api/v1/nodes/$n/proxy/configz")
    case $kubelet in
      *'"seccompDefault":true'*) ;;
      *)
        echo "the kubelet of $n does not give containers the runtime's default seccomp profile" >&2
        exit 1
        ;;
    esac
  done
  for n in $(kind get nodes --name "$setup_cluster"); do
    docker exec "$n" mkdir -p "/etc/containerd/certs.d/localhost:$port"
    printf '[host."http://%s:5000"]\n' "$registry" |
      docker exec -i "$n" cp /dev/stdin "/etc/containerd/certs.d/localhost:$port/hosts.toml"
  done
  POOL_SETUP_TEST_CONTEXT=kind-$setup_cluster POOL_SETUP_TEST_OPERATOR_IMAGE=$operator \
  POOL_SETUP_TEST_RUNNER_IMAGE=$runner \
    "$repo/tools/tests-ran.sh" -- cargo test --manifest-path "$repo/Cargo.toml" --locked -p purlis-core \
    --test it -- pool_setup_on_a_kind_cluster:: --ignored --test-threads=1 --nocapture

  # A push to main runs no more than it did: a pull request, the merge queue and the nightly run
  # this one.
  if [ "${GITHUB_EVENT_NAME:-}" = push ]; then
    echo "not run on a push: an older cluster operator's update"
    return 0
  fi

  step "an older published cluster operator is updated while a runner of it runs"
  # The operator main published on 2026-11-22, by digest from its public package, on a cluster of its
  # own (operator/e2e/older-operator/), then updated to this run's by Pool setup. The setup cluster
  # goes first, for its memory.
  [ "${KEEP:-}" = 1 ] || kind delete cluster --name "$setup_cluster"
  older_cluster=$cluster-older
  printf 'kind: Cluster\napiVersion: kind.x-k8s.io/v1alpha4\n' |
    kind create cluster --name "$older_cluster" --image "$node" --wait 120s --config -
  for n in $(kind get nodes --name "$older_cluster"); do
    docker exec "$n" mkdir -p "/etc/containerd/certs.d/localhost:$port"
    printf '[host."http://%s:5000"]\n' "$registry" |
      docker exec -i "$n" cp /dev/stdin "/etc/containerd/certs.d/localhost:$port/hosts.toml"
  done
  OLDER_OPERATOR_TEST_CONTEXT=kind-$older_cluster POOL_SETUP_TEST_OPERATOR_IMAGE=$operator \
  POOL_SETUP_TEST_RUNNER_IMAGE=$runner \
    "$repo/tools/tests-ran.sh" -- cargo test --manifest-path "$repo/Cargo.toml" --locked -p purlis-core \
    --test it -- an_older_cluster_operator_is_updated_on_a_kind_cluster:: --ignored --test-threads=1 --nocapture
}

# The operator's tests mostly wait on the cluster, on a machine with memory to spare, so Pool
# setup's side runs beside them. Every program either runs was compiled above.
run_sides
