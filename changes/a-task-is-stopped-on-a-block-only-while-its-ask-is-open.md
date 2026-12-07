### Fixed

- **A task is shown as waiting on a sandbox block's Notice only while that Notice is open.**
  The chat that dispatched it was told the task was stopped, and the dispatch list said
  "waiting on the person", after a block that raised no ask in the Inbox, or after its ask had
  gone (#8904). A task whose turn began without the app hearing its prompt, after a slow start,
  showed as waiting while it ran commands: the first command of its own now begins that turn.
