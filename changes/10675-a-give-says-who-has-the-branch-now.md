### Changed

- **A chat whose branch was given to another is told so.** When you reopen a task whose branch went to
  another task and it pushes, purlis says which task has the branch now and which chat to tell what
  needs to change, and doesn't ask you to let it push (#10675).
- **Three messages say more about a branch.** A task that can't wait on its request, in a project where
  chats may give branches, says to dispatch a new task on the branch and give it that branch. A merge
  held because its branch moved since the push purlis recorded says what may have moved it. Where a new
  task did not start after purlis took the ended task's folder off the branch, the refusal and the
  Update say that the folder stays off it (#10675).
- **A branch that changed hands is described as it is.** A merge waiting for you names the chat that
  holds its branch, a vouch's comment names the chat that pushed the head, and the enforcement log no
  longer says a branch was given where the give failed (#10675).
