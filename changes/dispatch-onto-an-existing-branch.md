### Added

- **Dispatch a task onto a branch that already exists.** `--in worktree@<branch>` checks out that
  branch of the repo's remote in a worktree of the task's own, so a chat can finish an open pull
  request, on your machine or on a runner pool (#10313).

### Fixed

- **A chat on a runner pool can bring its branch up to date.** `purlis worktree update
  --fetch-only` there now fetches the branch the folder was cut from and says which branches it
  fetched, and `--base origin/main` works in the runner's shallow clone (#10313).
