### Fixed

- **A task that gets no branch of its own says the real reason.** Where the workspace holds
  several repos, the chat that dispatched was told it works in no repo. It is now told which
  repos there are, and that `--in worktree:<repo>` picks one (#9734).
