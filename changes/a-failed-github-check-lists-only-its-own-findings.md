### Fixed

- **A failed GitHub check lists only what it found.** GitHub adds its own line to every job
  that fails, "Process completed with exit code 1.", which says only that the check failed.
  purlis no longer lists it among the check's findings.
