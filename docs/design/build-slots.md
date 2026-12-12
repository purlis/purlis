# Build slots: one machine-wide limit on chats' heavy builds

**A design for #9561, before any code.** Chats in different workspaces and planes each start
cargo builds with no shared limit. On 2026-12-12 the load average sat between 60 and 110 on a
12-core Mac for hours (123 as this was written). Builds ran several times slower, `git push`
timed out, dispatch calls took minutes to answer (#8558), and timing-sensitive tests failed.
Each chat now polls `uptime` before a build, a gate every workspace writes again and no other
workspace sees.

The short version: **a chat's `cargo` is a small shim that asks the session host for a lease of
cores over the chat's own hook socket, waits in a fair queue, and then runs the real cargo
under a private jobserver of that many tokens.** The lease ends when the connection closes,
and the kernel closes it when the shim exits or is killed, so a slot can never leak.

## What was tried first: one machine-wide jobserver

cargo honours a GNU make jobserver it inherits, and runs no more jobs at once than the
jobserver's tokens plus its one implicit token. It hands the same jobserver on to rustc, whose
codegen threads take tokens from it too. So the brief's first idea was a single jobserver
fifo, made once for the machine and handed to every chat's cargo. Measured in a task chat's
sandbox with cargo 1.100.1, on a workspace of six crates whose build scripts each sleep 1.5 s
and log when they start and end:

| jobserver handed to cargo                              | `-j` | most build scripts at once | tokens back after |
| ------------------------------------------------------ | ---- | -------------------------- | ----------------- |
| none                                                   | 8    | 6                          | n/a               |
| `CARGO_MAKEFLAGS=--jobserver-auth=fifo:PATH`, 1 token  | 8    | 2                          | 1 of 1            |
| the same, 2 tokens                                     | none | 3                          | 2 of 2            |
| the same, 3 tokens                                     | 2    | 4                          | 3 of 3            |
| `MAKEFLAGS=--jobserver-auth=fifo:PATH`, 1 token        | none | 2                          | 1 of 1            |
| the same fifo, 0 tokens                                | 8    | 1                          | 0 of 0            |
| 3 tokens, cargo sent SIGKILL 0.8 s in                  | none | n/a                        | **0 of 3**        |
| 3 tokens, its process group sent SIGKILL               | none | n/a                        | **0 of 3**        |
| 3 tokens, its process group sent SIGTERM               | none | n/a                        | **0 of 3**        |
| 3 tokens, its process group sent SIGINT                | none | n/a                        | **0 of 3**        |

So cargo does take an external fifo jobserver, from either variable (the GNU make 4.4
`fifo:` form), and it then ignores its own `-j`. **But every interrupted build loses every
token it held.** Even a clean Ctrl-C or SIGTERM returns nothing. A chat's Bash command is cut
off at its timeout, and the person stops chats. On a shared fifo each such stop would take
cores out of the machine for good, until purlis noticed and refilled it. It cannot notice,
because nothing tells a held token from a lost one. A machine-wide fifo is therefore a design
that fails closed, slowly, and nobody can see it happen.

What the trial does show is the half worth keeping. **Given a jobserver, cargo and rustc
together stay within its tokens, whatever `-j` the chat typed.** So purlis decides how many
cores a build may use, and hands that number to the build as a jobserver of its own.

## The design

### Where the slots live: the session host, one pool for the machine

The session host is one process per user per device (ADR 0068). It holds every project the
window opens, and each project's hook socket is the host's (#2000). The pool of build slots is
**a value in that process's memory**: one per machine, shared by every plane and workspace the
host holds. It is not on disk. Nothing is kept between launches, and no new store needs a tier
(ADR 0069). A second user on the Mac has a host and a pool of their own. That user's builds are
not counted in this pool (a declared gap).

### How a build takes a slot: a lease held by a connection

1. **The chat's `cargo` is a shim.** As a Claude Code chat starts, purlis writes a folder
   holding one file, `cargo`, which runs `<purlis> build-slot cargo -- "$@"`. `<purlis>` is the
   absolute path of the `purlis` binary that chat is handed already. The folder goes on `PATH`
   in the one file the chat's commands read first (`CLAUDE_ENV_FILE`), after a persona's tools
   folder and the ssh route, and before the inherited `PATH`. This is how purlis already hands
   persona tools (`.purlis/app/tools/<persona>/bin/`) and the compile cache
   (`sandbox/compile_cache.rs`). It is also ccache's "masquerade" folder: a standard pattern,
   not a new one. The real cargo is the next `cargo` on `PATH` after the shim's folder, found at
   each run, and rustup's proxy usually answers there. The shim runs inside the chat's sandbox
   and starts the real cargo there, so no privilege crosses. Nothing outside the sandbox runs
   anything for the chat.
2. **Light commands are never held.** The shim takes a slot only for the subcommands that
   compile or run tests: `build`, `b`, `check`, `c`, `test`, `t`, `bench`, `clippy`, `doc`,
   `d`, `rustc`, `rustdoc`, `fix`, `install`, `nextest`, `llvm-cov`, `miri`, `mutants`.
   Everything else (`fmt`, `metadata`, `tree`, `update`, `fetch`, `--version`, `locate-project`
   and the like) runs the real cargo at once. **`run` is not held**: it would hold its slot for as
   long as the program it starts keeps running, a dev server for hours. Its build runs
   unslotted, a declared gap.
3. **The lease is one line on the chat's own hook socket.** That socket is already the one
   socket the chat's sandbox may reach. `purlis` commands in the chat already report on it, with
   the chat's token, and the host already admits each line by that token and by the sending
   process running inside the chat. The shim writes `{"chat": N, "build_slot": "cargo test"}`.
   The host parks the connection as a waiter, as it parks a door's `serve` slot
   (`hookwire/serve.rs`). When a slot is free, it answers `{"granted": K}` on the same
   connection. **The lease is the open connection.** When the shim exits for any reason, its
   SIGKILL included, the kernel closes the connection, and the host reads EOF and frees the K
   cores. No sandbox grant is added, no socket and no file.
4. **The build runs under a jobserver of exactly K.** The shim makes a private jobserver with
   the `jobserver` crate (`Client::new(K - 1)`; cargo's implicit token makes K). It hands it to
   the real cargo with `configure_make`, which names it in `CARGO_MAKEFLAGS` and `MAKEFLAGS`.
   That jobserver lives and dies with this one build, so a token cargo loses when it is killed
   is lost from nothing but that build's own jobserver. The shim also sets
   `RUST_TEST_THREADS=K` and `NEXTEST_TEST_THREADS=K` where the chat has not set them, because
   test binaries take their thread count from the core count and never ask a jobserver. Then
   it waits for cargo and exits with cargo's status. The shim stays cargo's parent, and keeps
   the connection close-on-exec, so no daemon a build starts (an sccache server) inherits the
   lease.
5. **A build inside a held build passes straight through.** The shim sets
   `PURLIS_BUILD_SLOT=held` for its child. A nested `cargo` (a test that runs cargo, a build
   script) sees it and runs at once, under the parent's jobserver, which it inherits. Without
   this, a parent holding the last slot while its child waits for one would deadlock.

The shim is `purlis build-slot <program> -- <args>`, so a chat may also put any heavy command
under a slot by hand: `purlis build-slot make -- -j8`.

### How many: N from the core count

- **T, the machine's cores**, is `std::thread::available_parallelism()` as the host reads it
  (12 on this Mac).
- **A lease's width** is set once, as it is granted: `K = min(free, ceil(T / 2))`, and at least
  2 where T ≥ 2. A build alone on the machine gets half its cores, so two builds at once never
  wait on each other, and a third waits for one of them. With 12 cores that is 6 + 6.
  Builds that come while cores are partly taken get what is free, down to 2.
- **A waiter is granted when at least `min(2, T)` cores are free.**
- **The total held never exceeds T.** Each build runs at most K jobs (cargo's implicit token
  included), so the load from chats' slotted builds stays near T. Linkers and the occasional
  rustc thread that takes no token cross it briefly.
- **The person may lower T for this machine**, in Settings (the machine store, never a
  committed file), and never raise it above the core count. An administrator's policy may set
  a ceiling, as `dispatch` already does in `sandbox/policy::MACHINE_FILE`.

Widths are fixed for a build's life. Growing and shrinking a running build's jobserver is
possible, because the shim holds its write end and could hand tokens in and read idle ones
back, but it costs polling and a second protocol. That is left for later, and only if fixed
widths measurably idle the machine.

### Who goes next: fair across chats

The queue is per chat, not a single line, so one chat's ten queued builds never hold up
another chat's first. When cores free up, the host grants the oldest waiter of **the chat that
holds the fewest cores**, and among equals the chat that has waited longest. A chat may have at
most 8 waiters parked. A ninth is answered `{"refused": "too many builds waiting"}`, and that
build runs at once and unslotted (see "Fails open" below). This bounds what one chat can park
on the host.

### What the chat sees

The shim writes its state to stderr, where the chat's Bash output shows it:

```
purlis: waiting for a build slot: 2nd in line; 12 of 12 cores held by 2 builds (smart-ide › steward, ops › task 4)
purlis: build slot taken after 1m 40s: 6 cores
```

It writes a new line only when its place changes. The host answers each change on the parked
connection (`{"place": 2, "held": 12, "of": 12, "holders": [...]}`), so the shim never polls.
Holders are named the way the window names a chat, by workspace and title, and only for the
person's own chats on this machine.

**A quiet-task notice says why.** A dispatched task whose chat has a waiter parked is "waiting
for a build slot (2nd in line)", not quiet: the host knows the waiter's chat, and the quiet
check (`dispatched.rs`) asks the pool before it calls a task quiet.

### What the window shows

The status bar has a **Builds** item, `2 of 2 · 3 waiting`, present only while a slot is held
or waited for. It opens a popover built from the existing families (ADR 0104): a list of the
holders, then the waiters in their order. Each row shows:

- the chat, as its chip, with its workspace and project;
- what it runs (`cargo test`, the subcommand alone, never its arguments);
- its cores;
- how long it has held or waited.

A row links to its chat. **Stop** on a holder stops that chat's command as the chat's own stop
does, and the build's exit frees the slot. This needs a story, and Chromium baselines before it
lands. A Settings › Machine row holds T and its override.

### Fails open

purlis must never make a chat unable to build. Every failure lets the build run, unslotted,
with one stderr line saying so:

| what fails                                                         | what the shim does                                                                                |
| ------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------- |
| no hook socket in the chat's environment, or it does not connect   | runs at once: "no build slots here: building now"                                                |
| the host does not know the line (an older host)                    | runs at once                                                                                      |
| the host refuses it (too many waiting)                             | runs at once, saying why                                                                          |
| the host closes the connection while the shim waits (it quit)      | runs at once                                                                                      |
| the host goes away while the build runs                            | nothing: the build goes on                                                                        |
| the host restarts                                                  | the new pool does not count builds already running, so chats briefly use more than T, until those end |
| the private jobserver cannot be made                               | runs the real cargo under the lease with `CARGO_BUILD_JOBS=K`, which a `-j` on the line overrides |
| no real `cargo` after the shim's folder                            | exits 127 with "cargo: command not found", as a shell would                                       |

A held lease is never revoked. A hung test holds its slot until it is stopped, and the
window's Builds list shows the hold and its duration, with Stop beside it. Revoking a lease
could not stop the build, only stop counting it, which brings back the overload. So a lease
held longer than an hour is listed as "held 1h 12m" in warning colour, and nothing more.

### What slots are not

**Build slots are cooperative, not a boundary.** A chat can call cargo by its absolute path, set
`PURLIS_BUILD_SLOT=held`, or run a busy loop that never builds at all. Each of these escapes the
slots and loads the machine, and a chat could do all of them today. Slots exist to keep honest
builds from piling on, not to contain a chat. Containing CPU is a different tool
(`taskpolicy`, cgroups), out of this issue's scope. What the design does hold:

- **No chat takes a slot in another chat's name.** Each line is admitted by the chat's token
  and its process, as every hook line is.
- **No chat can starve another for longer than its own builds run.** Fairness is per chat, and
  a lease ends when the chat's process does.
- **No chat parks more than 8 waiters** on the host.
- **No chat learns more about other chats than the window shows its person.** Holders are named
  by workspace and chat title only. It never sees their arguments, folders or output.

## Other declared heavy builders

`[sandbox] build-slots = ["cargo", "make", "xcodebuild"]` in the project's `charter.toml`
names the programs whose chats get a shim. The default is `["cargo"]`. Only cargo has a
subcommand list (above). Any other named program holds a slot for its whole run, and is handed
the private jobserver in `MAKEFLAGS`. GNU make 4.4 and later, ninja 1.13 and later, and cc's
parallel builds honour it. macOS's own make 3.81 does not, and runs at its own `-j`, a declared
gap. Adding the key is a `docs/plane-format.md` change made first, with its tier (Plane:
committed).

## Where purlis can do this

A Claude Code chat, on macOS or Linux, whose start writes `CLAUDE_ENV_FILE`. Other harnesses
(Codex, OpenCode) and the floor get no shim until each has a way to front `PATH` for its
commands. They can still run `purlis build-slot` by hand. The person's own terminal is never
slotted.

## Size, and what ships first

| part                                                                                     | estimate |
| ---------------------------------------------------------------------------------------- | -------- |
| `purlis-core` `buildslots`: the pool, widths, per-chat fairness, places (pure, unit tests) | ½ day    |
| the hook line, parked waiters and EOF release in the session host                        | 1 day    |
| `purlis build-slot`: subcommand list, private jobserver, nesting, fail-open, stderr lines | ½ day    |
| the shim folder and `PATH` in a Claude Code chat's start, and its plane-format row       | ½ day    |
| window: Builds status item and popover, story, Settings row                              | 1 day    |
| quiet-task notice                                                                         | ¼ day    |
| `[sandbox] build-slots` for other programs                                               | ¼ day    |

That is about **4 days**. The hook-socket tests bind a socket, which a task chat's sandbox
denies, so they are read only in CI, at about an hour a round. This is over the 2-day line the
brief set, so this pull request carries the design alone. A natural split for the follow-ups:

1. **Core and shim** (rows 1 to 4): the limit itself, with its stderr lines. This fixes the
   overload, and is the half that matters.
2. **Window and notice** (rows 5 and 6).
3. **Other builders** (row 7).
