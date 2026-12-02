# Amended 2026-11-29: a pool over SSH warms as a project that uses it opens

**Built by #7866** (map #7180, M79). It is Q5 of the steward's resolution of #7186 (T6), which
the person ruled *yes* on 2026-11-27: a per-pool setting, on by default, warms the forward and the
engine pin when a workspace that uses the pool opens. It lands after Q1 (#7863) and Q2 (#7922), as
the ruling asked.

1. **What warms, and when.** When a project opens in the window, each pool that a workspace of it
   runs its chats on (its own setting, or the project's, as `workspaces_on_pools` reads them) is
   warmed, if it is reached over SSH and its warming is on. Its forward is opened and held, and
   its engine is checked against the pin, as the check before every run does
   (`sshroute::pool::docker_of`). Any start after it, while the forward holds, skips both
   `ssh_forward_open` and `engine_pin_check`. A workspace is open while its project is, so the
   project's opening is the workspace's (the steward's reading, ruled on 2026-11-29). A project
   already open warms nothing again.
2. **A warm trusts nothing a start would not.** A warm is the same opening and the same pin check
   a start makes, on a thread of its own, so the opening waits for no machine. A warm that fails
   (the machine is off, the pin no longer holds) is said in the log, and holds back no start:
   what it failed on is not kept as a failing forward, so the start that needs the pool tries its
   machine afresh rather than being answered the warm's failure while it waits to try again. A
   warm writes no failing forward at all, so a start's wait, from before the warm or found while
   it ran, stays as the start left it; only a warm that reaches the machine clears it, as any
   reach does. A pin found changed is kept for the window as any check's is, and the pool's row
   says so.
3. **The setting is the pool's, on this machine, beside `runners.json` and never in it.** Set from
   the pool's row in Settings › This machine › Pools (*Connect to `<machine>` when a project
   opens*), the pools turned off are named in `pools-not-warmed.json` (docs/plane-format.md). A
   purlis before it refuses the whole of `runners.json` on a key it does not know, so a key there
   would cost a machine that goes back to an older purlis every pool it has; this file an older
   purlis never reads, and going back costs only the warming. The file is absent while every pool
   warms. One that cannot be read warms no pool, since which were turned off is not known. Off,
   nothing reaches the pool's machine until a chat needs it. Turning it either way makes nothing
   again: it is no part of what defines the pool. A pool's name goes from the file as the pool is
   removed, so one added again under it warms, as a new pool does.
4. **Only a pool reached over SSH has it.** A pool on this machine has no forward, and one over
   Docker's TLS API opens no connection to hold; their rows show no such setting.
5. **A pin check holds for the life of its forward** (ruled on 2026-11-29). Before, an engine
   found to be the pinned one was taken as it for 30 seconds over the same forward, so a start
   more than 30 seconds after a warm checked it again. Now the check is kept against the opening
   of the forward it was made over, and holds for as long as that forward does. It is checked
   anew when the forward drops, is let go of or is opened again (a reconnect), when the pool's
   pin changes or the pool goes, when a check finds the engine otherwise, and when the person
   presses Check again. No check outlives the connection it ran over: a machine that goes away
   ends the forward's `ssh` by its own keepalives (`ServerAliveInterval`), and the next ask opens
   a new forward and checks again. A pool over Docker's TLS API holds no connection to tie a
   check to, and keeps its 30 seconds.

   **What is left of the risk.** An engine replaced behind a forward that stays up (Docker
   reinstalled, or another daemon put on the socket the route names, while the forward's `ssh`
   runs on) is not checked against the pin again until the forward drops, is let go of, or the
   person presses Check again. Before, it was checked again within 30 seconds. Doing it takes root
   or the `docker` group on the pinned host, and the host's own key is still checked at every
   forward's opening, so it is the host's own administrator, whom the pin already trusts with the
   engine. A chat is never run past a check that failed: any check that finds the engine
   otherwise ends what goes over the forward at once.
