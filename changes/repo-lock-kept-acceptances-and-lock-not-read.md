### Added

- **Every lock acceptance you keep, listed, with Withdraw all.** Settings › Project › Repo locks
  now lists every gap you accepted for each repo, with when, including ones the lock no longer
  reads because the ruleset changed or a deploy key went. Withdraw all takes them all away.
- **Lock not read, on a chat's pane head.** Where purlis could not read the lock of a repo the
  chat works in (your sign-in is not an admin there, for one), the pane head says Lock not read,
  with the reason on its tooltip, so a missing warning never reads as locked.

### Changed

- **One lock read per repo when chats start together.** After a restart, chats on the same repo
  wait for one read of its lock from the forge instead of each making its own.
