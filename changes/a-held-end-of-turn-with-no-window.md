### Fixed

- **A chat waiting on its tasks stays out of Needs you while the window is closed.** With no
  window open on the project, the session host now holds a chat's end of turn while a task
  below it is still at work, or while the chat that dispatched it can still answer, as the
  window does. The window shows the item when it opens again, once that task ends (#2244).
