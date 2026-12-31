### Fixed

- **A queued merge is told to every chat that asked for it, once, even after a restart.** When a
  chat's held merge waits in a merge queue and purlis restarts, the chat is still told whether the
  queue merged it or it left, as long as the chat is open again. When two chats asked for the same
  request, both are told. A chat is never told both that the request merged and that purlis
  stopped watching it, and a merge purlis saw just as you pressed Enqueue is no longer lost
  (#9957).
