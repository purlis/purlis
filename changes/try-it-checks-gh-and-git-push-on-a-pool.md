### Added

- **Try it checks `gh` and `git push` on a pool's runner.** Once its chat starts, Try it runs a
  short check on the runner with your forge sign-in, a dry-run push to the first repository of the
  workspace, and says what it found on two lines. Nothing is pushed. A pool on a token
  connection, or a runner on an older purlis, says that it wasn't checked, and why (#8288).
