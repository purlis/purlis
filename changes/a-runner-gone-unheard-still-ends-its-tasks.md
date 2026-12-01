### Fixed

- **A task whose pool's runner went while nothing was listening now says so.** If the runner went
  while the task's project was closed, the next launch ends the task with its runner. The chat
  that asked is told the conversation went with it, and Reopen is refused, where before the task
  ended as not brought back and still offered Reopen. A chat lost on a runner that finished
  draining is also marked, even after a branch fetch let go of the link to that runner first.
