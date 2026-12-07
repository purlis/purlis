// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The Linux jobs' package install, cached and bounded (#1477). Run with `node --test tools/`.
//
// The script runs against stand-ins for `apt-get`, `timeout` and `dpkg-query` put first on
// PATH, and with no `sudo`, so what it would ask of the mirror is read from a log and never
// sent anywhere.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = join(dirname(fileURLToPath(import.meta.url)), "linux-packages.sh");

// A machine to run the script on: a bin/ of stand-ins, an archives/ apt downloads into, a log
// of every apt-get call, and the files GitHub hands a step for its outputs and its summary.
// `osRelease` is the distribution's /etc/os-release, or null for none.
function machine({
  failUpdates = 0,
  failInstalls = 0,
  failOffline = false,
  offlineTimesOut = false,
  manyInstalled = false,
  osRelease = "ID=ubuntu\nVERSION_CODENAME=noble\n",
  offlineHas = "socat bubblewrap",
  cutInstallInterrupts = false,
  dpkgLocked = 0,
  dpkgCannotRepair = false,
  interrupted = false,
  installError = "",
} = {}) {
  const root = mkdtempSync(join(tmpdir(), "linux-packages-"));
  const release = join(root, "os-release");
  if (osRelease !== null) writeFileSync(release, osRelease);
  const bin = join(root, "bin");
  const archives = join(root, "archives");
  mkdirSync(bin);
  mkdirSync(archives);
  const log = join(root, "apt.log");
  // dpkg's state: this file is there while an install it ran is left half done.
  const halfDone = join(root, "dpkg-interrupted");
  if (interrupted) writeFileSync(halfDone, "");
  const write = (name, body) => {
    writeFileSync(join(bin, name), `#!/bin/sh\n${body}\n`);
    chmodSync(join(bin, name), 0o755);
  };
  // `timeout -k 10 SECONDS COMMAND...`: the limit is logged, and the command runs.
  write("timeout", `echo "timeout $3" >> "${log}"; shift 3; exec "$@"`);
  // A count per kind of call, so the Nth update or install can be made to time out (124).
  write(
    "apt-get",
    `echo "apt-get $*" >> "${log}"
# A sources list named on the command line is kept, so a test can read what it asked for.
for a in "$@"; do case "$a" in Dir::Etc::SourceList=*) cp "\${a#*=}" "${root}/sources-seen" ;; esac; done
kind=install
case "$*" in *update*) kind=update ;; *--no-download*) kind=offline ;; esac
# As apt does while dpkg is left half done: refuse every call, the update among them, at once.
[ -e "${halfDone}" ] && { echo "E: dpkg was interrupted, you must manually run 'sudo dpkg --configure -a' to correct the problem." >&2; exit 100; }
n=$(cat "${root}/$kind.n" 2>/dev/null || echo 0); n=$((n + 1)); echo $n > "${root}/$kind.n"
case $kind in
  update) [ $n -le ${failUpdates} ] && exit 124 ;;
  offline) [ ${offlineTimesOut ? 1 : 0} = 1 ] && { echo "Unpacking libfoo:amd64 (1.0-1) ..."; exit 124; }
    [ ${failOffline ? 1 : 0} = 1 ] && { echo "E: Unable to correct problems, you have held broken packages." >&2; exit 100; }
    # As apt does: a .deb named on the command line counts as downloaded only when it lies in
    # the archives directory. Anywhere else apt queues it as a download, which --no-download
    # drops, and the install fails (#1477: every warm run on 2026-10-10 failed this way).
    # A package named by name installs offline only when the image has it or its file is in the
    # archives: offlineHas stands for both.
    for a in "$@"; do
      case "$a" in
        *.deb)
          [ "$(dirname "$a")" = "${archives}" ] && [ -e "$a" ] || {
            echo "E: Unable to fetch some archives, maybe run apt-get update or try with --fix-missing?" >&2; exit 100; } ;;
        -* | install | *=* | *:*) ;;
        *)
          case " ${offlineHas} " in *" $a "*) ;; *)
            echo "E: Unable to fetch some archives, maybe run apt-get update or try with --fix-missing?" >&2; exit 100 ;;
          esac ;;
      esac
    done ;;
  install) [ $n -le ${failInstalls} ] && {
      [ -n ${JSON.stringify(installError)} ] && { echo ${JSON.stringify(installError)} >&2; exit 100; }
      [ ${cutInstallInterrupts ? 1 : 0} = 1 ] && touch "${halfDone}"
      exit 124; }
    touch "${archives}/libfoo_1.0-1_amd64.deb" "${archives}/libbar_1%3a2.0_amd64.deb" "${archives}/stale_0.1_amd64.deb" ;;
esac
exit 0`,
  );
  // dpkg itself, asked only to finish what an install it ran left half done. Its first
  // \`dpkgLocked\` calls find the lock still held by the dpkg an install cut off left running.
  write(
    "dpkg",
    `echo "dpkg $*" >> "${log}"
n=$(cat "${root}/dpkg.n" 2>/dev/null || echo 0); n=$((n + 1)); echo $n > "${root}/dpkg.n"
[ $n -le ${dpkgLocked} ] && { echo "dpkg: error: dpkg database lock was locked by another process with pid 2932" >&2; exit 2; }
[ ${dpkgCannotRepair ? 1 : 0} = 1 ] && { echo "dpkg: error processing package libfoo (--configure)" >&2; exit 1; }
rm -f "${halfDone}"`,
  );
  // What is installed: the two the install brought, and not the stale one.
  // With `manyInstalled`, thousands more after them, as on a runner image: more than a pipe holds.
  write(
    "dpkg-query",
    `printf 'libfoo_1.0-1_amd64\\nlibbar_1:2.0_amd64\\n'${
      manyInstalled ? `; i=0; while [ $i -lt 4000 ]; do echo "filler-package-$i"_1.2.3-4ubuntu0.1_amd64; i=$((i + 1)); done` : ""
    }`,
  );
  const output = join(root, "output");
  const summary = join(root, "summary");
  writeFileSync(output, "");
  writeFileSync(summary, "");
  const run = (...args) => {
    const r = spawnSync("bash", [script, ...args], {
      encoding: "utf8",
      env: {
        PATH: `${bin}:${process.env.PATH}`,
        HOME: root,
        GITHUB_OUTPUT: output,
        GITHUB_STEP_SUMMARY: summary,
        ImageOS: "ubuntu24",
        ImageVersion: "20261005.1",
        LINUX_PACKAGES_SUDO: "",
        LINUX_PACKAGES_ARCHIVES: archives,
        LINUX_PACKAGES_PAUSE: "0",
        LINUX_PACKAGES_OS_RELEASE: release,
        RUNNER_TEMP: root,
      },
    });
    return {
      ...r,
      apt: existsSync(log) ? readFileSync(log, "utf8").trim().split("\n") : [],
      output: readFileSync(output, "utf8"),
      summary: readFileSync(summary, "utf8"),
    };
  };
  return { root, archives, run };
}

