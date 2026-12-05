### Changed

- **A removed branch folder goes to purlis's trash first, and can be put back if purlis stops
  part way.** On macOS and Linux, the Repos view's Remove, the sweep and `purlis worktree prune`
  move the folder into purlis's own trash, then delete it there. A removal cut short by a crash
  is put right the next time purlis opens the project. The terminal's prune now says how to get
  each folder back, waits while the trash is emptied, and with `--no-wait` leaves that to the
  app. A moved project keeps its removals; a copy starts with none (#8160).
