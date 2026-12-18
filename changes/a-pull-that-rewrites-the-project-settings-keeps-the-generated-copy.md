### Fixed

- **A pull that rewrites the project's `.claude/settings.json` no longer withdraws the generated
  settings** of a checkout or a workspace folder. They are withdrawn only when the project's file
  is gone on a settled tree: gone before and after a short wait, with git writing nothing, in the
  project's repository or the one it is a folder of. A status never waits for it.
