### Changed

- `purlis save --pull` and the window's Save button now commit your work, bring in what is on the
  remote, then push, in one run. If both sides changed the same lines, your commit stays, your
  folder is not touched, and Resolve is offered. Incoming commits that change a file the save
  holds back wait, and the message names the file. They wait too where a file git ignores is in
  the way of one they add.
