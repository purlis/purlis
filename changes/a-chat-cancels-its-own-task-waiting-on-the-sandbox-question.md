### Added

- **A chat can cancel its own task that waits on the question about running without the
  sandbox.** Such a task has no chat yet, so `purlis dispatch list` now gives it a number, and
  `purlis dispatch cancel --waiting <number>` (or `dispatch_cancel` with `waiting`) cancels it.
  Only the chat that asked for the task can. The cancel is recorded in the audit log, and the task
  never starts.
