### Added

- **A chat can give an ended task's branch to another task.** With *Merges from further down* on, in
  Settings › Project › Policy, a chat that is above both tasks runs `purlis worktree give <folder>
  --to <chat>`, or calls `worktree_give`. From then on only the task it was given to pushes there,
  and it only adds to the branch. To start that task, dispatch it with `--in worktree@<branch>`:
  purlis frees the branch from the ended task's folder, which stays with every commit, and refuses
  where the folder holds changes, that task still runs or a push from it is still going. Each give
  shows in Updates and in the enforcement log (#10674).
