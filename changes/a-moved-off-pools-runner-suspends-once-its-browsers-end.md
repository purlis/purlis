### Fixed

- **A runner that a browser came back to after a restart, on a pool that none of the project's
  workspaces uses any more, can now suspend once that browser ends (#8630).** Before, the window
  kept its link to that runner open until it quit. A fetch that reached a draining runner of such a
  pool while the window was putting its browsers back now lets go of that link too. Such a browser
  is also taken back or ended once, not twice, when a fetch reached its runner after the restart.
