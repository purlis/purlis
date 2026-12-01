### Changed

- **Pressing Accept now reaches chats that are already running.** Each chat of the project
  follows the accepted policy from its next step: its guards, the policy a task it dispatches
  starts with, and its forge route's merge guard. A task's inherited strict policy is lifted too,
  but only where every chat above it is still open in this project. A chat's sandbox stays as it
  started until you restart it, and if purlis restarts first, a running chat goes back to what it
  started under until its own restart.
