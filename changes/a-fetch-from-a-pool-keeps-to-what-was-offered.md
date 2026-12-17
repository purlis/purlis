### Changed

- **A fetch from a pool keeps only what it was sent or offered.** Commits fetched back from a
  runner come in its bundle or are reached from what this machine told the runner it has. A
  bundle that leans on anything else is refused whole, with a sentence that says so.
