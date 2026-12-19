### Fixed

- **A chat on a pool's runner can update its branch folder again.** `purlis worktree update`
  in a sandboxed chat on a Linux runner was refused with "This chat has no forge route", even
  though the chat reached the forge. The runner now finds the chat's route and runs the update
  through it.
