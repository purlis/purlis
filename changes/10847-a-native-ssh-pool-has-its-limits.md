### Changed

- **A pool takes up to 2048 MiB of code by default**, up from 1024. A large repository, purlis's own
  among them, no longer needs *Largest code sent to a runner* raised before its first chat. A value
  you set stays as it is (#10847).

### Fixed

- **A pool on a Linux machine without Docker has its limits.** Its Settings show the same Code and
  Sign-in groups a Docker pool has, so an error that says to raise *Largest code sent to a runner*
  names a setting that is there, and `purlis pool limit`, `purlis pool limits` and
  `purlis pool code` know the pool instead of saying there is none of its name. *Where history
  comes from* does there what it does for any pool on another machine (#10847).
