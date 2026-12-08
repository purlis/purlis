### Fixed

- **purlis no longer loses its seal key in rare keyring failures.** Off macOS, purlis no longer
  deletes and remakes its seal key to check who owns it, because no keyring there tells one
  program's item from another's. A key that only purlis's memory still holds is kept when
  another program's item is where it goes, and a new key a press had waiting is kept when its
  own check could not put it back. Make a new key and accept is no longer stopped by an old,
  empty list of replaced projects that macOS will not delete. In Settings › Project › Policy, a
  slower read of the policy can no longer overwrite what a press answered.