// The step output file is appended to, as GitHub's is, so the last key= line is this run's.
const outputOf = (r, name) =>
  [...r.output.matchAll(new RegExp(`^${name}=(.*)$`, "gm"))].at(-1)?.[1];
const keyOf = (r) => outputOf(r, "key");

test("the cache key is the package list, whatever its order, and the runner image", () => {
  const { run } = machine();
  const a = keyOf(run("key", "socat", "bubblewrap"));
  const b = keyOf(run("key", "bubblewrap", "socat", "socat"));
  const c = keyOf(run("key", "bubblewrap"));
  assert.ok(a, "no key= line in the step's output");
  assert.equal(a, b);
  assert.notEqual(a, c);
  assert.match(a, /^linux-packages-v2-ubuntu24-[\w-]+-[0-9a-f]{16}-20261005\.1$/);
});

test("another runner image restores an older image's cache of the same list, and of no other", () => {
  const { run } = machine();
  const r = run("key", "socat", "bubblewrap");
  const key = keyOf(r);
  const prefix = outputOf(r, "prefix");
  // The key is the prefix and the image, so a cache this list saved on any image shares it.
  assert.equal(key, `${prefix}20261005.1`);
  assert.ok(!keyOf(run("key", "bubblewrap")).startsWith(prefix));
  // And no v1 name: nothing saves under it, so it could only restore a cache long evicted (#3551).
  assert.equal(outputOf(r, "previous"), undefined);
});

