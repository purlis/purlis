### Fixed

- **The sandboxed chat's git guards refuse a line they cannot read.** The guard for git on the
  project's own repository, and the guard for `git add` and `git commit` in a branch folder,
  now refuse a line they cannot split into commands (a quote never closed, a trailing
  backslash) where it may name git or holds a `$`, and say how to write it so it can be read.
  A commit or pull request message whose body lines only stop the line splitting is read
  without them, each on its own, and is not refused for them.
