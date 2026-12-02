### Fixed

- **`purlis worktree update --continue` commits the whole resolution.** Going on with a stopped
  merge or rebase now commits every tracked change in the branch folder, not only the files the
  conflict named, so the edits made to adapt other files land in the same commit. Files git does
  not track stay out, and are named. A stopped merge takes its commit message with `-m` or
  `-F <file>` (#8364).
- **`purlis worktree update --base origin/<branch>` takes a branch the clone has only as a
  remote-tracking branch**, as it takes `origin/main`, and records it as the folder's base by
  that name, which the folder's status, branch clean-up and merged-request checks read as that
  remote-tracking branch (#8365). Cutting a new folder with `purlis worktree add --base
  origin/<branch>` still needs the clone's own branch, and it refuses a new branch named like a
  remote's (`origin/x`, in any case) or starting with `refs/`, which would stand in for that
  remote-tracking branch. A `--continue`
  message is checked as a commit's is: purlis's own provenance lines are refused, and one that
  starts with `-` is taken as the message.
