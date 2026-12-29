### Fixed

- **A cherry-pick or revert paused between two commits is seen as under way.** When one of several
  commits had stopped on a conflict and was then committed, git keeps the rest waiting, and purlis
  took the folder for one with nothing under way: a save, a pull or a sync could go ahead in the
  middle of it. purlis now holds them back, and `purlis worktree update` names the ways out:
  `--continue`, `--abort` or `--quit` (#10965).
