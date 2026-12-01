### Fixed

- **`purlis worktree update --continue` commits the whole resolution.** Going on with a stopped
  merge or rebase now commits every tracked change in the branch folder, not only the files the
  conflict named, so the edits made to adapt other files land in the same commit. Files git does
  not track stay out, and are named. A stopped merge takes its commit message with `-m` or
  `-F <file>` (#8364).
- **`purlis worktree update --base origin/<branch>` takes a branch the clone has only as a
  remote-tracking branch**, as it takes `origin/main`, and records it as the folder's base by
  that name (#8365).
