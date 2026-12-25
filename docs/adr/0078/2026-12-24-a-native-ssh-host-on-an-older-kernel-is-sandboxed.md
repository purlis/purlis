# Amended 2026-12-24: a native SSH host on an older kernel is sandboxed, and says which rules are off

**Ruled by the person on 2026-12-23** (ruling 10 on #7180): a native SSH host may have a kernel
with an older Landlock. **Built by #10268.** It replaces item 10 (D-10266-8) of
[2026-12-23](2026-12-23-a-native-ssh-host-runs-chats-without-a-container.md) for native hosts, and
ADR 0067's floor of Landlock 6 (Linux 6.12) for their chats alone. Local chats, Docker pools and
cluster pools keep that floor. The items are *decided in implementation, to be confirmed*
(D-10268-1 to D-10268-8). Item 8 is about every chat, local ones too.

**Why.** A Docker pool brings its own user space but runs on its host's kernel, and so does a native
host. Many servers a person can sign in to run a long-term kernel from before 6.12. Refusing them
all would leave them with no sandboxed chat, when most of the sandbox is the supervisor's and the
seccomp filter's, which those kernels have.

1. **The machine is held at the version it was accepted at, or its kernel's own if later**
   (D-10268-1). The desktop reads the version as it adds the machine, and again as it updates the
   purlis there (#10269), and tells each host with a hidden `--landlock <1 to 5>` on `purlis serve --install`, which its systemd unit carries. The
   wrap's line says the version in turn, and a kernel with less than it says starts nothing. Only
   the SSH driver says it, so no other host's chats go below 6.
2. **What an older version leaves out, the supervisor holds** (D-10268-2). Every connection, bind,
   listen and file call was the supervisor's to judge already; Landlock's own layer stood behind it.

   | Landlock | Linux | Off in the kernel | Held by purlis's supervisor |
   | --- | --- | --- | --- |
   | 5 | 6.10 | signals, abstract sockets | every signal; connects, as before |
   | 4 | 6.7 | and device `ioctl`s | nothing for those: see below |
   | 3 | 6.2 | and TCP ports | every connect and bind |
   | 2 | 5.19 | and truncating a file | every open and `truncate`, as before |
   | 1 | 5.13 | and moves between folders, which it refuses all | nothing: such a move or hard link fails (`EXDEV`), and most programs then copy |

   Before version 5 the kernel does not judge a device `ioctl`. A chat opens only the devices the
   supervisor lets it, and those it may read, it may also ask.
3. **No signal leaves the sandbox** (D-10268-3). Below 6 the filter hands over `kill`, `tkill`,
   `tgkill`, `rt_sigqueueinfo`, `rt_tgsigqueueinfo`, `pidfd_send_signal` and `fcntl(F_SETOWN)`,
   and refuses the calls that say the same through memory (`F_SETOWN_EX`, `FIOSETOWN`,
   `SIOCSPGRP`) and those that turn on a signal at each input (`O_ASYNC`, `FIOASYNC`).
   A signal to a process inside is sent by the supervisor through a pidfd it holds, so
   a number that comes to mean another process signals nobody. A group, or every process, comes to
   those inside. Anything outside is `EPERM`, as Landlock answers it, and is not told. The
   supervisor answers the call before it sends, so the `SIGCHLD` that comes back never interrupts
   the call that caused it. Two things differ from the kernel's own: a `SIGKILL` to a group is sent
   again to what the group started since, so it can end a process started just after the call; and
   a chat that ends as it signals may end before the signal is sent.
4. **Some signals between a chat's own processes are refused there** (D-10268-4): one with a value, a
   real-time one, and one to a single thread of another process. No safe call sends them through a
   pidfd, and the `unsafe` this crate may hold is not widened for them. A program's signals to its
   own threads go on as they were.
5. **Before version 4 the supervisor makes a bind itself** (D-10268-5). A netlink, abstract or unnamed
   bind went on in the kernel, which was safe because the chat's Landlock layer binds no TCP port,
   whatever another thread makes of the address meanwhile. Without that layer's port rules the
   supervisor binds the chat's own socket to the address it read. It takes that socket from the
   calling thread's table, or before Linux 6.9 from its process's first thread's, so there a server
   started after that thread has ended can't bind or listen.
6. **The pool says which rules are off** (D-10268-6), in Settings and as `purlis pool add` ends, in
   one sentence of the core's: its network rules or its signal rules. What else the table lists is
   said here alone. The version is kept in the runner's row of `runners.json`, only where
   it is below 6, so a pool on a newer kernel is still read by an older purlis.
7. **A machine with no Landlock at all is refused as it is added** (D-10268-7), as before. Linux 5.13
   has version 1 but not the seccomp call the supervisor hands a file over with (5.14), so a chat
   there fails closed: it opens nothing. No long-term kernel is 5.13, so the machine is not refused
   for it as it is added.
8. **Two ways to end a process with no signal are closed for every chat, at every version**
   (D-10268-8). Landlock 6 holds neither, so both were open to a local chat whose profile lets it
   write any folder. A write under `/sys/fs/cgroup` is refused whatever the profile says: a user's
   own service manager gives that user its control groups, and `cgroup.kill` ends a whole one, the
   host that runs the chat included. `clone3`, which can start a process in such a group with no
   file written, is answered as by a kernel without it (`ENOSYS`), and libraries go on to `clone`,
   as they do in a pool's chats already. Setting a limit on a process by its number (`prlimit64`) is
   `EPERM`: a CPU limit in the past ends it. A program still sets its own limits, naming itself by 0 as
   libraries do, and starts others with them, but `prlimit --pid` no longer changes a
   running one's, even inside the sandbox.

**How it is tested.** A newer kernel applies an older version's rules as the older kernel does, so
the whole suite of a wrapped chat runs again at each version from 1 to 5 on CI's kernel. That does
not show an older kernel's own faults: no test runs on one.

**Left for later** (#10424): the version kept is the one read when the machine was added or its
purlis last updated. A host whose kernel is updated since holds its chats at the newer version, and
the pool goes on saying the older one's rules are off until purlis is next updated there.
