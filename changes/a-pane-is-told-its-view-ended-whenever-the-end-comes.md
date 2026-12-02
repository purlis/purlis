### Fixed

- **A pane whose program ended as it opened is told so.** When the session host said a view had
  ended before it answered the window's request for it, the window dropped that word, and the
  pane, on this machine or on a runner, never said its program had ended (#8535).
