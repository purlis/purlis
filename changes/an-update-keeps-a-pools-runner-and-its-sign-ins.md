### Changed

- **An update of purlis keeps a Docker pool's runner, and the sign-ins on it.** Before, every
  update made the pool a new runner with an empty home, so a chat on the pool asked you to sign
  in again. Now the runner stays while it still works with your version of purlis, and the
  pool's row in Settings says when a newer runner image is available, with **Update runner** to
  move to it. A pool moves on its own only when a new version of purlis needs a newer runner
  (#10066). The first update after this one still moves each pool once.
