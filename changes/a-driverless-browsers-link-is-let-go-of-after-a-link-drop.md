### Fixed

- **A runner that a browser was left running on, where the window drives no browsers, can now
  suspend once that browser ends, even if the window's link to it dropped meanwhile (#8805).**
  Before, a link that was down when the window began to follow the browser, or one that dropped
  and came back, kept the runner awake until the window quit. A link that drops for a moment no
  longer counts as the browser's end either.
