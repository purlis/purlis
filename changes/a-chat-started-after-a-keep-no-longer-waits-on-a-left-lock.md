### Fixed

- **A chat or a keep started right after a profile keep on a pool's runner no longer waits up
  to 10 s.** After each keep, purlis asks Claude Code's `auth status` whether the profile is
  signed in, and Claude Code 2.1.332 often exited from it with its lock on the state file still
  in place, so the next chat or keep on that profile waited for the lock to turn stale. The
  check now runs while purlis holds that lock, so Claude Code makes none of its own to leave, and
  the answer is the same. The same applies to the check on the desktop (#8057).
