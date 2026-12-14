# Amended 2026-12-14: a chat in a branch folder stands in it on the runner too, and the runner commits there

Amends §7 (code to the runner and back). Issue #9608.

1. **The start names the branch folder** (session protocol 1.110). For a chat whose folder is
   `.worktrees/<repo>/<piece>`, the desktop sends that folder's branch beside the workspace's
   clones, and the runner's host checks it out in the same place and starts the chat there. A
   runner too old to do it starts no such chat.
2. **The runner's clone gets the person's commit name and email, and the clone's `origin`**, as
   an https address with no sign-in in it, so the chat's `gh` and `git fetch` name the
   repository. It holds no credential: what reaches the forge still goes through the chat's
   route (ADR 0128).
3. **The runner's host makes that chat's `purlis worktree commit`**, with the core code the app
   commits with on the person's machine, rather than asking the window. The commit is not signed:
   the signing key never leaves the desktop.
4. **The desktop fast-forwards the branch as it fetches**, where the branch was sent this way,
   the runner's is ahead of it, and nothing was committed or changed here since. Otherwise the
   runner's commits stay under `refs/remotes/<pool>/`.
