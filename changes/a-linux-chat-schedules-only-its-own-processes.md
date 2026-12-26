### Fixed

- **`/proc/net` and `/proc/mounts` open in a sandboxed chat on Linux**, where a program was refused them,
  and `openat2` answers there as the kernel does (#10456).
- **The mask of a sandboxed chat's program is looked up more robustly on Linux** when a file is made for
  it (#10485).

### Security

- **A sandboxed chat on Linux changes how only its own processes are scheduled.** The priority, policy
  and CPUs of a process outside its sandbox, the one that runs the chat among them, are no longer its to
  change. `nice`, `ionice` and `taskset` work in it as before; changing the policy or the disk priority of
  a program that already runs (`chrt -p`, `ionice -p`) does not. Nor does it take a real-time priority, or
  a better one than it was given, where your account may (#10423).
