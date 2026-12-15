# Amended 2026-12-14: a chat in a branch folder stands in it on the runner too, and the runner commits there

Amends §7 (code to the runner and back). Issue #9608.

1. **The start names the branch folder** (session protocol 1.111). For a chat whose folder is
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
4. **The desktop fast-forwards the branch as it fetches**, under the guards of the person's
   ruling of 2026-10-27 on work coming back: only from a runner shown to be their own (a Docker
   pool on this machine's own engine). A branch is moved only by the pool it was sent to, and
   once its chat has closed, only by the next fetch that every runner of the pool answers. A deletion of a file that runs
   here is held like a change to one, and names are read as a file system that ignores case
   reads them. It moves only a branch that was sent this way, that a work
   tree here is on, that the runner's is ahead of, and with nothing committed, staged or changed
   here since. Commits that change a file a tool here runs or reads as settings, or add a link,
   are not written: naming them on a chat's tab, as Move here does, is not built for a fetch.
   Nor are commits that add a file where one already is here, an ignored one included, which
   git would write over. What is not moved stays under `refs/remotes/<pool>/`.