test("--tauri names the same list as writing Tauri's packages out", () => {
  const { run } = machine();
  const tauri = keyOf(run("key", "--tauri", "socat"));
  const written = keyOf(
    run(
      "key",
      "socat",
      "libwebkit2gtk-4.1-dev",
      "libxdo-dev",
      "libssl-dev",
      "libayatana-appindicator3-dev",
      "librsvg2-dev",
    ),
  );
  assert.equal(tauri, written);
});

test("a first install from the mirror is bounded, keeps what it downloaded, and says how long it took", () => {
  const { root, run } = machine();
  const cache = join(root, "cache");
  const r = run("install", "--cache", cache, "socat");
  assert.equal(r.status, 0, r.stderr);
  assert.ok(r.apt.some((l) => l.startsWith("apt-get") && l.includes("update")));
  assert.ok(r.apt.some((l) => l.startsWith("apt-get") && l.includes("install") && l.endsWith("socat")));
  assert.ok(r.apt.filter((l) => l.startsWith("timeout")).length >= 2, "every apt-get runs under a timeout");
  assert.match(r.output, /^save=true$/m);
  assert.deepEqual(readdirSync(cache).sort(), ["libbar_1%3a2.0_amd64.deb", "libfoo_1.0-1_amd64.deb"]);
  assert.match(r.summary, /from the mirror/);
  assert.match(r.summary, /\d+ s/);
});

test("the files are kept when the image lists thousands of installed packages", () => {
  const { root, run } = machine({ manyInstalled: true });
  const cache = join(root, "cache");
  const r = run("install", "--cache", cache, "socat");
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(readdirSync(cache).sort(), ["libbar_1%3a2.0_amd64.deb", "libfoo_1.0-1_amd64.deb"]);
});

test("with the cache restored, the install never asks the mirror", () => {
  const { root, archives, run } = machine();
  const cache = join(root, "cache");
  mkdirSync(cache);
  writeFileSync(join(cache, "libfoo_1.0-1_amd64.deb"), "");
  const r = run("install", "--cache", cache, "socat");
  assert.equal(r.status, 0, r.stderr);
  const apt = r.apt.filter((l) => l.startsWith("apt-get"));
  assert.equal(apt.length, 1, apt.join("\n"));
  assert.match(apt[0], /--no-download/);
  assert.ok(apt[0].includes(join(archives, "libfoo_1.0-1_amd64.deb")), apt[0]);
  assert.doesNotMatch(r.stdout + r.stderr, /::warning/);
  assert.doesNotMatch(r.output, /^save=true$/m);
  assert.match(r.summary, /from the cache/);
});

test("a cache refilled from the mirror holds the files now installed, and not the ones that did not fit", () => {
  const { root, run } = machine({ failOffline: true });
  const cache = join(root, "cache");
  mkdirSync(cache);
  writeFileSync(join(cache, "libfoo_0.9-1_amd64.deb"), "");
  const r = run("install", "--cache", cache, "socat");
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.output, /^save=true$/m);
  assert.deepEqual(readdirSync(cache).sort(), [
    "libbar_1%3a2.0_amd64.deb",
    "libfoo_1.0-1_amd64.deb",
  ]);
});

test("where the packages came from is a notice on the run, read without its log", () => {
  const { root, run } = machine();
  const cache = join(root, "cache");
  mkdirSync(cache);
  writeFileSync(join(cache, "libfoo_1.0-1_amd64.deb"), "");
  assert.match(
    run("install", "--cache", cache, "socat").stdout,
    /^::notice title=Linux packages::1 packages installed in \d+ s from the cache, without asking the mirror\.$/m,
  );
  assert.match(
    machine().run("install", "socat").stdout,
    /^::notice title=Linux packages::1 packages installed in \d+ s from the mirror, on attempt 1 of 2\./m,
  );
});

