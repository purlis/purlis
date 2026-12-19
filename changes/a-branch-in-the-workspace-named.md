### Added

- **A task can work on a branch of its own in another workspace.** `--in workspace:<name>:worktree`
  (or `...:worktree:<repo>`) cuts it from that workspace's repo, and only you merge it (#1472).

### Changed

- **A handoff to a persona that works in a worktree of its own now gets one.** A persona with
  `dispatch-isolation: worktree` gets a branch of the repo in the workspace the work moves to,
  where that workspace holds one repo (#1472).
