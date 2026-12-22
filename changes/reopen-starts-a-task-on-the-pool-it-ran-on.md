### Fixed

- **Reopen starts a finished task on the pool it ran on, where its conversation is.** It used to
  start on this machine when the task's workspace runs its chats here, and end at once because no
  conversation was found. Resume and Reopen on any other ended chat do the same. If the pool is
  moving to a new runner, purlis brings the chat's commits home and carries its conversation over
  first. If the runner can't be reached, the chat still runs there, or its folder there has
  uncommitted changes, purlis says so, names the pool and starts nothing (#9798).
