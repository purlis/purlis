### Fixed

- **A chat can no longer hold up a change's Push or land** by keeping the workspace's `changes/`
  folder locked: purlis's writers of a change and of its landing log take their turn on a lock
  file in purlis's own data, which no chat can open. Reading a change's status no longer waits
  for another reader of the same changes (#9518).
