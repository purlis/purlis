### Added

- **Each code transfer to a runner is in the logs, so a send that fails can be diagnosed.** The
  runner's host logs when a transfer starts, how many bytes it read, and when its take starts and
  ends, with how long it took. The desktop's host logs why the link to the runner ended under a
  transfer. The window logs the kind of pool and runner each transfer goes to: fresh, kept, or a
  successor made after an update. Every line is under `purlis::code_transfer` and carries the
  transfer's number, so one send's lines can be matched across the three logs. No line names a
  host or a path (#9338).
