# The runner image

A **runner** is the same session host as the person's own machine: `purlis serve`, on a
machine with no window (spec #2041). In a pool, Docker on this machine or a cluster, each
runner is a container started from a **runner image**. purlis builds one for every release it
publishes, dev and stable, of the same version as the release's app. A team can also build its
own, as long as it keeps the contract below.

## purlis's own image

- **Where:** `ghcr.io/purlis/purlis-runner`, a public package of the `purlis` organisation on
  GitHub. Pulling it needs no sign-in. Before each push, the workflow checks through GitHub's
  packages API that the package is public. Before any tag or signature, it checks again, and
  that the registry serves both images to anyone who has not signed in. If either check cannot
  get a clear answer, the run stops. Once the image is signed and attested, a job with no
  registry sign-in pulls both architectures and checks the signature and the provenance, and a
  release does not name an image that fails. An image that fails its checks is never pushed.
  An image can still be left in the package untagged and unsigned when a later step fails, such
  as the other architecture's build; pull only a digest a release names. The `image leftovers`
  workflow lists such images once a day, three days after their run failed (#4930), and a person
  deletes them in the package's settings; the run's summary links each one. It lists only an
  untagged image that the failed run recorded as its own push and that no tag reaches, never an
  index's own images, signatures or attestations, and deletes nothing itself: deleting with a
  workflow's token would need the repository to hold the Admin role on the package, which every
  job holding `packages: write` would then hold too. If the
  package is ever deleted, every run stops until someone pushes a new one by hand and makes it
  public in its settings.
- **What:** `linux/amd64` and `linux/arm64` under one index. Each architecture is built on
  a GitHub runner of that architecture, from the `purlis` binary compiled there the way the
  Linux release binary is: the pinned toolchain, `cargo auditable`, the `dev-release`
  profile, no cache. purlis's plugin is copied in beside it from the same commit.
- **Its version:** each release (`release.yml`) calls `runner-image.yml` for the commit and the
  version it publishes, so the image's `purlis --version` says the version its app announces,
  a dev build's `<version>-dev.<run>` included (`PURLIS_VERSION_STAMP`). The release's update
  manifest names the image by digest as `runnerImage`, signed with the updater's key (see
  [Updating](updating.md#the-runner-image-a-release-names)).
- **Its runner contract** (#10066): the image carries the label `dev.purlis.runner-contract`,
  such as `session-1.link-1.runner-3`. It holds the session protocol's major, the host link's
  major and the runner contract's own number, which goes up whenever a desktop needs something
  an older runner cannot do. After an update, a Docker pool of this image keeps its runner while
  that runner's image has the same label as the desktop's build, so the runner's home and the
  sign-ins in it stay. The Pool page then says a newer runner image is available and offers
  **Update runner**. An image with another label, or none (one built before the label), is
  moved as below. The dev-lane image, built on this one, has the same label. A kept runner of
  an older purlis signs profiles in and out as one of the desktop's own version does.
- **When the runner contract rises** (#10066): raising `RUNNER_CONTRACT`
  (`crates/purlis-core/src/runnerimage.rs`) is the only way a release reaches the runners that
  updates keep. Raise it, and the Dockerfile's label with it, for:
  - a fix of the image's own security: a CVE in its base, or the base's weekly pin
    (`runner-image/base.json`), which carries those fixes;
  - any fix of the runner's security in the `purlis` it runs;
  - any change to the plugin at `/usr/local/lib/purlis/plugin` (`app/src-tauri/plugin`), whose
    skills and hooks would otherwise go stale on kept runners;
  - anything else a desktop needs that an older runner cannot do.

  A test fails at each change to `runner-image/Dockerfile` or the plugin until
  `runner-image/contract.sha256` is written again, with the line the test prints, so each such
  change is a decision about the contract. The weekly re-pin of the base changes only
  `base.json`, which the test does not read: whoever lands the weekly pin raises the contract
  by hand, in that same pull request, when the pin changes the runner's base.
- **When it moves:** after an update past its runner contract, or when the person presses
  Update runner, a Docker pool of this image gets a runner of the new version beside its old
  one: new chats start on it, and
  the old runner keeps its chats until they end, then is removed. Its chats' conversations are
  copied to the new runner's home first, at the same place there, by a short-lived container of
  the new image with no network and the old home read-only, whether the old runner runs, stopped
  or had its container removed outside purlis (#10753). Where some can't be copied, the old runner
  is held (#10737): Devices names their chats and why, and offers to try again or to discard them. A sign-in is held by one
  runner at a time: while the old runner has chats, a new chat on the new runner asks to sign
  in there. Once the old runner's last chat has ended, and before it is removed with its home
  volume, its profiles' sign-ins are carried to the new runner's home volume, on the Docker
  host, by a short-lived container of the new image with no network: each harness's sign-in
  file alone (Claude Code's `.credentials.json`, Codex's and opencode's `auth.json`), never a
  link, a setting, a hook, an instruction or a transcript, and nothing of purlis's own. The
  container writes only into a folder of its own under the new runner's data home, and the new
  runner takes each sign-in in as it keeps the profile. One the new runner was signed in with
  meanwhile is kept over it. One that cannot be carried is signed in again, and the old runner is
  removed all the same (#4011, #4055; ADR 0095, amended 2026-10-30). When the person changes
  which image a pool runs, or presses Update runner or Replace runner, the old runner is looked at
  as the last step, so one with nothing left to finish or bring back has handed on the sign-ins that
  can be carried before the press is said to be done (#10410, #10425).
- **Tags:** `sha-<commit>` for the commit it was built from, and `main` for the image of
  the latest commit. `main` only moves forward: when an older commit's run finishes after
  a newer one's, its image gets only its `sha-<commit>` tag. Tags can move, so a pool names
  the image by its **digest**. The run's summary and its `runner-image` artifact record the
  digest.
- **Signed:** each image is signed keyless with [cosign](https://docs.sigstore.dev/), by the
  `runner-image.yml` workflow on `main`, through GitHub's OIDC identity. No signing key is
  stored anywhere. Keyless signing writes an entry to Sigstore's public transparency log.
  The entry names the image and its digest. To check an image before you use it, with no
  sign-in (cosign 3, the version the workflow uses):

  ```bash
  cosign verify ghcr.io/purlis/purlis-runner@sha256:<digest> \
    --certificate-identity https://github.com/purlis/purlis/.github/workflows/runner-image.yml@refs/heads/main \
    --certificate-github-workflow-repository purlis/purlis \
    --certificate-oidc-issuer https://token.actions.githubusercontent.com
  ```

  `runner-image.yml` is a workflow a release calls, so the certificate is checked to come from a
  run in `purlis/purlis` itself, and not only to name the workflow.

  The image of a stable release is signed on its tag: use
  `runner-image.yml@refs/tags/v<version>` as the identity.

- **Build provenance and an SBOM:** each published image carries SLSA build provenance,
  attached to the image the release names (its multi-architecture index), and a CycloneDX SBOM
  of each architecture's image. The SBOM lists the image's Ubuntu packages and the crates the
  `purlis` binary was built from. Each is stored by GitHub and pushed to the registry beside
  the image, and the run that pushed the image verifies each one before it ends, so a release
  never names an image without them. To check them yourself (`gh attestation` needs `gh` signed
  in to any GitHub account, to read GitHub's attestation API; the registry needs no sign-in):

  ```bash
  # Provenance: built by runner-image.yml in purlis/purlis, on a GitHub-hosted runner.
  gh attestation verify oci://ghcr.io/purlis/purlis-runner@sha256:<digest> \
    --repo purlis/purlis \
    --cert-identity https://github.com/purlis/purlis/.github/workflows/runner-image.yml@refs/heads/main \
    --deny-self-hosted-runners

  # The SBOM of one architecture's image: its digest is in `docker buildx imagetools inspect`.
  gh attestation verify oci://ghcr.io/purlis/purlis-runner@sha256:<arch digest> \
    --repo purlis/purlis \
    --cert-identity https://github.com/purlis/purlis/.github/workflows/runner-image.yml@refs/heads/main \
    --predicate-type https://cyclonedx.org/bom \
    --format json | jq '.[0].verificationResult.statement.predicate'
  ```

  For a stable release's image, end the identity with `@refs/tags/v<version>`. Add
  `--source-digest <commit>` to check that it was built from a given commit: the provenance
  names the commit the image was built from, since the release that builds it is started by
  the push of that commit.

- **Checked before it is pushed:** each architecture's image is built once, into a file. The
  contract below runs on the image loaded from that file, and only then is the same file pushed,
  untagged, by its digest; the push refuses to change a byte of it. Nothing is tagged or signed
  until the contract has passed for both architectures, and `main` moves last, only after the
  check with no sign-in has passed. A pull request that changes the image builds and checks it
  the same way, and pushes nothing.

The image is Ubuntu 26.04 LTS (its base pinned by digest) with `ca-certificates`, `git` and
`tini`, `gh` and `glab`, the libraries and the font the browser engine needs (below), the
`purlis` binary and purlis's plugin beside it, and one user, `purlis` (10001), who is not root.
Its source is [`runner-image/Dockerfile`](../runner-image/Dockerfile).

**Its base is built apart, and pinned by digest** ([ADR 0078, amended
2026-11-29](adr/0078/2026-11-29-the-runner-images-base-is-built-on-main-and-pinned-by-digest.md)).
Everything up to and including the Dockerfile's `base` stage, the OS and its packages, `gh`,
`glab` and the user, is `ghcr.io/purlis/purlis-runner-base`, which
[`runner-image-base.yml`](../.github/workflows/runner-image-base.yml) builds on `main` each week,
and whenever that stage changes, and pins in [`runner-image/base.json`](../runner-image/base.json).
Every CI build of the image, and `runner-image.yml`'s build of a pull request, is purlis's own
layers on that pin, so no test build asks Ubuntu's archive. The pin moves only when its pull
request from `runner-image-base/pins` merges. A release does not use it: its build makes the base
from the archive, so a released image carries the Ubuntu packages of the day it was released.
`runner-image.yml` checks the base's provenance before a test build builds on it; to check it
yourself:

```bash
gh attestation verify oci://"$(jq -r '.fixtures["runner-base"].image.ref' runner-image/base.json)" \
  --repo purlis/purlis \
  --cert-identity https://github.com/purlis/purlis/.github/workflows/runner-image-base.yml@refs/heads/main \
  --deny-self-hosted-runners
```

To build the image yourself, hand the pin in as `BASE`
(`--build-arg BASE=$(node tools/fixture-images.mjs --manifest runner-image/base.json from runner-base)`),
or hand nothing in to build the base too, from Ubuntu's archive.

**`gh` and `glab`** are in purlis's image so a chat on a runner can use them. They are not part
of the contract, so a team's own image may leave them out. Each comes from its vendor's own
release package, GitHub's and GitLab's, pinned in the Dockerfile by version and checked by
SHA-256 for each architecture as the build fetches it. A new version of either is a change to
that file, made by hand, so a security fix in either reaches the image only then. Together they
add about 90 MB to the `amd64` image and about 85 MB to the `arm64` one, of about 530 MB, and the
image's SBOM lists both.

No credential comes with them, and what they keep in a runner's home (`.config/gh`,
`.config/glab-cli`, `.local/share/gh`) is out of every sandboxed chat's reach, and
such a chat keeps its settings for them in its own temporary folder. Without a tool declared for
the chat's persona, `gh` on a runner is simply not signed in. A persona's tool named `gh` or `glab` runs as any declared tool does
([ADR 0077](adr/0077-a-forge-sign-in-is-the-humans-through-one-registration-per-forge-host-and-it-mints-nothing-for-an-agent.md)). On an image without the program, an allowed tool is refused with a sentence naming
the program and the pool's image, which a pool gives its runner as `PURLIS_POOL_IMAGE`. Only the
runner's host reads that variable.

## The dev-lane image

A **dev-lane image** is purlis's runner image with a build toolchain added, for a pool whose
chats build and test a repository, purlis's own first among them (#9610). It is a layer on the
runner image, which a pool opts into. The runner image itself carries no compiler, so a pool
that only runs chats does not carry one either. Its source is
[`runner-image/dev.Dockerfile`](../runner-image/dev.Dockerfile), built on a runner image named
by digest, from a build context that holds only the repository's `rust-toolchain.toml`:

```bash
mkdir dev-context && cp rust-toolchain.toml dev-context/
docker build --file runner-image/dev.Dockerfile \
  --build-arg RUNNER=ghcr.io/purlis/purlis-runner@sha256:<digest> dev-context
```

It adds:

- **Rust at the toolchain `rust-toolchain.toml` names**, with its components (rustfmt and
  clippy). rustup reads the file while the image is built, so a bump of the file is a bump of
  the image, and is then removed. The toolchain's own `bin` is on `PATH`, through
  `/usr/local/rust`, because a chat keeps `PATH` and not `RUSTUP_HOME`. The root is read-only
  on a pool and the image has no rustup, so a project that names another toolchain builds with
  this one.
- **`build-essential` and `pkg-config`**, which purlis's crates' build scripts call, and
  **`curl`**.
- **`unzip`**, which `tools/story-baselines-pull.mjs` unpacks a run's story pictures with.
- **Node.js and npm**, at the major version `.nvmrc` names, from Node's own release, pinned by
  version and checked by SHA-256, as rustup-init is. The app (`app/`) installs with npm, from
  its `package-lock.json`. Corepack, which comes with Node, is removed, so no other package
  manager is reached through it.

**Caches stay on the pool's volume.** `CARGO_HOME` is not set, so cargo keeps its registry in
the runner's home, which is the runner's own volume. A sandboxed chat's caches are in its
project's cache home, under purlis's data home on the same volume. A build's `target/` is in the
project's clone, on that volume too. Each of these outlives the chat, so the second build of a
project downloads and compiles only what changed. A chat reaches crates.io and the npm registry
through its sandbox's *Toolchains* preset. The image needs nothing from `static.rust-lang.org`
at run time.

**An ended chat's build outputs are cleared** (#10748). The session host does it by itself, with no
desktop linked. Once a chat is closed and its folder's build outputs (`target/`, `node_modules/`,
`dist/`) are unused for an hour, they go. While the runner's disk is low, those of folders whose
commits reached their base and of chats idle for an hour go too, the longest unused first, until
there is room again. The folder, its branch and uncommitted work stay, and so do the caches above.
A build still running in the background keeps its outputs. Each clearing is a line in the runner's
event log. On an SSH host only the project copies in purlis's data home are looked at.

**One download serves every chat of a project.** The project's chats share one `CARGO_HOME`, so
what one downloads the others have. cargo holds its package-cache lock while it downloads and
unpacks, and not while it builds, so a chat that needs the same crates waits for that download and
then has them. A chat that ends takes every process it started with it, so none is left holding the
lock (#10418).

**Its chats share its memory** (#10429). The session host works out each chat's share: the runner's
limit, less a reserve of a tenth (at least 256 MB, at most 4 GB), divided by the chats running,
those of another purlis host of the same user on the machine included. A chat may use more than its share while there is memory. Once less than the reserve is left, the host
ends the largest process of the chat furthest over its share, never the harness. **A chat within its
share is never touched.** The chat is told at its next command which process it was, what it used,
the chat's share and the runner's total, and so is the person, in a Notice on its pane. Where the system ended a process itself, each chat is told that, and that
it is not known whose it was. Builds take
build slots, which are sized by the CPUs and the memory (`docs/design/build-slots.md`), and a chat's own
`CARGO_BUILD_JOBS` makes one narrower. The host
looks every half second, and every tenth of one while memory is low: it is no limit the kernel
keeps, so a process that takes the whole reserve between two looks still meets the kernel's own
out-of-memory killer, which takes a chat's processes before the host (ADR 0078, amended
2026-12-25).

**It is still a runner image.** It keeps the contract, runs as the same user (10001), and has no
credential built in. `runner-image.yml` builds it on each architecture's candidate on a pull
request and checks it with the contract and with
[`tools/runner-image-dev-check.sh`](../tools/runner-image-dev-check.sh). That script runs the
image as a Docker pool runs a runner, with no network and with only `PATH` and `HOME` in its
environment. It asks for each program at the repository's versions and compiles a C program and
a crate. Then a second runner on the same home volume has to find that build fresh.

**Published with each release** (#9610). `release.yml` calls `runner-image-dev-lane.yml` on the
runner image the release built and checked. It builds the dev-lane image on each architecture,
checks it with the contract and the dev check, and pushes it by digest into the runner image's
own package, tagged `dev-lane-sha-<commit>`. It then signs it, attests its provenance and an
SBOM of each architecture, and pulls and checks it with no sign-in. `dev-lane` moves last, and
only forward. The update manifest names it as `devLaneImage`
([Updating](updating.md#the-dev-lane-image-beside-it)). A dev-lane image that fails never holds
a release back: its manifest then names none. It is checked as the runner image is, with its
own workflow as the identity (`@refs/tags/v<version>` for a stable release):

```bash
cosign verify ghcr.io/purlis/purlis-runner@sha256:<digest> \
  --certificate-identity https://github.com/purlis/purlis/.github/workflows/runner-image-dev-lane.yml@refs/heads/main \
  --certificate-github-workflow-repository purlis/purlis \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
```

**A pool picks it, and follows it** (#9610). Pool setup's Options and the pool's row in Settings ›
Pools offer *Runs chats* (the runner image) and *Runs chats and builds code* (this one); `purlis
pool add --builds-code` is the same choice. The pool's row in `runners.json` keeps it as
`imageKind`. Each update moves the pool to the release's image of the same kind. Where a release
names no dev-lane image, the pool stays on the one it has and its row says so: it never drops to
the image with no tools. Changing the choice on a pool makes a runner of the other image beside
its own, and the old one drains, as after an update.

## The contract

Any runner image, purlis's own or a team's, holds all of this.

### What the check reads

`tools/runner-image-contract.mjs` checks these rows:

```bash
node tools/runner-image-contract.mjs <image>
```

It reads the image's config and runs a check inside the image as the image's own user. Then
it starts the image's default command. It prints every problem it found, one to a line.

| What | Where, and why |
|---|---|
| Linux | The image is for `linux`. |
| `/bin/sh` | A POSIX shell at `/bin/sh`. The check inside the image runs with it. |
| The `purlis` binary | An executable at `/usr/local/bin/purlis`, and `purlis --version` answers with a line that starts with `purlis `. |
| purlis's plugin | `/usr/local/lib/purlis/plugin`, holding `.claude-plugin/plugin.json`, readable by the image's user. `purlis serve` arms a Claude Code chat with the plugin it finds beside its binary, and refuses a sandboxed Claude Code chat when there is none. On a runner every sandboxed chat, Claude Code's among them, runs inside purlis's own Linux wrap, so the image needs neither bubblewrap nor socat. |
| A user who is not root | `USER` is a user number other than 0 (`USER 10001:10001`), so a cluster can check `runAsNonRoot`. Inside the image, `id -u` is not 0. |
| A home | `HOME` is an absolute path to a folder the user can write. purlis keeps its config and data under it, by the XDG base directory rules. On a Docker pool a volume of the runner's own is mounted there; on a cluster pool the runner's home is made on its pod's volume from it ([below](#on-a-cluster-pool)), so `HOME` is not `/` and does not hold `/var/lib/purlis`, through a link or otherwise. |
| `/tmp` | Writable. The session host makes its socket's folder there (`/tmp/purlis-<uid>/`, closed to every other user) unless `XDG_RUNTIME_DIR` names a folder of the user's own. With a read-only root file system, mount a writable volume at `/tmp` and at `HOME`. A Docker pool runs every runner that way: a read-only root, its home on a volume of its own, and a `tmpfs` at `/tmp` mounted `noexec`, so nothing in the image may need to run a program from `/tmp`. **A chat's `TMPDIR` is not there** (#10429): it is a folder of the chat's own in `~/.purlis-tmp/`, on the home's volume, where the programs its builds and tests put there run, under the same sandbox as all the chat runs, and where what it writes takes no memory. It goes with the chat. A cluster's chats have theirs there too. |
| The default command | `purlis serve`, run under an init that reaps processes (`tini`, `dumb-init`, `catatonit` or `docker-init`) as PID 1: `ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/purlis"]` and `CMD ["serve"]`. It prints `ready` within a minute. A Docker pool runs it as `purlis serve --suspends-unlinked`, so a runner left a day without a link from its desktop stops itself, keeping its home (#2051); a pool with its own time (`suspendAfter`, #3471) runs it as `purlis serve --suspends-unlinked=<duration>`, such as `=12h`, which only a purlis since #3471 takes. A Docker pool runs `/usr/local/bin/purlis` itself, whatever the image's entrypoint (`--entrypoint /usr/local/bin/purlis`), under the runtime's own init (`--init`): the `purlis` it asks of the image before the runner is made is the one that serves (#3702). Docker brings its init with it; Podman's is `catatonit`, which a machine running rootless Podman needs installed (its `catatonit` package, or Podman's `init_path`), or a pool's runner is not made there. Its standard error is its log: purlis's own `info` lines and up, and a library's warnings, each redacted as the app's log is, kept by whatever keeps the container's log. |
| Tools | `git` and `bash` on `PATH`, and a certificate bundle at `/etc/ssl/certs/ca-certificates.crt`. Nothing more is required: `--carries gh,glab`, which `runner-image.yml` passes for purlis's own image alone, also asks that each answers `--version`. |
| No harness | No `claude`, `codex` or `opencode` on `PATH`. A runner gets exactly the harness version its profile pins (spec #2030): as a chat first starts on it, as its profile is signed in there (Sign in on the profile's line in Settings › Pools, or `purlis profile sign-in <profile> --pool <pool>` from your own terminal, each of which says so), or as the desktop asks whether it is signed in there (fetched in the background, so the question is not held up; #4007), purlis downloads that version from the harness's own release over https, checks it against the SHA-256 its vendor publishes, and keeps it in the runner's data home on its home volume (`<data>/harnesses/`, never `/tmp`), so a runner needs to reach `storage.googleapis.com` for Claude Code and `api.github.com` and `github.com` for Codex and opencode (#3446). |

### What the team keeps

The check does not read these rows. The team building the image keeps them.

| What | Why |
|---|---|
| The same version as the app | `/usr/local/bin/purlis` is the version the person's app runs. Its `--version` line ends in `(dev-release profile)` or `(release profile)`. Take the binary from purlis's image of that version, by digest. purlis never moves a pool of a team's own image to another version: when the app updates, the pool's row in the window says its runner is behind, and the team builds the image again from the new version and adds the pool again. |
| A matching C library | purlis's binary is built on Ubuntu 24.04 and needs glibc 2.39 or later. |
| An architecture purlis builds | `amd64` or `arm64`. |
| No secret | No credential, token or key is built into the image or set in its environment. What a runner chat needs comes from the person's desktop, one command at a time (spec #2041). |
| A purlis that knows the mark | On a Pool that names a GitHub App's key, the runner is made with `PURLIS_MINTING_POOL`, and the `purlis` in the image must refuse any start outside the sandbox but a shell while it is set. A `purlis` from before that does not: do not name a key on a Pool of such an image. |
| No identity in `HOME` | The image's `HOME` holds no purlis machine store with a device id, no link key and no peers file: nothing a build step got by running `purlis` in it. A new runner's home starts as a copy of the image's, and a runner mints its device id and makes its link key at its one pairing, so a home that came with any of them is refused at pairing. Nothing in the image runs a `purlis` command before `purlis serve` (an entrypoint wrapper or a health check): one that mints a device id first makes the pairing refuse too. Everything else in `HOME` is the runner's first contents, trusted as the image's binaries are (ADR 0078, amended 2026-10-18). |

### What the Linux sandbox needs

A chat on a runner runs inside purlis's Linux sandbox, exactly as a chat on the person's
machine does (#1040). The sandbox is Landlock, a seccomp filter the chat applies to itself,
and a supervisor process that is the chat's parent. It needs no extra capability, no
privileged container and no user namespace, so it works the same in Docker and in a pod. It
needs:

- a Linux kernel with Landlock version 6 or later (Linux 6.12 or later), enabled
  (`landlock` in the kernel's list of security modules);
- a container runtime whose seccomp profile allows the `landlock_create_ruleset`,
  `landlock_add_rule`, `landlock_restrict_self`, `seccomp` and `process_vm_readv` system
  calls. Docker's default profile and Kubernetes' `RuntimeDefault` allow them;
- for a chat's server to listen, `pidfd_open` and `pidfd_getfd` too: the supervisor makes a
  chat's `listen` on the chat's own socket, which it takes with them. Docker's default profile
  allows `pidfd_getfd` only with `CAP_SYS_PTRACE`, so a Docker pool makes each runner with its
  own profile, Docker's default and that one call besides, with the browser engine's calls
  (below; `crates/purlis-core/src/dockerpool/seccomp.json`). Where a runtime refuses it, no server a
  chat starts listens, and the refusal is told to the person as a blocked bind. That reaches
  further than servers: every program that listens on a socket of its own stops there too,
  unix sockets included, such as a `tmux` server, an `ssh` ControlMaster, `gpg-agent` or a
  language server. A runtime refuses it under Docker's or containerd's default profile,
  Kubernetes' `RuntimeDefault` (#3413), Yama's `ptrace_scope` 3, and for a program that is not
  dumpable. A Docker pool runner made by a purlis from before this profile still runs Docker's
  default: it is still linked, and its chats' servers listen once it is removed and added
  again.

On a kernel without it, a sandboxed chat is refused and the refusal says which version is
needed.

### What a browser on a runner needs

A runner chat's browser runs on its runner, beside it (#2050). purlis's host downloads the
pinned browser engine into its home on the first browser, checked, as on any machine, so the
engine is not in the image. To start, the engine needs:

- **its libraries and a font.** purlis's image carries them: the libraries the engine's own
  `deb.deps` lists (NSS, ATK and AT-SPI, CUPS, D-Bus, DRM, GBM, GLib, Pango, Cairo, udev, X11
  and XCB's client libraries, xkbcommon and ALSA) and `fonts-liberation`. A team's image adds
  them too, or its runners' chats get no browser, and the person is told why.
- **its own sandbox.** purlis never runs the engine without it. The sandbox makes a user, a
  process and a network namespace and changes its root, so a Docker pool makes each runner
  with a profile that allows exactly those calls besides Docker's default
  (`crates/purlis-core/src/dockerpool/seccomp.json`, ruled 2026-10-28). Only the browser engine
  may make namespaces on a runner: the runner's host starts everything else unable to. A
  pool gives that profile only to an image whose `purlis` does so, asked of the image before
  its runner is made; an image of an earlier `purlis` gets the earlier profile, and its
  runners start no browser. A team's image starts browsers on its runners once it is rebuilt on
  a purlis that does so and its pool is added again. A runner a chat ran on, or may have run
  on, without the sandbox starts no browser and is filled no login until it is made again, and
  the browsers already open on it end, their data with them; after an update, so does every
  runner its pool still keeps. A runner made by a purlis from before this profile still links;
  its browsers are refused, and the person is told to remove its pool and add it again.
- **shared memory.** A Docker pool gives each runner a `/dev/shm` a quarter of its memory: the
  engine shares its pages' memory there, and Docker's own 64 MiB is too little for a busy page.

## On a Docker pool

A Docker pool on the person's machine checks each runner container before it is paired and
before every link. One of the checks is that the container runs on a standard runtime: `runc`
or `crun`. Docker Desktop's Enhanced Container Isolation runs every container on the Sysbox
runtime instead, so while it is turned on a Docker pool refuses its runners, and the refusal
says the container does not run on a standard container runtime.

## On a cluster pool

In a pool of purlis's [cluster operator](cluster-operator.md), the runner's pod runs the image
twice: first as its `link-key` step, `purlis bridge --make-key`, with the image's own
entrypoint, before anything else in the pod, which makes the runner's link key, and then as the
runner. So the image's entrypoint is `purlis` itself, under its init, and takes the arguments
the pod gives it, as `ENTRYPOINT [..., "/usr/local/bin/purlis"]` with `CMD ["serve"]` does. The
key's private half is handed to the runner in `/run/purlis-link/`, a folder in memory the pod
mounts there, so nothing of the image may be needed at that path; its public half is written
to `/dev/termination-log`, for the operator to vouch for (#2056). That step is the one
`purlis` command a cluster pod runs before `purlis serve`: it mints no device id.

**The runner's home is on the pod's volume** (#2057). A cluster pod mounts a volume at
`/var/lib/purlis` (a kept claim's own, or a folder of the node's for a fresh one) and sets the
runner's `HOME` to `/var/lib/purlis/home`, so nothing of the image may be needed at those paths.
The first step makes that home, the first time the volume is used, as a copy of the image's own
`HOME`: its folders, files and links, as the image holds them. So the image's `HOME` is still
the runner's first contents, as on a Docker pool. On a kept claim's volume the home is left as
it is after that, and when it already keeps the runner's pairing, the step publishes the key the
runner was paired with instead of making one. Keep `XDG_CONFIG_HOME` and `PURLIS_CONFIG_HOME`
unset in the image, or under `HOME`: purlis keeps the runner's pairing in its config home, and a
config home off the volume is lost with the pod. The pod's processes are in group 10001, which
may write the volume.

## On a machine reached over SSH, without a container

A native SSH pool uses no image: purlis runs on the machine itself, as the account it is signed in
to. Whether its chats keep running while its session host starts again depends on what keeps that
host:

- **Installed as a service on Linux** (`purlis serve --install`, which is what adding the machine
  in Settings › Pools runs): the account's systemd keeps the host, and keeps what each chat needs to
  go on without it. Its chats keep running through a restart and a crash of the host, and the next
  host takes them back. A stop of the service still ends them.
- **Started by hand** (`purlis serve` in a terminal, or `purlis serve --foreground`), or kept by
  something other than systemd: nothing keeps the chats past the host, so they end with it. On
  Linux a host started by hand says so as it starts, and names `purlis serve --install` as the way
  to keep them.
- **On macOS**, launchd starts the service again but keeps nothing of its chats, so they end with
  the host there too.

## A team's own image

Start from any Linux base, add what your team's chats need, and keep the contract. Take the
`purlis` binary from purlis's image, by digest:

```dockerfile
COPY --from=ghcr.io/purlis/purlis-runner@sha256:<digest> /usr/local/bin/purlis /usr/local/bin/purlis
```

[`runner-image/team-example.Dockerfile`](../runner-image/team-example.Dockerfile) is a
complete example on Debian, with two tools of a team's own, and without `gh` or `glab`. CI builds it and checks it
against the contract on every run. That shows an image other than purlis's can keep the
contract.
