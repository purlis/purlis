# Amended 2026-12-29: a runner clears its chats' build outputs by itself

Amends §7 (code to the runner and back), after the amendments of 2026-12-28. Issue #10748, built
as D-DISK-1, 2, 4, 5 and 6 of [`docs/disk.md`](../../disk.md) say. The session protocol does not
change.

1. **The runner's session host clears build outputs, and nothing else.** It does so with no desktop
   linked, on a pool's runner and on a host reached over SSH. The folder, its branch and its
   uncommitted work, untracked and ignored files no build wrote among it, stay where they are.
2. **Only the project copies purlis keeps on the runner are read**: the folders named by a project's
   id in purlis's own data home there. Nothing else on an SSH host is listed, measured or cleared.
3. **An ended chat's outputs go once they are unused for an hour**, whatever the free space, and at
   the floor without the hour. A chat has ended when its desktop closed it on the runner, which is
   also how a task's end reaches it. A desktop that ends its chats as it quits or lets go of a
   project closes them too, so one put back later than that hour builds again. A chat that was
   hibernated, or whose host stopped, has not ended. The runner is not told when a hibernated chat
   is ended, so that one stays as hibernated: item 4 clears it.
4. **While the disk is low, the others go too**: folders whose commits reached their base, then
   ended chats, then open chats idle for an hour; within each, the longest unused, then the
   largest. It stops one step past the threshold.
5. **The host keeps which chats ended** beside its record of programs. A chat it knows nothing
   about, such as one that ended under an older version's host, counts as open and idle: its
   outputs go only while the disk is low.
6. **It needs no first yes**, since a runner has no list to give one on, and what goes can be built
   again. Each clearing is a line in the runner's event log, with the folder, why, and the bytes.
7. **A chat never starts into a clearing.** Its start waits while the outputs of the folder it will
   stand in are moved away, and nothing is moved from a folder a chat is starting in. What cannot
   be read is kept.
