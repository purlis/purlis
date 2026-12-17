### Fixed

- **A clone no longer keeps `.claude/settings.json` after your project stops generating it.**
  A plugin, `env` value or rule you removed stayed in force in every clone and worktree. The
  next chat or `purlis reinit` now removes purlis's own copy, where nobody edited it and git
  does not track it (#1583).
