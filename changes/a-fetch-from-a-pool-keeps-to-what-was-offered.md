### Changed

- **A fetch from a pool keeps only what it was sent or offered.** Commits fetched back from a
  runner come in its bundle or are reached from what this machine told the runner it has. A
  bundle that leans on anything else is refused whole, with a sentence that says so.
- **Removing a pool keeps what came back from it that is nowhere else here.** Its other
  branches go with it, and Changes lists the ones kept as from a pool forgotten. A pool added
  again under the same name starts from nothing.
