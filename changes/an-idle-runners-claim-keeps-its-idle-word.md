### Fixed

- **A cluster runner that said it was idle is suspended every time.** The cluster operator could
  take a Claim's `Idle` condition away by writing its status from a read taken a moment before
  `Idle` was said, so that runner kept running. A status is now written only over the Claim as it
  was read, and a write from an older read is tried again.
