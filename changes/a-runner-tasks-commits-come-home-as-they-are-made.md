### Fixed

- **A task's commits come back from a pool's runner while its chat is still open.** purlis
  fetched them only once the chat was closed, so a task could report its work done while its
  branch on your machine still held none of it. It now fetches after each commit the task makes
  with `purlis worktree commit`, and again as the task reports. The report to the chat that asked
  also says whether the task's last commit is on its branch here, waiting beside it, or not
  fetched yet (#9796).
