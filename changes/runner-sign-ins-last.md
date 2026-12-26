### Fixed

- **A sandboxed Claude Code chat stays signed in.** Every Claude Code chat on a pool's runner stopped
  at `/login` about eight hours after the pool's sign-in, because the sandbox refused the files Claude
  Code makes to renew it. It now renews, once for all chats on the profile. The same goes for chats on
  this machine whose profile is for sandboxed chats only. The fix is in the runner, so after this
  update purlis moves each Docker pool to a new runner. If a sign-in really ends, the window says so
  once for the pool and names the profiles to sign in again (#10438).
- **Update runner and Replace runner keep a pool's sign-ins.** When nothing on the old runner is left
  to finish or bring back, the sign-ins that can move are on the new runner by the time the press is
  done, not up to five minutes later. Before you press, the window says when they move and why they
  may wait (#10425).
- **A pool sign-in in a terminal is no longer cut off** when the pool's runner is updated, replaced or
  changed: the old runner stays until the sign-in ends. A tab left open afterwards does not keep it
  (#10428).
