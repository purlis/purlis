### Added

- **A task can say what it is waiting on, and for how long.** `purlis dispatch note --waiting
  "ci run 12345" --until 45m` (or `dispatch_note`'s `waiting` and `until`) holds the quiet-task
  notice until that time has passed, so a task waiting on a CI run or a load gate on purpose no
  longer costs the chat that asked a turn. The chat that asked is always told of the wait. Past
  that time, the notice says what the task said it was waiting on, quoted as its own words. A
  later note without a wait, or the task taking up work again, ends the wait. A wait is at most
  two hours; a task that waits longer says so again.
