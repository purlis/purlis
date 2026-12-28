### Fixed

- **A chat's questions are never answered from what a window that has gone knew of it.** When
  another window takes a project over, the session host waits for that window to say what it knows
  of the chats before answering from it. A chat that reports nobody is at it before the window has
  said anything of it is now taken for unattended once the window does (#10773).
