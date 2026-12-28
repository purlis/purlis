# Security

## Reporting a vulnerability

Please report a vulnerability privately, through GitHub's
[private vulnerability reporting](https://github.com/purlis/purlis/security/advisories/new),
and not in a public issue.

## Checking that a download is a real purlis build

Every build file a release publishes (the `.dmg`, `.app.zip`, `.deb`, AppImage, the
updater archives with their `.sig` files, and the SBOMs), on the stable channel and the `dev` prerelease
alike, carries a signed [SLSA build provenance](https://slsa.dev/spec/v1.0/provenance)
attestation. It says the file came out of this repository's `release.yml`, attested by a
GitHub-hosted runner, and names the commit the workflow ran at. A stable release is built on a
GitHub-hosted runner; a dev build's macOS files may be built on the operator's own Mac, which the
attestation does not say (`docs/updating.md`, "Building macOS on a self-hosted Mac"). With the [GitHub CLI](https://cli.github.com/)
installed, for a stable release tagged `<tag>`:

```sh
gh attestation verify purlis-macos-arm64.dmg \
  --repo purlis/purlis \
  --signer-workflow purlis/purlis/.github/workflows/release.yml \
  --source-ref refs/tags/<tag> \
  --deny-self-hosted-runners
```

For a `dev` build, leave out `--source-ref`, or give `refs/heads/main`. A pass prints the
workflow and the commit. A file that was changed after it was built, or built anywhere else,
fails.

- **The update manifests are attested too.** `dev.json` and `dev-weekly.json` on the `dev`
  prerelease, and `latest.json` and `latest-weekly.json` on a stable release, carry the same
  SLSA provenance as the builds. The release also publishes the attestations as
  `purlis.intoto.jsonl`. Check a manifest the same way as a build, for example
  `gh attestation verify dev.json --repo purlis/purlis --signer-workflow
  purlis/purlis/.github/workflows/release.yml`. The installed app does not depend on this: it
  checks each build's own minisign signature, made by the operator's key, before it installs
  anything
  ([ADR 0042](docs/adr/0042-charter-updates-itself-and-nothing-it-cannot-verify-reaches-it.md)).
  Provenance answers a different question: which build made this file. A stable release made
  before the manifests were attested has none for its manifest.
- **A dev build names the workflow's commit.** A dev build runs after `ci` passes on `main`, so
  the commit in its attestation is `main`'s head when that run started. The commit it was built
  from is in the `dev` release's notes. The two differ only when something merged in between.
- **A build started by hand is not attested.** It is published nowhere.
- **Releases made before provenance was added have none.**

## What a release is made of: the SBOM, and `cargo audit bin`

Each release carries a [CycloneDX](https://cyclonedx.org/) SBOM for each platform:
`purlis-macos-arm64.cdx.json` and `purlis-linux-x86_64.cdx.json`. What it lists, exactly:

- **The Rust crates of the three purlis binaries**: the app, the `purlis` command beside it
  and the built-in `persona-statistics` extension. They are read out of the built binaries
  themselves (see `cargo auditable` below): on macOS from the `.app`, on Linux from the `.deb`.
  The AppImage carries the same three binaries, but it also bundles system libraries
  (WebKitGTK and what it needs), and the SBOM does not list those. Nor does it list the macOS
  system frameworks the app links.
- **The web front end's npm packages**, from `app/package-lock.json`, production packages
  only. The front end is compiled into the app, so these are the packages it was built from,
  not ones found in the download.

Like every build file, the SBOM carries provenance, so check it with `gh attestation verify`
first. Then list what it names:

```sh
jq -r '.components[] | "\(.purl // .name)"' purlis-macos-arm64.cdx.json
```

Any scanner that reads CycloneDX can check it against advisories, for example
`grype sbom:purlis-macos-arm64.cdx.json`.

**Every Rust binary purlis ships carries its own dependency list.** The app, the `purlis`
command beside it and the built-in extensions are built with
[`cargo auditable`](https://github.com/rust-secure-code/cargo-auditable), which puts the exact
crates and versions each one was compiled from into the binary. It is the first third-party
compiled tool in the release job that holds the signing keys, so it is pinned to one exact
version and built from its own lockfile (`cargo install --locked --version`). `cargo install`
cannot pin a checksum for the crate it installs; crates.io never replaces a published
version, and Cargo checks every crate it downloads against the index. So you can check an installed
copy against the [RustSec](https://rustsec.org/) advisory database with no SBOM at hand:

```sh
cargo install cargo-audit --locked
# macOS
cargo audit bin /Applications/purlis.app/Contents/MacOS/* \
  /Applications/purlis.app/Contents/Resources/extensions/persona-statistics/bin/persona-statistics
# Linux (.deb)
cargo audit bin /usr/bin/purlis /usr/bin/charter* \
  /usr/lib/purlis/extensions/persona-statistics/bin/persona-statistics
```

Builds published before this change carry neither.

## The repository's supply-chain score

The [OpenSSF Scorecard](https://scorecard.dev/) grades this repository once a week
(`.github/workflows/scorecard.yml`): pinned actions, token permissions, branch protection and
the rest. It reports and never gates a change. Its findings go to the repository's code
scanning, where maintainers read them. They are not yet published to the public Scorecard API.

## What purlis's chat sandbox is, and what it is not

A plane can put every chat purlis starts in a sandbox ([ADR 0067](docs/adr/0067-a-chat-runs-in-a-sandbox-charter-compiles-for-its-harness.md)):
`[sandbox]` with `mode = "on"` in its `charter.toml` ([the plane format](docs/plane-format.md)).
A project that has not turned it on runs its chats at **the floor** (#2071): each reaches every
host through its own proxy and writes every folder but what the floor holds. A new project purlis
makes starts at the floor too; the full sandbox is chosen at setup or in Settings. The floor
holds the same five classes below; the names a later program runs at every depth and in either
case, the person's own among them (git's and ssh's config, launch
agents, shell startup files, each harness's and editor's user settings); the folders a person
runs programs from (the `PATH`, the packages its links lead to, Homebrew's prefix, npm's global
packages, the person's Python site folders), which a block's Allow can lift for that chat; every
project's purlis state folder and manifests, wherever they are; and for Codex and opencode, no program started outside it (Apple Events, Launch Services, launchd
jobs, cron, at), no local socket but its hook's and what a person allowed, and no port of this
machine but its proxy's. It does not hold what a chat may read outside those classes, what a
program it runs does with the network, or code a later program loads from a place it does not
name. Where the floor cannot be applied (Codex and opencode off macOS, no sandbox backend),
the chat starts with no sandbox and says so on its tab. Every chat's tab shows its level. At
every level, the vault files of every project are unreadable.

**What it covers.** Chats that purlis starts, on a harness purlis compiles the policy for.
Today those are Claude Code, through its own sandbox, and opencode and Codex on macOS.
purlis runs the whole of opencode and of Codex inside a profile it writes, and the harness's
traffic leaves through a proxy purlis runs on the loopback interface for that chat. opencode
has no sandbox of its own. Codex's own sandbox stays off inside purlis's: macOS applies one
sandbox to a process, so Codex's cannot be applied inside purlis's, and purlis's holds every
class for Codex and for every command it runs (measured, #1123). A sandboxed chat reaches only the hosts of the plane's egress
presets. It is always denied five classes: a vault's storage, purlis's integrity state, the
powers that belong to a person, on a runner the runner's own internals, and writing what a
program run later outside the sandbox loads, such as git's config and hooks, shell startup
files and each harness's and editor's project config. A chat that
cannot be given all of this does not start. Nor does a chat whose folder, or a folder between
it and the plane, is a link. Nor does a chat whose program is a relative path, or lies anywhere a
sandboxed chat may write (the plane, the chat's folders, the system temp folders), as written
or after its links, or whose command names a file in such a place, such as a script handed to
an interpreter. Nor does a Claude Code profile whose program does not answer as Claude
Code: a harness's own sandbox binds only that harness. purlis asks a program that question
inside a profile of its own, which lets it write nothing but its own temp folder and reach no
network, on macOS. That answer is the program's own, so it
catches a profile that is not Claude Code by mistake, not one written to pass; the person's
approval of the profile is what vouches for the program. The same approval is what catches a
path no word spells, in any encoding: inline code or inline config that builds the path of a
script in the plane, and a program that, by its own logic, reads and runs a file a chat can
write without being handed it. The check of a command's words is a lint that catches mistakes,
not a boundary. For opencode and Codex, the boundary is purlis's own wrap around the whole
harness. Claude Code is not inside purlis's wrap: its own sandbox cannot be applied inside one,
so for a Claude Code chat the boundary is Claude Code's own sandbox, which binds the commands it
runs and not the harness itself, and the person's approval of the profile (#1150). A plane can
turn the sandbox on, but never off.

**There are two opt-outs, one chat's and your level's (below), and both are recorded.** A
person can start one chat without the sandbox from the window's new-chat picker: no CLI word or
file does that for one chat, and it is for a new chat only. A relaunched or resumed chat does not inherit
it: it starts sandboxed, or not at all where the sandbox cannot be applied (a Codex or
opencode chat on Linux, a refused program). Continuing an opted-out chat's conversation without the sandbox is not
offered yet (#1098). That chat's tab says
it runs without the sandbox. purlis records the start in its event log on this machine
(`trust.sandbox.off`), with the reason the person typed, and records the sandbox coming back
on (`trust.sandbox.on`). purlis also counts on this machine how many new chats started without
it, and never sends that count anywhere.

**Your level can be off, for a project or a persona, and that is recorded too**
([ADR 0096](docs/adr/0096-your-sandbox-level-is-yours-and-is-kept-on-this-machine.md)). A
level is a person's, never a project's: each person sets their own level for their chats in a
project, `on` (the full sandbox), `floor` or `off` (no sandbox), in Settings › Project ›
Sandbox › Your level, and optionally per persona (`[sandbox.personas]`), over the project's.
It is kept in this machine's `purlis.local.toml`, never in a committed file, and a
`purlis.local.toml` git would carry turns nobody's sandbox down. A chat can write that file,
so its word alone never turns a sandbox down: a level counts as far as you confirmed it, in a
record in your config home that no sandboxed chat writes, and a lower level the file alone says
waits for **Confirm** while chats start at what you confirmed, or the floor. A confirmed `off`
starts the chat as "Start without the sandbox" does: every class lifted, audited as the
person's (`trust.sandbox.off`, `by: your-level`) and counted as an opt-out. Its pane head and
its row say *no sandbox — your setting*. The audit names how the start was made (`made`: local-ui, resume,
relaunch, dispatch or handoff) and its actor. A start another chat asks for (a dispatch or a
handoff) runs at the stricter of its own level and the strictest level across the chain of
chats that asked, and one whose chain cannot be named whole never takes `off`. An
administrator's policy that forbids the opt-out, or the project's `[sandbox] policy = "never"`,
holds every level at the full sandbox. Before you turn it off, the same page moves the
project's plain-file vaults this machine registers into the system keychain, since with no
sandbox a chat can read any file on disk. A chat that is already unsandboxed runs as the person
and can write the record too: nothing here holds against a chat at `off`, which is what `off`
means.

**What it does not cover.**

- **Agents purlis did not start.** For those, purlis can export each harness's managed
  settings. It does not enforce them.
- **purlis itself.** purlis reads and writes files in a chat's directory by name. Until the
  `openat` rewrite of purlis's core and its external review land
  ([ADR 0028](docs/adr/0028-containment-checks-a-path-and-does-not-hold-it.md)), a sandboxed
  chat that races purlis's own file access may get purlis to do what the chat cannot. So the
  sandbox is a boundary between a chat and the machine, not between a chat and purlis.
- **Windows.** purlis has no sandbox backend on Windows yet (#565), so every chat there
  starts without the sandbox. Its pane head and its row say so, and the start is recorded with purlis, not the
  person, as the one who started it unsandboxed.
- **opencode and Codex on Linux.** purlis cannot wrap opencode or Codex on Linux yet (#1040),
  so a plane with the sandbox on does not start their chats there.
- **What opencode keeps for itself.** A wrapped opencode chat can also write what an opencode
  turn writes: its sessions database, log and storage. Its state is kept in the chat's own
  temp directory, never in opencode's. opencode's
  config, its cache and parts of its data directory hold code or settings a later opencode
  loads: its credentials file and its snapshot repositories. So none of those is writable,
  except the one config file a first run writes, and a sandboxed opencode chat makes no
  snapshots (#1075).
- **opencode's hook reports.** A wrapped opencode chat's hooks run inside the sandbox, so what
  they report is the chat's own claim, never proof that a hook ran (#1069). A report the app
  does not take is shown in the chat's window rather than kept for later.
- **What Codex keeps for itself.** A sandboxed Codex chat runs on a profile purlis made for
  sandboxed chats only, and keeps its Codex state in that profile's folder, which purlis keeps
  outside every project. No other chat runs on that profile, and a sandboxed Codex chat runs on
  no other, so nothing it writes in Codex's own state reaches a conversation you resume outside
  the sandbox. The profile is signed in once through Codex's own sign-in, in its folder, and
  purlis never copies a sign-in into it. A sandboxed Codex chat neither reads nor writes your own
  Codex home, another profile's folder, or the home a project's sandboxed chats had before; that
  home's conversations are brought to the profile once, and never its sign-in. What a chat writes
  in its own folder is another matter: a project file such as an instruction file (`AGENTS.md`,
  a skills folder) is read by any later Codex started in that folder, unsandboxed too, as it is
  for every harness. In the profile's folder, a chat can write what a Codex turn writes: the
  threads' state, sessions, history, shell snapshots (which Codex runs before a conversation's
  commands), its memories, goals and queue (which every conversation shares, a resume hands the
  model, and Codex's own screen does not start without writing), locks, log, installation id and
  a refreshed sign-in. So one sandboxed Codex chat can influence what a later sandboxed Codex
  chat on the same profile loads, inside the sandbox, but never an unsandboxed run's Codex state.
  It cannot write Codex's config, skills, plugins or helpers, which a later Codex loads. purlis
  writes the profile's config itself: it marks each chat's folder untrusted, so Codex loads no
  project-local config, hooks or exec policies there, and it trusts exactly the hooks purlis
  arms, so those run and nothing else does. Codex checks certificates against the system's
  authorities, never ones a person added to the keychain.
- **A directory moved into place, for Claude Code.** Claude Code's own sandbox keeps a chat
  from writing a clone's git config and hooks, but cannot keep it from moving a whole `.git`
  into place (#1065). purlis's wrap holds this for opencode and Codex. When a sandboxed chat's
  turn ends, purlis also looks through the folders it may write, and the Inbox names the chat and
  any new file that a later program loads. That look tells and changes nothing, within the bounds
  ADR 0067 §5, amended 2026-11-05, states, and says when it was incomplete.
- **Claude Code on Linux.** Claude Code's sandbox there keeps a plain path and not a rule for any
  depth. So purlis names what a later program loads in each folder a chat may write, by path, and
  those are refused. Below those folders nothing is refused by name: the look above tells what
  arrives there, and what changes in a name that was already there. Names inside `.git` that aren't
  there as the chat starts, and a home's folders a project doesn't have, are told and not refused
  too.
- **Temp directories.** A wrapped opencode or Codex chat gets a temp directory of its own, under
  `TMPDIR`, `TMP` and `TEMP`, and `xcrun`'s cache and clang's module cache go there too. Some
  macOS tools read no variable and ask the system for its per-user temp folder, which no
  sandboxed chat may write: `mktemp` without a path and Foundation's `NSTemporaryDirectory`
  (Swift and Objective-C programs) are refused there in every sandboxed chat, and in a Claude
  Code chat so are `xcrun`'s cache and clang's module cache, so Swift and clang builds fail
  there (#1416). In a Claude Code chat, such a block's notice names the folder, and for the
  per-user folders the way round them, writing under the chat's own `$TMPDIR` (#1120). Wrapped
  chats show no block notices yet (#1353).
- **Package caches, with the toolchains preset.** While a project's `toolchains` preset is on,
  its sandboxed chats download into package caches of the project's own, which purlis keeps
  under its data home and points cargo, npm, pip, Go, Gradle, yarn and pnpm at. Your own caches
  are never written: a cached package is code a later build runs, often without checking it
  again, so a chat that could write your caches could change what your own builds run. A chat
  can still change what a later sandboxed chat of the same project builds, never what an
  unsandboxed build runs. Crates and npm packages ship editor and shell settings (`.vscode`,
  `.envrc`), so on Linux a chat writes those names where cargo unpacks crates, where mise unpacks
  the tools your project declares, in npm's cache there and in a `node_modules`, and moves nothing
  between those and the rest of your project; opening an unpacked crate or package in an editor, or
  a link to one, trusts what a chat could have written. What git runs from, and mise's config, stay refused in a
  `node_modules`. The Inbox names such a link when the chat's turn ends, for a chat on a runner or a
  machine you reach over SSH too, once its link is up. That machine takes the look itself, so one
  that runs a purlis from before this was added names nothing until it is updated. The Inbox says
  that a check is incomplete where a look could not be taken in full or its result did not reach
  your desktop. The project's cargo home is seeded with where your crates come from
  (registries and source replacements), never your tokens or credential providers, so a
  private registry that needs a login is not reached from a sandboxed chat. The cost is disk,
  and a first download in each project. The tools mise installs are kept apart by persona too, so a
  chat runs none that a chat of another persona could have changed, and each install uses package
  caches of its persona's own. What an install reads in the project itself, such as an `.npmrc`, is
  not kept apart.
- **The certificate check is on unless a project turns it off.** Go programs such as `gh` verify
  a certificate on macOS by asking the system's certificate service (`trustd`), so every
  sandboxed chat may ask it, on every harness, with nothing for anyone to allow (the operator's
  ruling of 2026-10-13, amending ADR 0093). The known residual, kept by that decision: the
  service makes its own requests, for revocation and for the certificates a certificate names,
  and those do not pass the egress proxy. A chat cannot choose what they carry or read their
  answers, but it can cause them, to an address named in a certificate that a host it reaches
  presents. A project closes it with
  `certificate-checks = false` under `[sandbox]`, and an administrator's
  `sandbox.socket-grants: false` closes it on that machine whatever the project says; `gh` and
  other Go tools in a sandboxed chat then fail to verify TLS, and the chat's Notice says who
  turned the check off.
- **An embedded bare repository.** A chat can write a directory that git takes for a bare
  repository, and a git run *inside* it later reads its config. No protected name is in it,
  so the sandbox cannot tell it apart. Setting git's `safe.bareRepository = explicit` closes
  this, purlis's own git calls set it, and `purlis doctor`'s `git bare repos` row warns while
  your git does not (#1100).
- **What a person does inside a chat.** A harness's own screen can offer the person at it a
  way to widen its own sandbox. In a sandboxed project that cannot widen purlis's: Codex runs
  inside purlis's sandbox with its own turned off, so its `/permissions` picker, full access
  included, changes nothing purlis holds (#1123). Whether Claude Code's own controls (its
  permission modes and its sandbox switch) can loosen the sandbox purlis hands it is not
  measured yet (#765). Until it is, treat a choice made there as one purlis neither sees nor
  records.
- **The `PreToolUse` guard.** It is a guard against mistakes, not against an attacker with
  shell access as your user. The sandbox is what enforces. The guard explains a refusal.
