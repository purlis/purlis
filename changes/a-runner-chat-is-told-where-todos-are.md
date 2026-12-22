### Fixed

- **A chat that types `purlis todo` or `purlis memory` is told where they are.** Neither is a
  command: purlis names `purlis workspace todo`, `purlis recall` and `purlis workspace remember`,
  and the chat tools that do the same, instead of saying it can't reach the app's built-in
  extensions.
- **A commit made on a pool's runner says so.** Its note said signing wasn't set up "on this
  Mac". It now says the commit was made on the pool's runner, which never signs.
