### Fixed

- **`purlis secret exec` with no command after it is no longer refused as a guard crash.** The
  release floor crashed reading such a line, so the guard refused it as `guard-crashed`. The
  floor now reads it like any other line and leaves it to fail on its own.