test("a restored cache that lacks a package asked for goes to the mirror", () => {
  // Restored from an older image's key (#3547), the files are what that image lacked: a package it
  // had preinstalled and this image has not is in none of them, so the offline install must name
  // the packages too, fail on the missing one, and go on to the mirror.
  const { root, run } = machine({ offlineHas: "" });
  const cache = join(root, "cache");
  mkdirSync(cache);
  writeFileSync(join(cache, "libfoo_1.0-1_amd64.deb"), "");
  const r = run("install", "--cache", cache, "socat");
  assert.equal(r.status, 0, r.stderr);
  const offline = r.apt.find((l) => l.includes("--no-download"));
  assert.ok(offline && / socat( |$)/.test(offline), `the offline install did not name socat: ${offline}`);
  assert.ok(r.apt.some((l) => l.includes("update")), "never went to the mirror");
});

test("a cache the image no longer fits falls back to the mirror", () => {
  const { root, run } = machine({ failOffline: true });
  const cache = join(root, "cache");
  mkdirSync(cache);
  writeFileSync(join(cache, "libfoo_1.0-1_amd64.deb"), "");
  const r = run("install", "--cache", cache, "socat");
  assert.equal(r.status, 0, r.stderr);
  assert.ok(r.apt.some((l) => l.includes("update")));
  assert.match(r.stdout + r.stderr, /::warning[^\n]*apt-get said: E: Unable to correct problems/);
  assert.match(r.summary, /from the mirror/);
});

test("an offline install cut off mid-unpack has dpkg finish it before the mirror is asked", () => {
  // 2026-11-02, job 125101772698: the offline install of 184 packages hit its 60 s limit with 151
  // unpacked, and both mirror attempts then failed at once on "dpkg was interrupted, you must
  // manually run 'sudo dpkg --configure -a'", a failure blamed on the mirror.
  const { root, run } = machine({ offlineTimesOut: true });
  const cache = join(root, "cache");
  mkdirSync(cache);
  writeFileSync(join(cache, "libfoo_1.0-1_amd64.deb"), "");
  const r = run("install", "--cache", cache, "socat");
  assert.equal(r.status, 0, r.stderr);
  const offline = r.apt.findIndex((l) => l.includes("--no-download"));
  const configure = r.apt.findIndex((l) => l === "dpkg --configure -a");
  const update = r.apt.findIndex((l) => l.startsWith("apt-get") && l.includes("update"));
  assert.ok(offline >= 0 && offline < configure && configure < update, r.apt.join("\n"));
  assert.match(r.stdout, /::warning[^\n]*the cached \.deb files did not install in \d+ s/);
});

test("a mirror install that fails has dpkg finish what it left before the second attempt", () => {
  const { run } = machine({ failInstalls: 1 });
  const r = run("install", "socat");
  assert.equal(r.status, 0, r.stderr);
  const configure = r.apt.findIndex((l) => l === "dpkg --configure -a");
  const updates = r.apt.flatMap((l, i) => (l.startsWith("apt-get") && l.includes("update") ? [i] : []));
  assert.equal(updates.length, 2, r.apt.join("\n"));
  assert.ok(updates[0] < configure && configure < updates[1], r.apt.join("\n"));
});

test("dpkg left interrupted past the first repair is repaired again, and the install tried again", () => {
  // 2026-12-04, job 145213642048: the install hit its 120 s limit mid-unpack, \`dpkg --configure -a\`
  // found the cut-off dpkg still holding the lock, and the second attempt's update refused with
  // "dpkg was interrupted": the step failed and blamed the mirror, which had answered in 4 s.
  const { run } = machine({ failInstalls: 1, cutInstallInterrupts: true, dpkgLocked: 1 });
  const r = run("install", "socat");
  assert.equal(r.status, 0, r.stdout + r.stderr);
  const configures = r.apt.flatMap((l, i) => (l === "dpkg --configure -a" ? [i] : []));
  assert.equal(configures.length, 2, r.apt.join("\n"));
  const last = r.apt.findLastIndex((l) => l.startsWith("apt-get") && l.includes("update"));
  assert.ok(configures[1] < last, r.apt.join("\n"));
  assert.match(r.stdout, /::warning[^\n]*dpkg was left interrupted/);
});

