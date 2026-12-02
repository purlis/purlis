### Fixed

- **A runner's pane ends on time even when another of its streams stalls.** A stream from a
  runner that never said which view it was could hold the end of every other pane on that link
  for 30 seconds each. The desktop now drops such a stream after 30 seconds, and no end waits on
  it after that (#8539).
