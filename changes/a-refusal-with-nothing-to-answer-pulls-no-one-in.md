### Fixed

- **A background command or monitor the sandbox refused with nothing to answer no longer pulls
  you in at once.** A chat waiting on its own work stopped waiting and was marked as needing you
  for any block of it, even one that raised no ask in the Inbox. Now only a block you can answer
  ends that wait (#8904).
