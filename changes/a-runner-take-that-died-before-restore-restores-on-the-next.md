### Fixed

- **Uncommitted work reaches a runner even after a send there was cut short.** A runner stopped
  after it had checked a branch out and before it had put your uncommitted changes back used to
  keep the branch without them for every later start. It now checks the branch out again on the
  next start, with your uncommitted changes. Files the cut-short send had added and you have
  since dropped are removed, and a lock file the stopped git left no longer refuses the next
  start. A runner already left without your changes by an earlier version stays that way: start
  the chat on a new runner (#9350).
