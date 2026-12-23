### Fixed

- **A chat put back after a relaunch gets its forge route back when its session host is slow to
  answer.** Where the host couldn't say whether the chat's program still ran, purlis stopped the
  chat's route and left it without one. It now restarts the chat on its conversation, which hands
  it a new route, and the log says why the old one was stopped.
- **A chat on a pool's runner whose program ended while purlis was closed keeps no forge route.**
  purlis now asks the runner whether the program still runs, as it does for a chat on this machine.
