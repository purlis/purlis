### Fixed

- **After purlis's window restarts, it lets go of the runner of a pool that none of the project's
  workspaces uses any more once nothing of the window's runs there (#8533).** Before, when that
  runner had a browser or a chat to close, the window kept its link open until it quit, and that
  kept the runner from suspending. A runner that a chat runs on, or that a browser came back to,
  keeps its link.
