### Fixed

- **A clone with an extra credential helper no longer stops a chat's commits.** After
  `glab auth setup-git` added `!/opt/homebrew/bin/glab auth git-credential` beside the helper
  purlis writes, `purlis worktree commit` was refused in every branch folder of that clone. A
  commit, and a rebase or merge going on or put back with no fetch, now runs with every
  credential helper reset, so no helper of the clone's ever runs for a chat and the commit lands.
  Where a fetch or push still refuses a helper, it names the exact line and the file it is in,
  and says to remove only that line. The real `gh` or `glab` named by its absolute path counts as
  purlis's own helper, never a copy anywhere a chat can write (#8538).
