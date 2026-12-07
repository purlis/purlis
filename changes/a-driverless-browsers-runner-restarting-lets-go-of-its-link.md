### Fixed

- **A runner that a browser was left running on, where the window drives no browsers, can now
  suspend after its container starts again (#8851).** The restart ends the browser. Before, this
  machine's relay kept the window's link up across the restart, so nothing told the window the
  browser had ended, and the runner was kept awake until the window quit.
