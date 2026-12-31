### Fixed

- **A task whose program ended can be resumed from its pane.** *Resume* under a task that had
  ended by itself, on a pool's runner or on this machine, answered "it is not open" and left the
  conversation behind. It now starts the task again on its conversation, in the same pane, as
  *Reopen* on its finished row does, and says why where it cannot (#10472).
- **A chat stopped at an expired sign-in on a pool carries on once you sign in again.** Each chat
  there that stopped as that sign-in was refused is started again on its conversation by itself
  when you sign its profile in on the pool from the window, and is told to go on. A chat that
  hears only at its next turn that its old sign-in is refused is started again then, if purlis
  finds the profile signed in on the pool. After a sign-in in your own terminal, press *Restart*
  on the chat (#10472).
- **A profile whose sign-in was emptied is told as signed out.** Claude Code empties its sign-in
  file and leaves it in place once a renewal is refused, which purlis read as "cannot tell", so
  new chats were started on it and stopped at once. purlis now looks whether the file still holds
  a usable sign-in, and refuses the start with *Sign in* where it holds none. What the sign-in is,
  it never keeps or says (#10472).
- **A branch whose folder is gone no longer refuses a new task.** Git goes on listing a folder
  that was deleted, and purlis's own unfinished removal could leave that listing locked, so a new
  task on the branch was told it "is checked out already". purlis now clears that one listing and
  goes on. A folder that is still there, or that someone else locked, still keeps its branch
  (#10472).
- **A long fetch in a chat on a pool's runner says how far it has got.**
  `purlis worktree update` and `purlis worktree push` print the progress of their fetch there as
  it goes (#10494).
