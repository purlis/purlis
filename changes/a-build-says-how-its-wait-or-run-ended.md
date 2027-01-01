### Fixed

- **A chat's build says when it was ended.** A `cargo` build that a signal ended, as at a restart
  of purlis or when memory ran out, stopped in silence. One still in line for a build slot left
  its place as the last line, so its chat could wait on it for hours. Both now name the signal
  and how long the build had been going. A build held at one place says every 10 minutes that it
  still waits, and a running one says every 30 minutes that it still runs (#10468).
