### Added

- **`--in here` sends a task to this chat's own folder**, for a persona that works on a branch of
  its own by default too. Until now only leaving `--in` out named that folder, and such a persona
  then got a branch (#9733).

### Fixed

- **Ask a persona… works where you picked.** For a persona with `dispatch-isolation: worktree`,
  *This chat's folder* was shown as picked and the task got a branch nobody merges. Now the
  branch is picked as the dialog opens, and the dialog says so. Your pick is honoured. Where no
  branch can be cut, this chat's folder is picked and the dialog says why (#9733).
