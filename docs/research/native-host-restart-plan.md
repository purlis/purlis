# Plan for #10269: a native SSH host's chats survive restarts and updates

**A hand-over note, not a record.** Delete it before the last pull request of #10269; what lasts goes
in the ADR amendments. Written 2026-12-24 by reading `main` at 36bf91b5. **Nothing here has been
compiled or run**: the pool had no toolchain. No product code is written yet.

## Where it stands

- Branch `native-ssh-host-chats-survive-restarts-1-26nvcxwd`, holding only this file.
- The dispatching chat (`remote`) approved the scope on 2026-12-24: systemd's descriptor store for
  the terminals and the proxy and hook listeners, plus private state for the rest. A restart leaves
  chats alone; removal and shutdown still end them. The person has not ruled on it: the PR body
  flags it.
- Approved in the sandbox: a narrow "start on these inherited listeners" change in
  `sandbox/{hosted,plan,egress}.rs`. **It also needs `sandbox.rs` and `sandbox/localport.rs`**
  (below), which that approval does not name.
- Two pull requests: the update half first, then the restart half.
- No protocol bump planned. The one thing that may force one is a program's unknown exit (below).
  Ask before claiming a number.

## What main does today (read from the code)

| Fact | Where |
|---|---|
| Each chat is a systemd scope, `purlis-chat-<version key>-<ulid>.scope`, `Before=` the host's unit | `runnerhost/chatunit.rs` |
| The host holds the only PTY master, so the terminal hangs up when the host goes | `terminal/src/session.rs`, `Session::master` |
| `SIGTERM` ends every chat as a quit | `host/src/serving.rs` `serve_answering`, then `hosting.rs` `end_all` |
| The next host kills what the last one left, and records a crash | `hosting.rs` `take_over_from_the_last_host`, `Terminals::end_what_was_left` |
| The unit has no `FileDescriptorStoreMax=` or `NotifyAccess=` | `runnerhost.rs` `unit` |
| Each chat's proxy is two loopback ports bound at random, held in memory | `egress.rs` `Proxy::serving`, `localport.rs` `bind_loopback` |
| A confinement's temporary folder is deleted when it is dropped | `sandbox.rs` `Confinement`, `Folder::Own` |
| Chat tokens, armed keys and each chat's program are in memory only | `hookwire.rs` `ChatTokens` |
| `OnSshHost::update` does nothing | `driver/ssh_host.rs` |
| An old version's idle host already stops itself, and the next install prunes it | #6704, #6688 |
| Two versions on one machine have their own socket, host folder and service, and **share the device id, link key and peers** | #723, `machine::host_folder` |

So keeping only the terminal is not enough: a sandboxed chat would lose its network, and its hooks.

## Pull request 1: an update moves new chats

1. **Record** (`runners/sshhost.rs`): a host pool keeps its current runner and any draining ones, each
   `HostKept` with its version and binary. `runner_from_row` accepts exactly seven keys, and
   `runners.json` is refused whole on a row it cannot read, so decide what an older desktop sees
   after a downgrade. `docs/plane-format.md` changes first.
2. **Names**: the current runner keeps the pool's name. A draining one is reached as `<pool>/<runner>`,
   as a Docker pool's is (D-2865-1). Both have the same pinned key, so nothing may tell them apart
   by key: check `Place::reached`, `held_at`, `same_pin` and `runnertaint`.
3. **`OnSshHost::update`**: probe, install beside, check Landlock, `serve --install`, then move the
   record under the lock. What fails leaves the pool as it was. `Release` carries an image, which a
   native host has none of, so the driver needs its verified asset another way (`FindAsset`).
4. **Reach**: `driver::reach` refuses any runner name but the pool's own today. A link to a draining
   runner starts no new chat (D-2865-2).
5. **When**: at the window's look after an app update, where a Docker pool follows.
   Open question: a Docker pool moves only when its runner contract changed (#10066, the person's
   ruling). Ruling 7 says a native update puts the new binary beside the old, and here nothing is lost by
   moving, so moving at each app version looks right. Say so in the PR.
