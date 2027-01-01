### Added

- **A project can stop task chats opening issues.** Set `guards.issues = "enforce"` under
  `[policy]`, and a chat started for a task is told to put a finding in its report instead of
  opening an issue; commenting on and closing issues still works, and chats you start are not
  affected. `log` only writes it down. Off unless you set it.
