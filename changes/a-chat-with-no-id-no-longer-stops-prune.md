### Fixed

- **`purlis worktree prune` is no longer stopped by an open chat with no id.** Before, every
  folder was kept with "a chat with no id is open, so which folders it holds cannot be told",
  so prune removed nothing. Such a chat now keeps only a folder it stands in, or one claimed by
  a chat that is not open by its id, which may be its own. Every other finished folder goes as
  usual: prune, a task's tidy and the Repos view's sweep (#8867, #8905).