6. **Drained**: drop the record once a link lists no chat. The host stops itself (#6704).
7. **Conformance row**: an update moves new chats and leaves old ones running. The fixture has one
   purlis binary; `an_ssh_runner_host_outlives_the_sign_out_and_a_restart.rs` step 5 already installs
   a second version, so copy how it does.

Not here: #10386 (an update against a push in flight, and the forge token).

## Pull request 2: a restart leaves chats running

1. **Store each descriptor as its chat starts**, not as the host stops, so a killed host loses nothing
   either. `FDSTORE=1` with an `FDNAME` over `$NOTIFY_SOCKET`, after the program has opened its
   terminal. Take it out (`FDSTOREREMOVE=1`) as the chat ends. The unit gains
   `FileDescriptorStoreMax=` and `NotifyAccess=main`.
2. **State**: what `Hosted`, `Confinement`, `HeldAt` and `ChatTokens` hold that a new host cannot work
   out. It includes secrets (hook tokens, `prompt_key`, the forge hand-off secret), and `prompt_key`
   is documented as "written to no record". Preferred: a `memfd` in the same store, which never
   reaches the disk and goes with the unit. A `0600` file in the host's folder is the fallback, and
   a new store needs its tier in `docs/plane-format.md`.
3. **`Session` gains two ways**: give up the master and child without ending the program (ADR 0068 §7),
   and be built from an inherited master and a pid. `Held` holds a `Child`, so the second needs a
   form that polls by pid and start time (`Started::still_running`).
4. **Taking over**: for each program in the record that still runs and whose descriptor came back, build the
   session, proxy, listener and tokens again, under the same program id. Any piece missing: end that
   chat as today. Never run a sandboxed chat with part of its confinement gone.
5. **Listeners**, the exact functions:
   - `egress.rs`: `Serving` gains the inherited pair; `Proxy::serving` uses it instead of binding.
   - `localport.rs`: one new function claiming an inherited port as purlis's own.
   - `sandbox.rs`: `Confinement::serving` and `Confinement::proxy_only` take the existing temporary
     folder; `proxy_only_routed` its route folder. A hand-over must not delete them.
   - `plan.rs`: `Plan::start_held`, `Plan::start_leaving_out` and the private `Plan::starting`.
   - `hosted.rs`: `start`. Hosts the person allowed live are on its board, so they are state too.
   - `hookwire.rs`: `Listener::bind` beside a form that takes a listening socket.
6. **Restart or stop?** Both arrive as `SIGTERM`. A restart must leave chats; a machine shutting down must still
   end them as a quit (#6700), and `serve --remove` stops the scopes itself. Candidate: end them
   unless the manager says the unit's job is a restart. A plain `systemctl stop` empties the store, so it ends them.
7. **The engine's screen**: a restart hands over its snapshot. After a kill the last screen is gone, so
   nudge the program to redraw by resizing. History from before a kill is lost: say so in the PR.
8. **The window**: programs keep their ids, so `take_back` and `programs_of` (1.67) should find them.
   Check what `relay.rs` tells the window when the runner's host itself restarts (#8851).
9. **Conformance row**: survives a restart and re-attaches. One case with `systemctl --user restart`, one
   with `kill -9`, each with output written while the host was down, a host reached through the
   proxy after, and a hook heard after. Assert the pid did not change.
10. `an_ssh_runner_host_outlives_the_sign_out_and_a_restart` and the tests of #6700 and #2007 must
    still pass: a reboot still ends and settles every chat.

## To prove first, in a small spike on the systemd fixture

- **Taking an inherited descriptor without `unsafe`.** A ninth `unsafe` block needs a ruling. Idea:
  `rustix`'s `pidfd_getfd` on this very process answers an `OwnedFd`. The originals then need closing or
  `CLOEXEC`, or every chat started later inherits other chats' terminals.
- That systemd keeps the store across `restart` and `Restart=on-failure`, and drops a master by itself
  once its program has gone.
- That a unit's job reads as a restart from inside its own `SIGTERM`.
- **An unknown exit.** A program that is no longer the host's child has no exit code, and the
  protocol's `Exit` is only `Code` or `Signal`. Never invent a 0. If nothing else fits, this is the
  protocol bump to ask about.
- **The forge doors and streams** a chat's start holds (`Beside::hold`, `HoldingToo`), and the host's
  own forge route from #10267: whether these can be rebuilt. Read them after #10394 merges.
- An older installed unit has no store. `install` leaves a running host as it is, so chats of a
  host from before this change do not survive its restart.

## Records to write

- ADR 0068 amendment: the descriptor store, which that record lists as a possible later addition.
  Decisions marked *decided in implementation, to be confirmed* (D-10269-n).
- ADR 0078 amendment: a native host's update side by side.
- `docs/plane-format.md`, a changelog fragment each, `docs/spec.md` if it says a host's restart ends chats.
