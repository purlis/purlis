# Amended 2026-12-25: a runner's chats share its memory, and its host keeps the shares

**Built by #10429 and #10418.** Items 1 to 8 are *decided in implementation, to be confirmed*
(D-10429-1 to D-10429-8).

**Why.** Several chats building Rust on one 44 GB runner with no swap ran it out of memory. One
compiler held 11.8 GB. The kernel ended builds, of whichever chat, and nobody was told why.

1. **The session host keeps the shares, on every kind of runner.** A chat's share is the runner's
   limit, less a reserve of a tenth (256 MiB to 4 GiB), divided by the chats running. The limit is
   the container's, or the machine's where there is none (a native SSH host). A chat counts while
   its program runs, known by its process id and when it started, so a process that later gets the
   same id is never taken for it. Two hosts of one user on a machine count each other's chats: each
   keeps a list of its own beside its socket, where no chat reads or writes. A host ends only its
   own chats' processes.
2. **A chat may go over its share while there is memory.** One large link on a quiet runner builds.
3. **Once less than the reserve is left, the host ends one process**: the largest of the chat
   furthest over its share, never the harness or purlis's wrap round it. **A chat within its share
   is never touched**, however short the runner is. Before a chat is judged, its processes that
   may share memory (forks that run no program of their own, and holders of shared memory) are
   measured with it counted once, so none is over its share by counting alone. The others are
   not: the measure takes about 0.1 s of a CPU for each GB, too long for a short runner. Where
   the chat furthest over has nothing the host may end, the next one over its share is judged.
4. **The chat and the person are told** which process, what it used, the chat's share and the
   runner's total: the chat at its next command, the person in a Notice on the chat's pane. The
   chat is told until its command has said it was: a command that ends before then loses nothing.
   What the kernel ended is told too, to each chat and in its window, as no more than that: the
   kernel counts what it ended and does not say whose it was, so no process is named.
5. **It is a watcher, not a wall.** The host looks every 500 ms, and every 100 ms once less than
   twice the reserve is left. A process that takes the whole reserve between two looks meets the
   kernel's out-of-memory killer first. A chat's processes carry a raised `oom_score_adj`, so the
   kernel takes one of theirs before the host. That may be a chat within its share: the rule in 3
   is the host's, and the kernel does not know it.
6. **No limit the kernel keeps, because the runner is not loosened for one.** A control group per
   chat needs `/sys/fs/cgroup` writable in the container, which would let what runs there change
   its own limits. The container stays as it was: read-only root, no capability, no new privileges.
7. **Chats build in build slots on a runner too, sized by its memory as well as its CPUs**, one
   compiler for each 2 GiB. Until now a chat inside purlis's own wrap had no slot, so each built as
   wide as the machine.
8. **A chat's temporary folder is on the runner's volume**, in `~/.purlis-tmp/`, not in `/tmp`,
   which a Docker pool mounts `noexec` and keeps in memory. What a chat puts there it may run, under
   the sandbox it runs everything under: it already ran what it built in its clone.
