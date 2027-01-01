### Fixed

- **A few large files arriving over a slow connection are no longer taken for a stuck fetch.**
  `purlis worktree update`, `push` and `add`, and `purlis sync`, stop a fetch that has said
  nothing for three minutes. Git says nothing while it receives fewer than a hundred objects, so a
  handful of large pictures that took longer than that was stopped each time. Git now reports what
  arrives whatever the number, and a chat sees how far such a fetch has got (#10494).
