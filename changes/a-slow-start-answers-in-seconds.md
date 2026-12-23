### Changed

- **A dispatch answers in seconds, with the rest of its start told as it goes.** A task given a
  branch folder of its own, or started on a pool, used to hold its command for minutes. The command
  now gives the task's number once the task is let through, and says it is being started.
  `purlis dispatch list` shows the stage it has reached, and the chat that asked is told when it has
  started or why it did not, or at the next launch that purlis closed before it could. Making
  and taking back the branch folder are timed in the log too (`worktree_cut`,
  `worktree_take_back`) (#10245).
- **A task started on a busy pool waits its turn.** Where the runner does not answer within the
  pool's limit as the task's program is started, the start says the pool is busy and waits up to 5
  minutes for its answer, instead of failing. This holds for a dispatch and for one you approve in
  the window; other starts wait as before (#10245).

### Fixed

- **A task that did not start takes its branch folder back.** Removing the folder of a large repo
  was stopped after 30 seconds, and the files already gone then read as unsaved work, so the rest of
  the folder stayed. The removal now runs to its end. A folder that holds anything new or edited is
  still kept, and one left half gone by an earlier version is not cleaned up by this (#10245).
- **purlis's first words to a chat in a new project keep their meaning.** Two written at the same
  moment, by one purlis program or by two, could each make the project's key, and one then read as
  an ordinary chat report instead of purlis's own word (#10245).
