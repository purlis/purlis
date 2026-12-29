### Fixed

- **More answers that leave a held merge's outcome unknown now keep the Ask waiting.** A forge
  error reported inside a successful GitHub answer (as GitHub reports some timeouts, or beside
  part of the merge queue entry it made), a success whose answer couldn't be read, and a server
  error seen through `gh` or `glab` (a proxy's error page among them) could put the Ask away as a
  conflict, though the request might have merged or been queued. A failed read before anything was
  sent now says the forge refused, and a request that never left purlis no longer says it may
  have been merged or queued.
- **View changes opened while a press is at the forge says the press is still running**, as the
  last release's notes said, instead of saying the request moved.
