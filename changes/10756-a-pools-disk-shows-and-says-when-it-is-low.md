### Added

- **A pool's page shows its disk, and purlis says when it is low.** Settings › Pools has a new
  **Disk** part: how much is free, then what holds the rest, largest first: build outputs, branch
  folders, caches, older runners and runner images. When the disk is low, one Notice says so before
  a start fails, names what holds the most, and leads to it. If a disk is almost full, the chat that
  asked for each running task there is told once (#10756). purlis looks at most every ten minutes and
  never wakes a pool to look. What it can't read says **not read**, and a pool with no link shows its
  last numbers and when they were read. The pool's runner must be on this version.
