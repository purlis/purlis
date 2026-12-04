### Changed

- **A branch that is part of a cross-repo change is never merged on its own.** Merge on its
  branch folder, Merge on a task's branch and `purlis worktree merge` now refuse it, naming the
  change: "Not merged: this branch is part of the change “<change>”. Land the change to merge its
  branches in order." Land the change from its changes view, which merges its branches in order
  (#8168).
