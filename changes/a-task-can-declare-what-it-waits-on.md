### Added

- **A task can say what it is waiting on, and for how long.** `purlis dispatch note --waiting
  "ci run 12345" --until 45m` (or `dispatch_note`'s `waiting` and `until`) holds the quiet-task
  notice until that time has passed, so a task waiting on a CI run or a load gate on purpose no
  longer costs the chat that asked a turn. Past that time, the notice says what the task said it
  was waiting on. A wait is at most six hours.
