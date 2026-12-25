### Changed

- **A chat may merge the pull request of a task it dispatched while the task still runs.** Under
  `guards.merge = "log"` or `"off"`, such a merge or enqueue by a chat on this machine no
  longer waits for your press, whether the task runs here or on a pool's runner. It counts only for the chat that dispatched the task
  itself, on the branch purlis cut for it, at the commit the task last pushed. The chat still
  can't push to a running task's branch, and `[policy] lineage = "deny"` turns this off (#9745).
- **A chat whose merge is held is told which rule held it**, so it can tell you: another chat
  pushed the branch, purlis has no record of a push to it, or it moved since (#9745).
