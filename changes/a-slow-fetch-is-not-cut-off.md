### Fixed

- **A push over a slow connection is no longer cut off while it is still downloading.**
  `purlis worktree push`, `purlis worktree update`, `purlis worktree add` and `purlis sync` first
  fetch from the remote. That fetch was stopped after two minutes, and each new try started from
  the beginning. Now it is stopped only when nothing has arrived for three minutes, and the
  message says what to do next. A stopped fetch also removes the partly downloaded file it used to
  leave in the repo, which could be hundreds of megabytes (#10397).
