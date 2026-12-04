### Fixed

- **A second press of Merge or Enqueue no longer says the merge is not waiting any more.** While
  the forge is still answering the first press, the ask stays in Asks, its button reads Being
  put through, and its answers wait. Where the forge refuses, its own words are shown and the
  ask waits once. Under `guards.merge = "log"` or `"off"`, a chat whose merge or enqueue was
  held only for not naming its head is told that sending it again with the head's full commit
  id goes through without an ask (#9023).
