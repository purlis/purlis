# ADR 0086, amended: free space is read while hidden, only while a task waits (2026-12-29)

**Follows the disk plan confirmed by the person on 2026-12-27** ([`docs/disk.md`](../../disk.md), order of work, row 19). Built by #8208.

**Why.** V8 pauses polls while every window is hidden. A chat's task that waits for disk (#8208) starts when its disk has room again, and only a reading of the disk can say so. With the poll paused, such a task would start only when someone looked at the window, though the work was asked for so that nobody has to.

**What changes.** One exception to V8's pause:

- **Free space only.** Nothing else runs while hidden: no size is measured, no folder is walked, no git and no other process is started.
- **Only while a task waits for disk.** The first task to wait starts it and the last to leave ends it. With no task waiting, nothing new runs while hidden.
- **Every 60 seconds, and after each deletion from the trash.** Only the disks waited for are read, one `statfs` each.

**What holds it.** `a_hidden_window_reads_free_space_only_while_a_task_waits` counts it on a virtual clock with every window hidden: one read per 60 seconds with a task waiting, none with no task waiting, and no process started by either.

**A reading that fails** is never taken as a full disk. It holds no new task and starts no waiting one: those wait for the next reading, and the person can start one meanwhile.

The reading of a low disk at the sweeper's half-hour timer, and the clearing it may start, are #8207's ([the amendment](2026-12-29-low-disk-clears-unused-build-outputs.md)) and no part of this exception. #8200 widens it to the sweep.
