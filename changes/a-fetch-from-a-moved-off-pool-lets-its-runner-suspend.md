### Fixed

- **A fetch of a closed chat's branches from a pool that none of the project's workspaces uses any
  more now lets go of that pool's runner once it is done (#8549).** Before, the window kept its
  link to that runner open until it quit, and that kept the runner from suspending. A runner that
  a chat runs on, or that a browser came back to, keeps its link.
