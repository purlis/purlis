### Fixed

- **A chat can no longer clear the finished row of a task you started.** After you asked a persona
  for something from a chat's tab, that chat could clear the finished task with
  `purlis dispatch close`, and its needs-you item went with it. The chat is now refused, and the
  row stays until you clear it (#10560).
