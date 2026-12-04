### Fixed

- **A runner that a browser was left running on after a restart, where the window drives no
  browsers, can now suspend once that browser ends (#8680).** Before, on a pool that none of the
  project's workspaces uses any more, the window kept its link to that runner open until it quit.
  A browser that had already ended when the window came back no longer keeps that link open
  either.
