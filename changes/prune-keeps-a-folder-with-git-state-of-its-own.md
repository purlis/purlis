### Fixed

- **`purlis worktree prune` keeps a branch folder that has git state of its own, or that git has
  locked, and says why.** A folder in the middle of a bisect, one with refs of its own
  (`refs/worktree/`, or a rebase's `refs/rewritten/`), one with settings of its own
  (`config.worktree`), or one locked with `git worktree lock` was taken for finished, and its
  removal then failed. Prune now leaves it, saying "it has git state of its own
  (`refs/bisect/bad`)" or "git's record of it is locked", as a merge's tidy already did.
