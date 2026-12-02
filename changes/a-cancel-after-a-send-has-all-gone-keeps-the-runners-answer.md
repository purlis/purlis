### Fixed

- **A Cancel after a start's code has all gone to the runner no longer says the send was
  cancelled while the runner takes the code.** It waits for the runner's answer, within the wait
  for any answer, and keeps it; with none, the start's step says the runner may have taken it.
