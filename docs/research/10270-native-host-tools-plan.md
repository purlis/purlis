# Plan for #10270: project tools on a native host via mise

**A working note. Remove it before the pull request is ready.** Design only: no code is written and
nothing here has been compiled or run.

## Where the work stands (2026-12-25)

- The branch holds this note and nothing else.
- **Waiting on the person:** whether mise's documentation may be fetched (auto mode refused it, and
  no other route is to be tried), and whether docker-3 moves to the dev-lane image. This runner has
  no Rust, Node, C compiler, Python or Docker, so no test can be seen to fail here.
- #10394 (#10267) touches `hoststart.rs`, `sandbox.rs`, `driver/ssh_host.rs` and the conformance
  suite. Bring main in once it merges.

## Settled with the chat that asked

1. Test seams: (a) `sandbox::caches`, (b) `hoststart::compose`, (c) the conformance suite on the SSH
   driver, which runs only in CI.
2. `nodejs.org` is **not** added to the "Package registries" preset. The person is asked live, as for
   any new host. Widening the preset is an open question in the pull request's body.
3. A host without mise: purlis says so, and the chat uses the host's own tools. A pinned,
   checksummed mise that purlis installs is a follow-up ticket.
4. No session protocol bump without asking first. None looks needed.

## What the code already gives

- `caches::TOOLS` points each toolchain at a folder in `<data>/cache-homes/<project key>/`. purlis
  makes and pins those folders, only that project's sandboxed chats write them, and they are outside
  the installed version, so an update keeps them.
- `Applied::line` adds the cache home's variables to a chat's environment.
- `Machine::is_a_runner` tells a runner from a person's own machine.
- `tools::first_on_path` puts one folder first on `PATH`, for a persona's shims.
- `compile_cache` is the precedent for a program found on the host: its real file, outside every
  folder a chat writes, and not writable by another account.
- `codelink::moving::runs_here` already lists `mise.toml`, `.mise.toml` and `.tool-versions`.

## Proposed design

- **New file `sandbox/project_tools.rs`** decides whether the chat's repo declares tools, finds the
  host's mise by the `compile_cache` rules, and answers the variables and the `PATH` entry. The hooks
  in `caches.rs`, `sandbox.rs` and `hoststart.rs` stay small.
- **A `mise` tree in the project's cache home** holds its data, cache and state. It is given only to
  a chat on a runner whose project declares tools.
- **The install runs inside the chat's own sandbox**, never in the host's process, so the chat's
  egress proxy judges every download and a refused host raises the usual notice. A `mise.toml` is
  code from the repo, which is why nothing of it may be read by mise outside the sandbox.
- **No declaration:** nothing changes, and the host's own tools are used.

## mise claims NOT checked against its docs

Each needs its documentation page read before code relies on it:

- [ ] The variables that move its data, cache, state and config folders.
- [ ] Whether shims install a missing tool on first use, or an install must run first.
- [ ] How a project file is trusted without a prompt, and what an untrusted one still runs.
- [ ] Whether `.tool-versions` needs trust too, and which file wins where both are there.
- [ ] Whether two installs of one tool at once are safe (locks).
- [ ] Which hosts it contacts besides the tool's own (version lists, attestations), and how to turn
      those off.
- [ ] Which hosts a Node install contacts, and how it verifies the download.
- [ ] Whether it honours `HTTPS_PROXY` and the chat's certificate settings.
- [ ] The oldest version with everything used here.

## Open design questions

- **The floor.** On Linux a chat at the floor is given no cache home (#10320), so it would get no
  project tools. Proposed: say so, and use the host's own.
- **The preset.** The cache home exists only with "Package registries" on. With it off: as above.
- **Which folder's declaration counts:** the chat's own folder and those above it, up to the
  repository's root. Never above the project.
- **Later-code names.** The wrap holds names such as `.vscode` in the cache home, so a tool archive
  that ships one may fail to unpack, as cargo's did. Test this before copying `CARGO_UNPACKED`.
- **Where "no mise here" is said:** reuse an existing notice if one fits, so no protocol change is
  needed.

## Slices, one failing test each

1. (a) A project that declares tools has a mise folder in its cache home, and one that does not has
   none.
2. (a) The same folder is given by two versions of purlis for one project.
3. (b) A composed chat on a runner is pointed at that folder, with its tools before the host's.
4. (b) A project with no declaration composes the same launch as before.
5. (b) A host with no mise composes a chat on the host's own tools, and says so.
6. (b) A mise a chat could have written is not used.
7. (c) A declared Node version, unlike the host's, is the one the chat runs.
8. (c) A second chat reuses it without a download.
9. (c) An install that needs a host the policy does not allow is refused, and the notice names it.

The fixture for 7 to 9 needs a pinned mise in `tests/ssh-runner/systemd.Dockerfile`, which #10394
also edits. If `ci.yml` has to change too, purlis asks the person at the push: pass on that Ask's
number and exact words.

## Before the pull request is ready

- An ADR 0067 or 0078 amendment, the `cache-homes` row in `docs/plane-format.md`, a `CONTEXT.md`
  term if one is needed, and `changes/<slug>.md`.
- Clippy with `-D warnings`, the full suite, then an independent code review.
- Remove this note.
