### Added

- **Each code transfer to a runner is in the logs, so a send that fails can be diagnosed.** The
  runner's host logs when a transfer starts, how many bytes it read, and when its take starts and
  ends, with how long it took. The desktop's host logs when the link to the runner closed under a
  transfer. The window logs the kind of pool and runner each transfer goes to (fresh, kept, or a
  successor made after an update), and whether this run of the app has moved code with that
  runner before. Every line says "code transfer" and carries the transfer's number as
  `transfer=N`, which is what to search a host's log for; the window's log file also shows the
  target, `purlis::code_transfer`. The window's line carries an id for this run of the app,
  because transfer numbers start again with each run and on each desktop, so a host's lines of
  one send are found by that number near the time of the window's line. No line names a host or
  a path (#9338).
