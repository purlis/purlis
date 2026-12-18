### Fixed

- **A follow-up sent to a task no longer arrives empty.** When the app was busy, the text of a
  `dispatch_tell` could be deleted before the task's turn was given it, and a task's report the
  same way. Both are now deleted only after the turn has them (#8411, #8617, #9012).
