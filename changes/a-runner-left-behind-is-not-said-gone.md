### Fixed

- **A chat whose runner was left behind on another engine no longer says its runner is gone.**
  When a pool is made again on the engine you trusted again, its old runner and that runner's
  home stay on the old engine. Its chats and tasks now say so: their conversation is still there,
  and `purlis pool left-behind` lists it. Before, they said the conversation went with the runner.
- **A chat started again on another runner is no longer told that its old runner went.** A chat
  lost on a draining runner and started again elsewhere runs on, so it is no longer ended as
  Runner gone when that draining runner goes.
