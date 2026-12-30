# Amended 2026-12-30: an ended chat's build outputs are cleared, and its folder stays

**Built by #10749.** *Confirmed by the person on 2026-12-27* (D-DISK-4 and D-DISK-5 of
[`docs/disk.md`](../../disk.md)). It changes D3.3, D14.2 and D17.5 of the Repos view.

**Why.** A finished folder goes whole, but most ended tasks are not finished: their branch waits for
a review or a merge, and their `target/` waited with them. #6388 measured it on the person's Mac:

| What | Size |
|---|---|
| One lane's `target/` | 15 to 35 GiB |
| A lane that builds for remote Docker or a pool's setup | 45 to 130 GiB |
| Four task folders on 2026-12-19 | 49, 16, 13 and 9 GB |

Six to ten lanes took the disk from about 150 GiB free to under 1 GiB in an hour, 118 MiB at the
lowest (2026-11-11 and 12). On 2026-12-19 free space went from 93 to 43 GB in some 80 minutes. Every
byte of it can be built again.

- **Once a chat has ended and its folder's `target/` is unused for an hour, it is cleared**, whatever
  the free space and whether or not the branch merged.
- **The other build outputs, `node_modules/` and `dist/` among them, go only while the disk is low.**
  This narrows D-DISK-4 as it was confirmed. An output in use is never touched, and purlis cannot
  tell that these are: a dev server in the person's own terminal writes nothing there and holds no
  lock, while a Cargo build holds one in `target/`. Nearly all of the bytes above are `target/`. It
  holds on a runner too, where #10748 took every kind.
- **At the floor an ended chat's outputs of every kind go**, without waiting the hour.
- **The folder, its branch, its commits, its uncommitted files and the ignored files no build wrote
  all stay.**
- **Nobody is asked first.** Clearing loses no work. The first yes stays for removing folders.
- **A chat has ended when purlis's own record of it says it was closed.** A task that reports done
  closes its chat, so the same record says it. The folder's outputs count as an open chat's when
  another chat is open or starting there, when a task that has not ended may be working there, and
  when the records, the claim, the tasks or the list of open chats cannot be read. A folder no chat
  ever stood in has no ended chat.
- **A build still running keeps them**, one in the background too.
- **The runner and the Mac hold one rule**, `sweep::ended::folders` and `sweep::order`.
- **A chat that hibernated, or stopped with the app or the machine, has not ended.** Neither writes
  that record.
- **A merged folder no chat ended in keeps its outputs while the disk has room.** D4.2 of the Repos
  view clears it at any free space, behind the first yes of #8194, which is not built. This does not
  switch that on. While the disk is low such a folder goes first, as D-DISK-6 orders. Whoever builds
  #8194 decides whether D4.2's clearing with room comes back.
- **Opening the chat again works as before.** Its first build is a full one, and the compile cache
  (#7060) shortens it. A `target/` shared by all lanes is still not taken (D-DISK-3).