test("a runner whose dpkg stays interrupted fails naming dpkg, not the mirror", () => {
  const { run } = machine({ interrupted: true, dpkgCannotRepair: true });
  const r = run("install", "socat");
  assert.notEqual(r.status, 0);
  const error = r.stdout.split("\n").find((l) => l.startsWith("::error"));
  assert.match(error, /dpkg was left interrupted/);
  assert.match(error, /dpkg --configure -a/);
  assert.doesNotMatch(error, /mirror|slow or down/);
  assert.doesNotMatch(r.summary, /slow or down/);
  // Repaired once and tried again, no more: a dpkg that cannot be repaired is not asked again.
  assert.equal(r.apt.filter((l) => l === "dpkg --configure -a").length, 1, r.apt.join("\n"));
});

test("a mirror that fails to serve the packages still blames the mirror, and asks no dpkg repair of its own", () => {
  const { run } = machine({
    failInstalls: 2,
    installError:
      "E: Failed to fetch http://azure.archive.ubuntu.com/ubuntu/pool/main/s/socat/socat_1.8.0.0-4build3_amd64.deb  Could not connect to azure.archive.ubuntu.com:80 (10.0.0.1), connection timed out",
  });
  const r = run("install", "socat");
  assert.notEqual(r.status, 0);
  assert.match(r.stdout, /::error[^\n]*the image's mirror and http:\/\/\S+ are slow or down/);
  assert.doesNotMatch(r.stdout, /dpkg was left interrupted/);
});

test("an install that works never asks dpkg to finish anything", () => {
  const { run } = machine();
  assert.ok(run("install", "socat").apt.every((l) => !l.startsWith("dpkg")));
});

test("a mirror that hangs once is tried once more", () => {
  const { run } = machine({ failUpdates: 1 });
  const r = run("install", "socat");
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.apt.filter((l) => l.startsWith("apt-get") && l.includes("update")).length, 2);
  assert.match(r.summary, /attempt 2 of 2/);
});

test("the second attempt asks another mirror, the distribution's own, for the update and the install", () => {
  const { root, run } = machine({ failUpdates: 1 });
  const r = run("install", "socat");
  assert.equal(r.status, 0, r.stderr);
  const [first, ...rest] = r.apt.filter((l) => l.startsWith("apt-get"));
  assert.doesNotMatch(first, /SourceList/);
  assert.equal(rest.length, 2, rest.join("\n"));
  // That list alone: the image's own sources, its mirror among them, are left out.
  const lists = rest.map((l) => l.match(/-o Dir::Etc::SourceList=(\S+)/)?.[1]);
  assert.ok(lists[0], rest[0]);
  assert.equal(lists[0], lists[1]);
  for (const l of rest) assert.match(l, /-o Dir::Etc::SourceParts=\S+/);
  const seen = readFileSync(join(root, "sources-seen"), "utf8");
  for (const suite of ["noble", "noble-updates", "noble-security"])
    assert.match(
      seen,
      new RegExp(
        `^deb \\[signed-by=/usr/share/keyrings/ubuntu-archive-keyring\\.gpg\\] http://\\S+\\.ubuntu\\.com/\\S+ ${suite} main restricted universe multiverse$`,
        "m",
      ),
    );
  assert.match(r.stdout, /::warning[^\n]*trying once more from http:\/\/\S+\.ubuntu\.com/);
  assert.match(r.summary, /attempt 2 of 2, from http:\/\/\S+\.ubuntu\.com/);
});

