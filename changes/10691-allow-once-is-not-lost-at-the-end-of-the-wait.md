### Fixed

- **An Allow given just as a command stops waiting is no longer lost.** Answering a command's ask
  for a vault secret in the last moments of its wait could run the command after it had stopped
  listening: it said nothing ran, its output went nowhere, and Allow once was used up. The command
  now hears your answer at once and waits for its run, and an Allow once whose command has already
  ended is kept for the retry (#10691).
