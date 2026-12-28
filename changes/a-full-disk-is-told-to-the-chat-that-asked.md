### Added

- **purlis tells the chat that asked when a task's disk is almost full.** A task on a full disk may
  be unable to start any command, so it could not say it was blocked. When the disk of a running
  task's folder falls under 15 GB free, or under 10% of it on a disk smaller than 150 GB, purlis
  itself now tells the chat that asked, once: "The disk task
  'check prod' (chat 9) works on is almost full: 1 GB free. Its commands may fail." It arrives
  even while the task's own messages are held up, and is told again only after the disk has
  recovered and fallen again. The task's row and tab say it too, until the disk has room. A
  task on a pool is not covered yet (#9010).
