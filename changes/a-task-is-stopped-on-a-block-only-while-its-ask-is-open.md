### Fixed

- **A task is shown as waiting on a sandbox block's Notice only while that Notice is open.**
  The chat that dispatched it was told the task was stopped, and the dispatch list said
  "waiting on the person", after a block that raised no ask in the Inbox, after its ask had
  gone, or while the task went on running commands (#8904). The mark now needs an open ask,
  and the task's next command clears it.
