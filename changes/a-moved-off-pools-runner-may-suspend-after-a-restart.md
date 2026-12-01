### Fixed

- **After purlis's window restarts and closes a browser left on a pool none of the project's
  workspaces uses any more, it now lets go of that pool's runner (#8533).** Before, the window
  held its link open until it quit, which kept the runner from suspending. A runner a chat came
  back on, or one a browser was taken back on, keeps its link.
