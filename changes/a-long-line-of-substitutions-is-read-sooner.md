### Fixed

- **A long line of substitutions is checked sooner.** The guards no longer look for heredoc
  bodies in a text that cannot hold one and has no `${` in it, and no longer copy a line once for
  each heredoc opener on it. A command of many substitutions near the size cap took up to about
  half as long again as the hook's budget allows; most now take half the time or less. A text
  that holds a `${` is still read whole, because what that reading finds inside the brace can
  make a guard refuse the command.
