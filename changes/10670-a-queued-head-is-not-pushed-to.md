### Changed

- **A chat no longer pushes to a branch while its request is in a merge queue.** A push would drop the
  request from the queue. purlis refuses it, and an update-branch or rebase, and says to leave the
  queue first, then push again in a minute (#10670).
- **You are told when a queued request is said not ready.** The request can still merge, so the chat
  that queued it is told too (#10670).

### Fixed

- **A list of queued requests that purlis can't read no longer counts as empty.** A chat's push to a
  branch with an open request waits, and the chat is told which file you need to repair (#10670).
- **A chat can't set the branch of a task that has ended to be deleted on merge**, by opening or
  editing a merge request (#10670).
