### Fixed

- **A busy app no longer leaves a chat guessing about a cancel.** `purlis dispatch cancel` and
  `pass-on` wait and ask again, as `close` does, instead of failing after two seconds while the
  app may still carry them out (#8368).
