### Fixed

- **A chat on a pool's runner pushes from its own branch folder.** `purlis worktree push` from
  the branch folder purlis made for the chat now runs on the runner, through the chat's forge
  route. The window used to refuse it as coming from another folder (#10175).
- **A push from a runner's shallow clone is scanned in seconds.** The scan reads only the commits
  the forge lacks, measured against the base it just fetched. It used to read every file where
  the clone was cut, run out of time, and could be stopped by a value the forge already had
  (#10175).
