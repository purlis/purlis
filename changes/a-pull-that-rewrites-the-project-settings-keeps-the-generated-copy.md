### Fixed

- **A pull that rewrites the project's `.claude/settings.json` no longer withdraws a checkout's
  generated settings.** They are withdrawn only when the project's file is gone on a settled
  tree: gone before and after a short wait, with git writing nothing.
