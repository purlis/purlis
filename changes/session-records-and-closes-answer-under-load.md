### Fixed

- **Saving a session record and closing a task answer quickly under a build's load.** A chat's
  session record no longer rereads and rewrites every dispatch it ever asked for or worked:
  only the records it changes are read and written, and the chat's newest record is kept once.
  A task's close lets other chats' dispatch calls through as soon as the task is off the board.
  Its kept reports are still handed on before that, and its spool, kept screen, browser
  timeline and worktree are seen to afterwards (#8558, #9641).
