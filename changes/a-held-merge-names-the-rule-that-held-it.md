### Changed

- **A chat whose merge is held is told which rule held it.** Under `guards.merge = "log"` or
  `"off"`, a merge or enqueue that may delete a branch the chat does not own still waits for your
  press in Asks. The chat is now told why, so it can tell you: a task it dispatched pushed the
  branch and is still running, another chat pushed it, purlis has no record of a push to it, or it
  moved since (#9745).
