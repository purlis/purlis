### Fixed

- **A held merge or merge-queue entry names the ask it waits on.** The chat is told the ask's
  words as its row in Asks shows them, with the request's number and head, so you can find it.
  A request that conflicts with its base is no longer held for you to approve, because the forge
  would refuse it: the chat is told about the conflict and that it must merge the base in first,
  and no ask is made.
