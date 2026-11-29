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
   pin found changed is kept for the window as any check's is, and the pool's row says so.
3. **The setting is the pool's, on this machine.** `warmOnOpen` on its row of `runners.json`,
   set from its row in Settings › This machine › Pools (*Connect to `<machine>` when a project
   opens*). It is written only as `false`, so a purlis before it reads the file as it did. Off,
   nothing reaches the pool's machine until a chat needs it. Turning it either way makes nothing
   again: it is no part of what defines the pool.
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
