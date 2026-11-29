### Changed

- **A start after a reconnect sends a pool's runner none of the code it already has.** The
  window asks the runner which commits it holds of each repository, so a link that came back,
  or an app that started again, no longer re-sends every repository whole. Unchanged uncommitted
  work is not sent again either (#7866).
