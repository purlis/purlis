### Fixed

- **A browser left running where the window drives no browsers is counted as ended when its
  runner goes, even if no link to that runner was open when the window began to follow it
  (#8875).** Before, the window kept the browser and its link until it quit.
