# Amended 2026-12-25 (the Linux wrap of 2026-10-16): a chat schedules only what is inside its sandbox, and the wrap answers closer to the kernel

*For #10423, #10485 and #10456. The author's decisions, for the person to rule on in the pull
request.*

## How a process is scheduled

`setpriority`, `ioprio_set`, `sched_setscheduler`, `sched_setparam`, `sched_setattr` and
`sched_setaffinity` act on any process of the same user, and no Landlock holds them. A chat could give
the service that runs it hardly any time. At every Landlock version now:

- **The caller itself, named by 0, goes on in the kernel**: `nice`, `ionice` and `taskset` starting a
  program.
- **One process or thread named by its number is the supervisor's to judge.** The calling thread and its
  process's first thread are the caller's own, whose numbers its waiting call holds, and go on.
- **Any other thread or process inside the sandbox** is given its priority or its CPUs by the
  supervisor, right after it is judged. Inside is what it is for signals: every process below the
  supervisor, not the caller's own children alone, so `renice` and `taskset -p` reach the shell that
  started them.
- **Another's policy, its parameters and its disk priority are refused (`EPERM`), inside too.** No safe
  Rust call sets them, so the supervisor could only let the kernel go on, and by then the number may be
  another process's: a caller that is hardly scheduled itself can make that wait long. `tkill` is refused
  for the same reason. A thread sets its own. Allowing it takes a ruling on one more audited `unsafe`
  call.
- **A process group and a user are refused (`EPERM`).** The supervisor is in the chat's own group.
- **A program in a process namespace of its own** names itself alone; the supervisor knows its other
  processes by other numbers.
- **A session's priority is never written** (`/proc/<pid>/autogroup`, `EACCES`): the supervisor is in
  the chat's session.
- **What is outside is refused (`EPERM`) and not told**: no person allows it.

## A program's mask

The supervisor makes a file with the mode asked for less the program's own mask, which it reads from the
program's status. It reads that as bytes, and where there is none to read the call is refused.

## `openat2`, closer to the kernel

- **An ordinary link in `/proc` is followed by its text**, as `/proc/net` and `/proc/mounts` are, to the
  chat's own. Every link there was taken for one the kernel makes. So these were refused to a call
  that asked for no link of the kernel's, and led to the supervisor's own files otherwise. Only a process's folder has
  links the kernel makes.
- **A path-only open of what its mode lets nobody read** is answered `ENOSYS`, no longer `EACCES`. The
  kernel allows it and the supervisor has only a descriptor open for reading to give, so a program is
  sent on to `openat`, whose path-only open the kernel makes.
- **The folders its walks hold are bounded by the descriptors there are.** The supervisor raises its own
  limit to 4,096, where it is let, once the chat has started with the limit it was given. All walks at
  once hold half of what it has at most, so where it stays at 1,024 each goes 32 folders down, not 128. A pool's
  runner gave the wrap 524,288 when read on 2026-12-25, so there it raises nothing. Judging which
  processes a call names holds a descriptor for each one above it, so one such call is judged at a time.
