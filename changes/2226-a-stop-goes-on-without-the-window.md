### Changed

- **A chat you stop goes on being stopped if you then close purlis.** Its session host takes the stop
  as you press it, which is a moment's work. From then on it asks the chat for its last report, ends it
  and tells the chat that asked, with the window open or not. A window you open meanwhile shows the
  chat as stopping. If the session host does not answer within ten seconds, purlis says so, and
  stopping the chat again ends it at once. Some chats still need the window open until they have
  stopped: one on a runner, one handed off, a hibernated one, and a task that waits on its request
  (#2226).