test("off Ubuntu there is no other mirror to ask, so the second attempt asks the same sources", () => {
  for (const osRelease of ["ID=fedora\nVERSION_CODENAME=\n", null]) {
    const { run } = machine({ failUpdates: 1, osRelease });
    const r = run("install", "socat");
    assert.equal(r.status, 0, r.stderr);
    assert.ok(r.apt.every((l) => !l.includes("SourceList")));
  }
});

test("a mirror that hangs twice fails the step with a message saying so", () => {
  const { run } = machine({ failInstalls: 2 });
  const r = run("install", "socat");
  assert.notEqual(r.status, 0);
  assert.equal(r.apt.filter((l) => l.startsWith("apt-get") && l.includes("update")).length, 2);
  assert.match(r.stdout + r.stderr, /::error[^\n]*mirror/);
  assert.match(r.summary, /failed/);
});

test("without --cache nothing is kept for a cache and nothing is read from one", () => {
  const { run } = machine();
  const r = run("install", "--tauri");
  assert.equal(r.status, 0, r.stderr);
  assert.doesNotMatch(r.output, /save=/);
  assert.ok(r.apt.every((l) => !l.includes("--no-download")));
  assert.ok(r.apt.some((l) => l.includes("libwebkit2gtk-4.1-dev")));
});

test("with --refresh the cached files go to apt's archives but the install asks the mirror, and the set is saved anew", () => {
  const { root, archives, run } = machine();
  const cache = join(root, "cache");
  mkdirSync(cache);
  writeFileSync(join(cache, "libfoo_0.9-1_amd64.deb"), "");
  const r = run("install", "--cache", cache, "--refresh", "socat");
  assert.equal(r.status, 0, r.stderr);
  const apt = r.apt.filter((l) => l.startsWith("apt-get"));
  assert.ok(apt.every((l) => !l.includes("--no-download")), apt.join("\n"));
  assert.ok(apt.some((l) => l.includes("update")));
  // There for apt to reuse when its version is still the one the index names.
  assert.ok(existsSync(join(archives, "libfoo_0.9-1_amd64.deb")));
  assert.match(r.output, /^save=true$/m);
  assert.deepEqual(readdirSync(cache).sort(), ["libbar_1%3a2.0_amd64.deb", "libfoo_1.0-1_amd64.deb"]);
  assert.match(r.summary, /from the mirror/);
});

test("the second attempt keeps the image's own package lists", () => {
  const { run } = machine({ failUpdates: 1 });
  const r = run("install", "socat");
  const update = r.apt.filter((l) => l.startsWith("apt-get") && l.includes("update"))[1];
  assert.match(update, /-o APT::Get::List-Cleanup=0/);
});

test("off Ubuntu a failed install blames the one mirror there is", () => {
  const { run } = machine({ failInstalls: 2, osRelease: null });
  const r = run("install", "socat");
  assert.notEqual(r.status, 0);
  assert.match(r.stdout, /::error[^\n]*the distribution's mirror is slow or down/);
});

// The action around the script: a pull request cannot run it, so its wiring is read here.
test("the action restores this image's key, then another image's; main refreshes, and saves only what the mirror gave", () => {
  const action = readFileSync(
    join(dirname(script), "..", ".github", "actions", "linux-packages", "action.yml"),
    "utf8",
  );
  assert.match(
    action,
    /key: \$\{\{ steps\.key\.outputs\.key \}\}\n\s+restore-keys: \|\n\s+\$\{\{ steps\.key\.outputs\.prefix \}\}\n(?!\s+\$)/,
  );
  assert.match(
    action,
    /REFRESH: \$\{\{ github\.ref == 'refs\/heads\/main' && steps\.restore\.outputs\.cache-hit != 'true' \}\}/,
  );
  assert.match(action, /\[ "\$REFRESH" = true \] && args\+=\(--refresh\)/);
  const save = action.match(/- if: (.*)\n\s+uses: actions\/cache\/save@/)?.[1];
  assert.equal(
    save,
    "github.ref == 'refs/heads/main' && steps.restore.outputs.cache-hit != 'true' && steps.install.outputs.save == 'true'",
  );
});
