### Changed

- **A branch that is part of a cross-repo change is never merged on its own.** Merge on its
  branch folder and Merge on a task's branch now refuse it, naming the change: "Not merged: this
  branch is part of the change “<change>”. Land the change to merge its branches in order."
  Land the change from its changes view, which merges its branches in order. Once a member has
  landed with its change, its branch merges as any other (#8168).
