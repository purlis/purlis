### Fixed

- **A task sent to a pool with a worktree of its own works on its branch there.** It starts on the
  branch purlis cut for it, with your commit name and email and the clone's `origin`, and
  `purlis worktree commit` works. Its commits come back onto the task's branch on this machine
  (#9608) when the pool is your own Docker pool and you changed nothing there since. Commits that
  change files a tool on your machine runs (such as `package.json` or `.claude/`) stay under the
  pool's name, `<pool>/<branch>`, for you to review and merge. Commits made on a pool are not
  signed.
