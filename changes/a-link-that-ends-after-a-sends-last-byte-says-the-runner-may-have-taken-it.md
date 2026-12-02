### Fixed

- **Code or a conversation whose link ends after every byte has gone no longer says it did not
  reach the runner.** This holds for a start's code send, a send ahead of a move, a move's work
  tree and a moving chat's conversation. The runner has the whole send by then and may have taken
  it, so each says it went to the runner whole and may have been taken.
