# Build slots: one machine-wide limit on chats' heavy builds

**A design for #9561, before any code.** Chats in different workspaces and planes each start
cargo builds with no shared limit. On 2026-12-12 the load average on a 12-core Mac sat between
60 and 110 for hours, and it was 123 as this was written. Builds ran several times slower,
`git push` timed out, dispatch calls took minutes to answer (#8558), and timing-sensitive tests
failed. Each chat now polls `uptime` before it builds, a gate every workspace writes again and
no other workspace sees.

**In short:**

- A chat's `cargo` is a small shim. It asks the session host for a build slot over the chat's
  own hook socket and waits its turn.
- Once granted, it runs the real cargo under a jobserver of the slot's width.
- The slot is the open connection. The kernel closes it when the shim exits or is killed, so a
  slot cannot leak.

## Why not one jobserver for the whole machine

cargo honours a GNU make jobserver it inherits. It then runs no more jobs at once than the
jobserver's tokens plus its own implicit one, whatever `-j` says. So the first idea was a single
jobserver fifo for the machine, handed to every chat's cargo.

It was measured in a task chat's sandbox with cargo 1.100.1. The test workspace had six crates
whose build scripts each sleep 1.5 s and log their start and end. The fifo was handed as
`CARGO_MAKEFLAGS=-jN --jobserver-auth=fifo:PATH`, the GNU make 4.4 form; `MAKEFLAGS` behaved the
same.

| run                                                         | most build scripts at once | tokens back |
| ----------------------------------------------------------- | -------------------------- | ----------- |
| no jobserver, `-j 8`                                        | 6                          | n/a         |
| fifo with 1 token, `-j 8`                                   | 2                          | 1 of 1      |
| fifo with 3 tokens, `-j 2`                                  | 4                          | 3 of 3      |
| fifo with 3 tokens, cargo sent SIGKILL 0.8 s in             | n/a                        | **0 of 3**  |
| the same, its process group sent SIGTERM, or SIGINT         | n/a                        | **0 of 3**  |

cargo takes an external fifo jobserver and ignores its own `-j` under it. **But every
interrupted build loses every token it held**, even after a clean Ctrl-C. Chats' commands are cut
off at their timeouts all the time. A shared fifo would lose cores with each one, and nothing
can tell a lost token from a held one. So purlis keeps the jobserver, but only as a private one
per build, and counts slots somewhere the kernel cleans up.

**Why not lock files** (N files under `flock`, released by the kernel, with no host involved):

- Every chat's sandbox would need a new machine-wide folder it can open.
- Any chat could hold or delete the locks. #9518 has just moved a lock out of chats' reach for
  this reason.
- They give no queue, no place in it and no list of holders, which issue items 3 and 4 ask for.

## The design

### The pool: in the session host's memory

The session host is one process per user per device (ADR 0068). It holds every project the
window opens, and each project's hook socket is the host's (#2000). The pool is a value in that
process's memory, shared by every plane and workspace the host holds. It is never written to
disk, so it is no new store (ADR 0069).

### Slots: N from the core count

- **T** is `std::thread::available_parallelism()`, 12 on this Mac.
- **N slots of K cores**: `N = max(1, T / 4)` and `K = T / N`, which gives 3 slots of 4 on 12
  cores.
- Smaller slots keep a long, mostly serial test run from idling half the machine while others
  queue.
- **On Linux, T is no more than the memory holds** (#10429): one compiler for each 2 GiB the
  machine has, or its container may use where that is less. A runner of 11 CPUs and 44 GB keeps 2
  slots of 5. A cluster's runner of 4 GiB on a 64-core node has 1 slot of 2, not 16 of 4.
- No override and no setting in this design. Add one if a machine needs it.

### Taking a slot

1. **The chat's `cargo` is a shim**, a one-line script:
   `exec <purlis> build-slot cargo -- "$@"`.
   - It is written as a chat starts into a folder under `.purlis/app/`, beside the persona tool
     shims (`.purlis/app/tools/<persona>/bin/`), in a folder no chat may write.
   - `<purlis>` is the absolute path of the `purlis` binary. It is judged as
     `compile_cache::resolved` judges sccache: it must lie outside every folder the chat may
     write, and neither it nor its folder may be writable by anyone but its owner.
   - The folder goes first on `PATH` in the file Claude Code reads before each of the chat's
     commands (`CLAUDE_ENV_FILE`). **It goes there only inside the chat's sandbox.** Claude Code
     reads that file before a `!` command the person runs too, outside the sandbox. So, as the
     compile cache does (#7935), the file first tries to touch the shim itself
     (`touch -c -r <shim> <shim>`, which changes nothing). Only the sandbox refuses that with
     "Operation not permitted". Any other answer, a missing shim included, means "outside", and
     the folder is not added. The person's own builds are never slotted.
   - The shim is never on the `PATH` of a program purlis runs for the chat outside its sandbox
     (`purlis secret exec`, which builds that program's environment from nothing).
   - Pointing a command at a shim on `PATH` is the standard masquerade pattern ccache uses, and
     how purlis already hands persona tools.
   - **A chat inside purlis's own wrap on Linux**, which every sandboxed chat on a runner is, has
     the shim in its own temporary folder, beside its `ssh`, first on its harness's `PATH`
     (#10429). It could change that shim, as it could its own `PATH`: only what the wrap holds
     ever runs it. Until #10429 such a chat had no shim and each ran its builds as wide as the
     machine. Its `CARGO_BUILD_JOBS` is a slot's width too, for a build that does not meet the
     shim, unless the runner's own environment sets it.
2. **Finding the real cargo.** The shim takes the next `cargo` on `PATH` that is not the shim
   itself (compared by file identity, not by path). It stops with an error if it would start
   itself again.
3. **Light commands are never held.** The shim reads the subcommand as the first word after the
   global flags (`+toolchain`, `--locked`, `--offline`, `--frozen`, `-C dir`, `--config x`,
   `-Z x`, `-v`, `-q`, `--color x`).
   - Slotted: `build b check c test t bench clippy doc d rustc rustdoc fix install nextest
     llvm-cov miri`.
   - Run at once: everything else, including `[alias]` names and anything it cannot read.
   - `cargo run` is split in two: a slotted `cargo build` with the same arguments up to `--`,
     then an unslotted `cargo run` whose build has nothing left to do. A server it starts then
     never holds a slot.
4. **The request is one line on the chat's hook socket.** That socket is the one socket the
   chat's sandbox reaches, and `purlis` commands in the chat already report on it.
   - The shim sends `{"chat": N, "build_slot": "<label>"}` with the chat's token.
   - The host admits the line as it admits every hook line: by the token, and by the sending
     process running inside the chat. **The slot belongs to the chat that admission names,
     never to the line's `chat` field alone.**
   - The label is one of a closed set (`cargo build`, `cargo test` and the rest of the
     subcommands above). Anything else is recorded as "a build". The window never shows text a
     chat wrote.
   - The host keeps the connection open, and answers `{"place": n, "held": h, "slots": N}`
     each time the place changes, and again each minute while it waits, and `{"granted": K}` when the slot is the shim's. Past the
     20-minute wait it answers `{"overflow": 2}`; refused, `{"refused": why, "width": w}`, and
     closes.
   - **The slot is the open connection**: one host thread polls every held and waiting
     connection, and a hangup frees what it held.
5. **The build runs under a private jobserver of K.** The shim makes a fifo in the chat's own
   temp folder and opens it read-write. It keeps that descriptor (close-on-exec) for the
   build's whole life, because a fifo drops its tokens when its last opener closes it. The run
   half of a `cargo run` gets no fifo (see "As built"). It writes K − 1 tokens (cargo's implicit token makes K), and
   names the fifo in `CARGO_MAKEFLAGS` and `MAKEFLAGS` (`--jobserver-auth=fifo:PATH`), the form
   measured above. The standard `jobserver` crate is not used to make it: its `Client::new`
   makes a pipe that is passed by descriptor number. A program between cargo and a nested
   cargo that closes extra descriptors (node, Python's `close_fds`) breaks that, and it cannot
   break a path.
   - **K is no more than the chat's own `CARGO_BUILD_JOBS`**, where that is a positive number
     (#10429). cargo reads no such number under a jobserver, so the shim does, for the fifo, the
     test threads and the run half alike. A `-j` on the line is still not read.
   - It sets `RUST_TEST_THREADS=K` and `NEXTEST_TEST_THREADS=K` where the chat has not set
     them, because test binaries size their threads from the core count and never ask a
     jobserver. nextest's processes can still run threads of their own, so this bound is soft.
   - The shim stays cargo's parent, and cargo stays in the shim's process group. It forwards
     TERM, INT and HUP sent to it alone to cargo and exits with cargo's status. It removes the
     fifo as it ends.
6. **A build inside a slotted build passes straight through.** A test that runs cargo, or a
   build script, inherits the fifo's name in `CARGO_MAKEFLAGS`. The shim also sets
   `PURLIS_BUILD_SLOT_FIFO` to it, for a child whose make rewrites the `MAKEFLAGS` variables. A
   shim that finds either variable naming a fifo that is still there runs at once under it.
   Otherwise, with one slot per chat, the child would wait behind its own parent.

`purlis build-slot <program> -- <args>` also slots any other command by hand: `purlis build-slot
make -- -j8`. Its label is "a build".

### Who goes next

- **One slot per chat.** A chat's second build waits for its first to end, even with slots
  free. A chat cannot hold more than one slot of N. Holding every slot takes N chats. A chat
  that may dispatch tasks can start that many, and so can delay other chats' builds until
  their 20-minute wait ends, as below.
- **The oldest waiting chat is granted first.** A chat's waiting age runs from its first unmet
  request, not from its connection. A command cut off at its timeout that asks again within 2
  minutes keeps its place. This matters because a foreground Bash call ends at 2 to 10 minutes
  and a build here can wait longer.
- **Waiting is bounded.** After 20 minutes the host answers `{"overflow": 2}`, and the shim
  says so and builds narrow: unslotted, under a private jobserver of 2, with the test-thread
  variables at 2. The 20 minutes run from the chat's first unmet request, which the host keeps
  per chat, not from each connection, so a foreground command cut off at each timeout still
  reaches it. The host decides it, since only the host keeps the chat's age. The shim keeps
  its connection open, so the Builds list shows such builds apart.
  - **A free slot comes first.** Each time the pool moves, it grants free slots before it sends
    anyone narrow, so a chat past its wait takes a free slot like any other.
  - **Going narrow meets the chat's wait**, as a grant does: its next build waits from then, not
    from its first request, so a chat that keeps asking is not sent narrow for ever.
  - **At most N builds run narrow at once, machine-wide, one per chat.** A chat past its wait while N
    already do keeps waiting, oldest first, and goes narrow when one of them ends or is
    granted a slot when one frees, whichever comes first. **This is where the limit gives**:
    on a day when queues pass 20 minutes, up to 2N builds run, N of them 2 wide. The load then
    stays below (N × K) + (N × min(2, K)) for every build the host holds: 1½ T from 4 cores up,
    and at most 2 T below that (4 on 2 cores, 5 on 3). Past that, a chat's wait can pass 20
    minutes. A chat already building narrow is skipped for a seat, so one chat's builds, which
    share its age, never take every seat.
- **The host bounds what it holds:**
  - 64 waiting connections per chat (a quarter of the machine's) and 256 on the machine. A
    chat's 9th build waits like its 2nd. Past either bound, the request is refused and the
    build runs at once, 2 wide, outside the load bound above: the one case that does, and only
    with 64 of one chat's builds, or 256 builds, already waiting.
  - Lines of at most 512 bytes.
  - Answers are written without blocking; a waiter that does not read them is dropped.
- **A chat's slots end with the chat.** When the host ends a chat, it drops its held and
  waiting connections from the pool, even if a process the chat started with `setsid` still
  holds one.

### What the chat sees

The shim writes to stderr, once per change of place:

```
purlis: waiting for a build slot: 2nd in line, 3 of 3 slots held. Waited 0s (20-minute limit not hit). Run long builds in the background.
purlis: build slot taken after 1m 40s: 4 cores
```

A build sent on narrow says how long it really waited, and whether that hit the limit (#10684):

```
purlis: waited 47m 0s for a build slot (20-minute limit hit): building now, 2 cores wide
```

The time is the build's own, from when it asked. The host counts the limit from the chat's first
unmet request, so a build that asked later can go narrow sooner. Its line then says `its chat hit
the 20-minute limit`.

**Counts only.** A chat is never told which chats hold slots. Their titles are text other chats
wrote, and they may come from other planes. A foreground command's stderr appears only when the
command ends, hence the advice to run long builds in the background.

**The quiet-task notice.** A dispatched task whose chat is waiting for a slot reads "waiting
for a build slot (2nd in line)", not quiet. The quiet check (`dispatched.rs`) asks the pool.

### What the window shows

The status bar has a **Builds** item, `3 of 3 · 2 waiting`, present only while a slot is held or
waited for. It opens a popover built from the component families (ADR 0104). Holders come first,
then waiters in order. Each row shows:

- the chat's chip, with its workspace and project;
- the label (`cargo test`);
- how long it has held or waited.

A row links to its chat, whose own Stop ends the build. Being new UI, it needs a story, and
Chromium baselines before it lands.

### Fails open

Slots must never stop a chat from building. Every failure lets the build run, unslotted. The
shim says so on stderr once per chat (it marks this in the chat's temp folder), not on every
cargo call.

Running "at once" always means under a private jobserver: the fifo needs no host. So even
unslotted, a chat's build never runs at the core count.

| what fails                                                   | what happens                                                                     |
| ------------------------------------------------------------ | -------------------------------------------------------------------------------- |
| no hook socket in the environment, or it does not connect    | runs at once, K wide                                                             |
| an older host does not know the line                         | runs at once, K wide                                                             |
| the host refuses the request (too many waiting)              | runs at once, 2 wide                                                             |
| waited 20 minutes                                            | runs at once, 2 wide                                                             |
| the host goes away while the shim waits                      | reconnects with jittered backoff for up to 60 s, then runs at once, K wide. The new pool's age for it starts at the reconnection: a claimed age would let a chat jump the queue |
| the host goes away while the build runs                      | the build goes on, uncounted by the new pool until it ends                       |
| the fifo cannot be made                                      | runs with `CARGO_BUILD_JOBS` at its width, which a `-j` on the line overrides    |
| only the shim is SIGKILLed                                   | cargo is orphaned and builds on, its slot freed: a declared gap                  |

A held slot is never revoked. Revoking it could not stop the build, only stop counting it,
which brings back the overload. A hung test holds its slot until its chat stops it, and the
window shows how long it has held.

### What slots are, and are not

**Slots are cooperative: they give a chat no new power over other chats.** A chat can still
call cargo by its absolute path or spin a loop that never builds. It can do both today, and
slots do not stop it. CPU containment is a different tool, outside this issue. What slots hold:

- No chat takes a slot in another's name.
- No chat holds more than one slot.
- No build runs wider than a slot, and past its 20-minute wait it builds only 2 wide, with at
  most N such builds at once.
- No chat learns which other chats are building.

### Below the window (#8558)

**A slotted build runs at a priority below the app's**, so the app that answers every chat
wins the CPU from it. Slots bound how many cores the builds take; they do not decide who runs
first when the machine is full, and on 2026-12-14, at a load of 50 to 140, the app's main thread
woke 200 to 900 ms late for minutes at a time and a dispatch close took up to 60 s to answer.

- On macOS the shim starts the build half under `taskpolicy -c utility -- <cargo>`
  (`background::below_the_window`), the utility QoS clamp, which every compiler the build
  starts inherits. `-c` puts the clamp in the attributes `taskpolicy` spawns the build with, in
  its own place (the build keeps its pid), so the shim's signals reach it as before. Not `-b`
  and not `nice`: a chat's sandbox refuses the `setpriority` both call (exit 70), while the
  clamp is set as the program is spawned and needs nothing refused. Background work would also
  be held to the efficiency cores, which would slow every build on an idle machine.
- Measured in a task chat on this 12-core Mac, with a load of 48 lanes each starting fresh
  0.4 s busy processes back to back, as a build's rustc runs do: a fixed piece of work at
  default priority (27 ms on its own) took 190 ms and 161 ms at the median in two runs, 343 ms
  at most; with the load clamped, 24 ms and 27 ms. The clamped load did about 30% less work in
  the same time, part of which is the other chats' unclamped builds now running first.
- A process can read its base priority with `proc_pidinfo(PROC_PIDTASKINFO)`: 31 plain, 20
  under the clamp.
- Elsewhere the build runs plain, and so it does where the wrapper is missing.
- **A build's exit is its own, and it runs once.** `-c` has no refusal of its own to exit with
  once it has spawned the build, so the shim never reads a 70 as "not lowered" and never runs
  a build twice (`-b`'s 70 is what `background::could_not_lower` reads). A program `taskpolicy`
  cannot spawn would make it exit 66 with its own message, so the shim wraps only a program it
  has found to be a runnable file, and spawns any other plain, which says
  `purlis: … did not start` and exits 127 as before.

#### Not the whole harness (#9639)

**A chat's harness is not started under the clamp**, though that would also put the chat's
other heavy tools (node, vitest, python) below the window. The clamp is inherited by everything
the harness starts, its hook clients too, and a clamp cannot be lifted by a descendant
(`taskpolicy -c` only lowers), so each guard verdict would wait on a utility-class process.

Measured on 2026-12-15 in a task chat on this 12-core Mac, under the other chats' real load: a
server at the app's priority answering a 2 KiB line after 2 ms of work, and a "harness" process,
plain or under `taskpolicy -c utility`, starting the hook client 150 times one after another.
The client was either a small program doing the socket round trip or the installed `purlis`
binary (`--version`, its start alone). Eight rounds of each, plain and clamped interleaved; the
median of the rounds' percentiles, in ms:

| client | load | plain p50 / p95 | clamped p50 / p95 |
|---|---|---|---|
| socket round trip | 48 to 71 | 6.3 / 14.6 | 15.7 / 108.3 |
| `purlis` start | 48 to 71 | 12.5 / 30.2 | 20.7 / 240.2 |
| socket round trip | 33 to 49 | 5.0 / 6.3 | 6.7 / 15.2 |
| `purlis` start | 33 to 49 | 9.2 / 11.8 | 14.5 / 27.9 |

The best rounds agree at p50 (4.8 to 4.9 ms either way for the socket round trip), so the cost
is in the tail, which is where a guard verdict under load is felt: two to eight times as long at
p95. Heavy non-cargo work in a chat stays at default priority until it can be clamped without
its hooks.

## sccache: measured, and it does overshoot

With the project's compile cache on (`[sandbox] compile-cache = "sccache"`), rustc is run by the
chat's own sccache server, not by cargo. Whether that lets a rustc take more than K threads was
the design's one open point. It was measured on 2026-12-13 in a task chat on this 12-core Mac,
with cargo 1.100.1 and sccache 0.19.0:

- A crate of 120 functions with `codegen-units = 16` was built under a private fifo jobserver
  of 3 tokens (K = 4, named in `CARGO_MAKEFLAGS` and `MAKEFLAGS` as above), with `RUSTC`
  pointing at a wrapper that logs the jobserver each rustc inherits, then runs the real one.
- **Without sccache** the compiling rustc inherited the slot's fifo
  (`--jobserver-auth=fifo:PATH`), so its codegen threads come out of the slot.
- **Through sccache** the compiling rustc is the server's child, and the server replaces the
  variable with its own pipe: `CARGO_MAKEFLAGS=-j --jobserver-fds=3,4 --jobserver-auth=3,4`.
  That pipe held **11 free tokens**, T − 1. So each rustc may run up to 12 codegen threads,
  whatever K is, and the server's tokens are shared only by that chat's own rustc runs.
- cargo still runs at most K rustc at once: each holds a slot token while its sccache client
  waits. The fifo's 3 tokens all came back after both builds.

So, with sccache on, a slotted build is bounded at about K rustc processes, each up to T
threads in codegen, not K cores. The remedy belongs with the shim (part 2): start the chat's
sccache server under a jobserver of its own of a few tokens, handed in its environment as it
starts, in place of its core-count pool. That sccache uses a jobserver it inherits in place of
its own was read from its source, not yet measured. Part 2 measures it, and the remedy, by peak
load: two purlis-core builds under slots, with sccache on. Thread counts could not be read in
the sandbox (`ps -M` sees no other process's threads there), so the jobserver each rustc
inherited is the evidence.

## Not in this design

- **`[sandbox] build-slots` for other programs** in `charter.toml`. `purlis build-slot <program>
  --` covers them by hand, and macOS's make 3.81 and xcodebuild ignore a jobserver anyway. A
  committed list would also let a chat's commit put a shim in front of any program, so it needs
  its own design.
- **Harnesses other than Claude Code**, and chats without a sandbox: no shim until each can put
  a folder first on its commands' `PATH`.
- **The person's own terminal**, and other users of the Mac: never slotted.
- **Growing or shrinking a running build's width.**

## Size, and how it ships

About **6 to 7 days**: the table's 5½, plus CI rounds and the guard oracle's marker commits. The
task that wrote this design was to stop after the design if the work came to more than about 2
days. It did, so each part comes in a pull request of its own, part 1 with this design.
Hook-socket tests bind a socket, which a task chat's sandbox denies, so they are read only in
CI, at about an hour a round. `sandbox` and `hookwire` are in the `[outside]` table of the guard
oracle's reader list (`tools/guard-oracle/readers.toml`), not its paths, so part 1 needs no
marker commits; check each later part against the list.

| part                                                                                      | days |
| ----------------------------------------------------------------------------------------- | ---- |
| 1. The pool and the host's line: slots, one per chat, places, hangup, ages, bounds        | 2    |
| 2. `purlis build-slot` and the shim folder on a chat's `PATH`; sccache's own jobserver    | 2    |
| 3. The window's Builds item, its story, and the quiet-task notice                         | 1½   |

Part 1 can land alone, unused; part 2 is what brings the load down.

**Part 1 is built** (`crates/purlis-core/src/buildslots.rs`): the pool, the `build_slot` line
on the hook socket, the session host's one pool for all its projects, and the reading of the
host's answers into a width that fails open and never runs wider than a slot (`Next::of`), for
the shim to use. A chat's leases are keyed by its project's channel and its number, since chat
numbers are a project's own.

**Part 2 is built** (`crates/purlis-core/src/buildslots/shim.rs`, `purlis build-slot`): the
shim and its folder first on a sandboxed Claude Code chat's `PATH`. sccache's own jobserver
is not in it: measured below, sccache 0.19 takes none. As built, against the design above:

- **Where the shim lives.** `.purlis/app/ssh/chat-<pid>-*/purlis-build-slot/bin/cargo`: the
  chat's own folder under the app's state, where its `claude-env.sh` is written, so the shim
  goes when the chat does. `purlis` is the one beside the app, judged as a real file outside
  every folder the chat may write, neither it nor its folder writable by group or others
  (`judged_purlis`). The sandbox's own owner rule for sccache is not used: an app dragged into
  `/Applications` is its owner's to write, and is the same program the chat's hooks run.
- **The shim names itself** (`PURLIS_BUILD_SLOT_SHIM="$0"`), and carries a marker line, so the
  real cargo is the next on `PATH` that is neither that file (by device and inode) nor any shim.
- **cargo stays in the shim's process group**, as item 5 says (#9579's re-review, reverting a
  group of its own from #9577's review). A SIGKILL of the shim's group, which no process can
  catch or pass on, then ends cargo with it. In a group of its own, cargo ran on uncounted with
  its slot freed, holding the target folder's lock, so the chat's next cargo took a slot and
  sat blocked on that lock. The shim catches TERM, INT and HUP from before cargo starts until
  the last half ends, so no signal falls between, and passes each sent to the shim alone on to
  cargo's pid. A signal sent to the whole group reaches cargo directly as well, and cargo
  passes it to its own rustc and build scripts as it does outside a slot. Where a signal ended
  cargo, or reached the shim as cargo ended, the shim ends by that same signal, so its parent
  reads a signal, not an exit code.
- **The host's silence is bounded, never the wait.** The host answers a line at once, with a
  place or a grant, so a host that says nothing for 10 s (`FIRST_ANSWER_WITHIN`) is no host:
  the build runs unslotted, K wide. After that, the host says each waiter's place again every
  minute (`SAYS_A_PLACE_AGAIN_EVERY`), changed or not; its polling thread wakes at least that
  often. The shim waits as long as lines keep coming, and goes narrow only after 5 minutes with
  none (`QUIET_AT_MOST`, from the host's last line). A deadline from the ask (22 minutes, in
  the first version) broke the cap: a healthy host holds a build past 20 minutes while all N
  narrow seats are taken, and every such build would have left at 22 minutes and built 2 wide,
  uncounted (#9579's re-review). The shim still tells the chat its place only when it changes.
  The connect is bounded by the same 10 s.
- **`cargo run`'s run half gets no fifo** (#9577's review). Its program may start a cargo of
  its own, which handed the fifo would read itself as nested, run at once and go uncounted. The
  run half runs with `CARGO_BUILD_JOBS=K` and no jobserver variable, the slot and its fifo
  already let go, so such a cargo asks for a slot of its own.
- **What a run prints once.** `--help` or `-h` among cargo's own words runs at once, never
  slotted. With `--message-format=json…`, `cargo run`'s build half's output is held in a temp
  file and shown only where the build fails, because the run half prints every message again.
  In cargo's human format the run half still replays the warnings of crates it finds fresh, so
  a warning can be shown twice.
- **A fifo path with whitespace is never named.** make and cargo split `MAKEFLAGS` at
  whitespace and quote nothing, so where the chat's temp folder has whitespace in its path the
  build runs with `CARGO_BUILD_JOBS=K` and no fifo. The build half is still marked as a slotted
  build (`PURLIS_BUILD_SLOT_INSIDE=1`, set with or without a fifo), so a cargo started inside
  it runs at once rather than waiting behind its own parent (#9579's re-review). The run half
  of a `cargo run` gets neither the fifo nor the mark.
- **The waiting chat's age.** Slice 1's fix round changes overflow; the shim only reads
  `{"overflow": w}` as "build now, at most 2 wide" and keeps its connection open, so it does not
  depend on how the host orders overflow.
- **The host gone while it waits:** it tries again with a jittered backoff (200 ms doubling to
  3.2 s) for up to 60 s, then builds at once a slot wide.
- **Told once:** a chat building unslotted is told so once, marked in its temp folder
  (`purlis-build-slot.unslotted`). A build that had waited in line says it every time (#10468).
- **A build's log always says how it stands** (#10468). After a restart, a waiting build that had
  been ended left "1st in line, 3 of 3 slots held" as its log's last line, which reads as a place
  stuck for ever, and a running one just stopped.
  - A build a signal ends, waiting or running, names the signal and how long it had been going,
    then ends by that signal. The shim catches TERM, INT and HUP from before it asks.
  - A build whose place does not change says every 10 minutes (`STILL_WAITS_EVERY`) that it still
    waits, and for how long.
  - A running build says every 30 minutes (`STILL_RUNS_EVERY`) that it still runs. **Silence never
    frees a slot:** on 2026-12-25, with the machine short of memory, purlis-core's compile printed
    nothing and took 78 and 100 minutes to write its metadata, then went on, so a limit on silence
    would end working builds. On macOS, slots bound cores and not memory.
  - The gap: a SIGKILL of the shim itself, or of its whole group, leaves no line, since no process
    can catch it. The slot is freed all the same.
- **Past 20 minutes is not a promise to start.** A build goes narrow only while a narrow seat is
  free, so with every slot and every narrow seat taken (6 builds on 12 cores) the 7th chat waits
  for one to end. After the host goes, the new pool counts the wait from the build's new ask.

**Part 3 is built** (`app/src/BuildSlots.tsx`, `app/src-tauri/src/buildslots.rs`): the
window's Builds item and the quiet-task notice. As built, against the design above:

- **The host says what its pool holds** over a new read, `build_slots` (session protocol 1.112,
  ADR 0068 as amended 2026-12-15), each build by the pool's number for it. A build's project,
  and its chat's number, are named only where the asking link holds the project, so a window
  learns neither of a project it does not hold, and no chat's title crosses the link. A link
  between hosts is refused it.
- **A project's line names its own builds alone.** The window asks for the slots as one
  project's line shows them (`build_slots(plane)`), and names a build only where it is a build
  of that project, by what it holds of the chat. A build of any other project, one the window
  holds too among them, is its label and time alone.
- **The Builds item** is on the status bar's right end, innermost, only while a build holds or
  waits for a slot: `Builds 3 of 3 · 2 waiting`. It opens a popover holding a list (the popover
  and list families): each row is the chat's name, its workspace and project, where it stands
  and for how long ("2nd in line, waiting for 5m"), and the build's label. A row of the project
  whose line it is goes to its chat; a build of any other project is listed by its label and
  time alone ("A chat in another project"), and opens nothing. The window asks the host once a
  minute while the item's line is drawn, and every 5 s while its list is open, through the
  window's one store of reads, kept by project; neither beat asks while the window is hidden or
  dark.
- **The quiet-task notice** asks the host only as a note is about to be made. Where a build of
  the task's chat waits for a slot, every note but one about a wait the task declared itself
  becomes "waiting for a build slot (n of m)": n its best place in line, m how many builds wait
  in all.
- **The chat's own place** is the shim's to say on stderr, as part 2 built it ("2nd in line, 3
  of 3 slots held"), counts only.

### sccache's own jobserver, measured

Measured on 2026-12-13 in a task chat on this 12-core Mac, with cargo 1.100.1 and sccache
0.19.0, by the design's method: the crate of 120 functions with `codegen-units = 16`, built
through `purlis build-slot cargo -- build` (`CARGO_INCREMENTAL=0`, so sccache's server runs the
compile), `RUSTC` a wrapper that logs the jobserver the compiling rustc inherits and how many
tokens it holds free. Each run changed the crate, so the server ran rustc on a cache miss.

| the chat's sccache server started                                   | the compiling rustc's jobserver | free tokens |
| ------------------------------------------------------------------- | ------------------------------- | ----------- |
| as today (no jobserver handed)                                      | the server's own pipe, `3,4`    | 11          |
| under a fifo jobserver of 4 (`--jobserver-auth=fifo:PATH`, 3 tokens) | the server's own pipe, `3,4`    | 11          |
| under a pipe jobserver of 3 (`--jobserver-auth=R,W`, 2 tokens)       | the server's own pipe, `3,4`    | 11          |

**sccache 0.19 takes no inherited jobserver, in either form.** It always makes its own pool of
cores − 1 tokens and hands that to the rustc it runs. The fifo held no tokens after the server
started, although the starter kept its descriptor open across the `exec`, so the server also
seems to close the descriptors it inherits. Its binary names no variable that sizes the pool.
The remedy the section above proposed, reading sccache's source, does not hold for the version
on this machine, so part 2 does not ship it: a slotted build with the compile cache on is still
bounded at about K rustc processes, each up to T threads in codegen.

**Measured again in the foreground** (#9577's review, remedy 4). The review asked whether the
daemonising start had dropped the environment or the descriptor. So the chat's server was
started as its start script starts it, in the foreground (`SCCACHE_START_SERVER=1
SCCACHE_NO_DAEMON=1`), with the jobserver in `CARGO_MAKEFLAGS` and `MAKEFLAGS` and its
descriptor cleared of close-on-exec before the `exec`, by the same method:

| the foreground server started under                     | the compiling rustc's jobserver | free tokens |
| ------------------------------------------------------- | ------------------------------- | ----------- |
| a fifo jobserver of 4 (`fifo:PATH`, 3 tokens)          | the server's own pipe, `3,5`    | 11          |
| a pipe jobserver of 3 (`--jobserver-auth=R,W`, 2 tokens) | the server's own pipe, `3,4`    | 11          |

The same null: sccache 0.19's server makes its own pool whatever it inherits, however it is
started. Remedy 4 does not hold, and is not shipped.

What could still bound it, each needing a ruling:

- **Turn sccache off inside a slotted build** (the shim drops `RUSTC_WRAPPER`): the slot then
  bounds rustc's threads exactly, as measured without sccache, and each build loses its cache.
- **A patch to sccache** that takes an inherited jobserver over its own pool, and a pinned
  version that has it: filed as #9578.
- **Fewer slots while the compile cache is on**, accepting the overshoot within each.

The fail-open path was also seen end to end here: the app this chat runs under does not know the
`build_slot` line yet, so `purlis build-slot` said once "building without a build slot, 4 cores
wide (the app did not take the request)" and built under a fifo of 4.
