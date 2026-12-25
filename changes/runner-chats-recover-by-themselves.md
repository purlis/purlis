### Fixed

- **A task whose program ended can be resumed from its pane.** *Resume* under a task that had
  ended by itself, on a pool's runner or on this machine, answered "it is not open" and left the
  conversation behind. It now starts the task again on its conversation, in the same pane, as
  *Reopen* on its finished row does, and says why where it cannot (#10472).
- **A chat stopped at an expired sign-in on a pool carries on once you sign in again.** Each chat
  there that stopped as that sign-in was refused is started again on its conversation by itself
  when you sign its profile in on the pool from the window, and is told to go on. After a sign-in
  in your own terminal, press *Restart* on the chat (#10472).
- **A branch whose folder is gone no longer refuses a new task.** Git goes on listing a folder
  that was deleted, and purlis's own unfinished removal could leave that listing locked, so a new
  task on the branch was told it "is checked out already". purlis now clears that one listing and
  goes on. A folder that is still there, or that someone else locked, still keeps its branch
  (#10472).
- **`purlis worktree update` waits for a slow fetch.** A fetch was ended after two minutes however
  well it was going, so a `main` that had gained large files never came in over a slow
  connection. It is now ended only when nothing has come for two minutes, and says it stalled.
  In a chat, the command prints how far it has got (#10494).
