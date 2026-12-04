### Fixed

- **A runner that a browser was left running on after a restart, where the window drives no
  browsers, can now suspend once that browser ends, even if a workspace still used that runner's
  pool when the window came back (#8733).** Before, the window counted that browser as running
  until it quit. If the workspace then moved to another pool, a link the window later opened to
  the old runner stayed open. Many programs ending while the window was away no longer make it
  lose track of the one it is about to follow.
