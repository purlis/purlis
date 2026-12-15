### Fixed

- **Saving a session record and closing a task answer quickly under a build's load.** A chat's
  session record no longer rereads and rewrites every dispatch it ever asked for: only the
  records it changes are read and written, and the chat's newest record is kept once. A task's
  close lets other chats' dispatch calls through as soon as the task is off the board, and
  moves its kept reports and spool afterwards (#8558).
