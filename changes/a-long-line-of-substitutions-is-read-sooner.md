### Fixed

- **A long line of substitutions is checked sooner.** The guards no longer look for heredoc
  bodies in a text that cannot hold one, and no longer copy a line once for each heredoc opener on
  it. A command of many substitutions near the size cap took up to about half as long again as
  the hook's budget allows; most now take half the time or less. Every verdict is unchanged.
