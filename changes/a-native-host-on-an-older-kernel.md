### Added

- **A machine that runs chats without Docker may have an older Linux kernel.** Its chats are
  sandboxed as every other chat's are. Before Linux 6.12, purlis itself keeps a chat from signaling
  programs outside its sandbox, and the pool says which of the kernel's rules are off: before
  Linux 6.7, its network rules (#10268).

### Security

- **A sandboxed chat on Linux can no longer end or stop programs outside its sandbox through
  control groups or resource limits.** It can't write under `/sys/fs/cgroup`, or set another
  running process's limits, such as with `prlimit --pid` (#10268).
