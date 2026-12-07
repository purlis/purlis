### Fixed

- `gh pr edit --title`, `--body` and `--milestone` work from a chat with gh 2.106 and later. The
  forge route refused gh's first read of the pull request, which asks for its assignees as
  `assignedActors` (#8023).
