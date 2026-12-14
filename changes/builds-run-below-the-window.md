### Fixed

- **The window and chats' dispatch calls stay responsive while chats build.** On macOS a chat's
  `cargo` build now runs at utility priority, so the app wins the CPU from it, and a task's
  close no longer reads every dispatch record in the project before it answers (#8558).
