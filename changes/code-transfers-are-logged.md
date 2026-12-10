### Added

- **Each code transfer to a runner is in the logs, so a send that fails can be diagnosed.** The
  runner's host logs when a transfer starts, how many bytes it read, and when its take starts and
  ends, with how long it took. The desktop's host logs why the link to the runner ended under a
  transfer. The window logs the kind of pool and runner each transfer goes to (fresh, kept, or a
  successor made after an update) and whether this run of the app has sent to that runner before.
  Every line is under `purlis::code_transfer` and carries the transfer's number. The window's
  line also carries an id for this run of the app, because transfer numbers start again with each
  run and on each desktop: the hosts' lines of one send are found by that number near the time of
  the window's line. No line names a host or a path (#9338).
