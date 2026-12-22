### Changed

- **A dispatch answers in seconds, with the rest of its start told as it goes.** A task given a
  branch folder of its own, or started on a pool, used to hold its command for minutes. The command
  now gives the task's number once the task is let through, and says it is being started.
  `purlis dispatch list` shows the stage it has reached, and the chat that asked is told when it has
  started or why it did not. Making and taking back the branch folder are timed in the log too
  (`worktree_cut`, `worktree_take_back`) (#10245).
- **A task started on a busy pool waits its turn.** Where the runner does not answer within the
  pool's limit, the start says the pool is busy and waits up to 5 minutes, instead of failing. This
  holds for a dispatch and for one you approve in the window; other starts wait as before (#10245).

### Fixed

- **A task that did not start takes its branch folder back.** Removing the folder of a large repo
  was stopped after 30 seconds, and the files already gone then read as unsaved work, so the rest of
  the folder stayed. The removal now runs to its end, and one stopped part-way before is finished. A
  folder that holds anything new or edited is still kept (#10245).
