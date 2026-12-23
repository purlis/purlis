### Fixed

- **A sandboxed chat on Linux, a runner's included, can use crates that ship a `.vscode` folder.**
  The chat's sandbox refused that name everywhere, so cargo could not unpack crates such as
  `bit-vec` and the build stopped with "Permission denied". Such names are now written where cargo
  unpacks crates in the project's own cache. They are still refused in your project and its branch
  folders, and nothing is moved between the two. The Inbox names a link in your project that leads
  there (#10320).
