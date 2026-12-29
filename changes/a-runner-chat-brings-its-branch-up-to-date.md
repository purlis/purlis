### Fixed

- **A chat on a pool's runner can bring its branch up to date.** `purlis worktree update` and
  `--fetch-only` in a branch folder the runner made for the chat now run on the runner, through
  the chat's own forge route, as they do for a chat on your Mac. Before, the window refused the
  update and told the chat to run git on the runner, where its sandbox refused the fetch.
