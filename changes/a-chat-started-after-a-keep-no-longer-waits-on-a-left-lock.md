### Fixed

- **A chat or a keep started right after a profile keep on a pool's runner no longer waits up
  to 10 s.** After each keep, purlis asks Claude Code's `auth status` whether the profile is
  signed in. Claude Code 2.1.332 saves its first-run marks into the profile's state file as it
  starts, and in our runs it exited every time with its lock on that file still in place, so the
  next chat or keep on the profile waited for the lock to turn stale. The check now runs while
  purlis holds that lock, so Claude Code makes none of its own to leave, and it gives the same
  answer. The same check on the desktop works the same way (#8057).
