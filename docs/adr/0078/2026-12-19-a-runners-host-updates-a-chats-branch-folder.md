# Amended 2026-12-19: the runner's host updates a chat's branch folder, as it commits there

Amends §7 (code to the runner and back), after the amendment of 2026-12-14. Issue #9923.

1. **The runner's host runs that chat's `purlis worktree update`**, every step of it (start,
   merge, continue, abort, and `--fetch-only`), with the core code the app runs for a chat on
   the person's machine, rather than asking the window. The host holds the folder's git data,
   which the chat's sandbox may not write, so the sandbox rule stays the same on a runner as on
   the desktop: a chat writes no `.git` of its own, and its own `git fetch` stays refused.
2. **Only through the chat's own forge route** (ADR 0128), read from the environment the chat's
   start was composed with, as `purlis change push` reads it in a chat. A start that wired no
   route, or one git cannot use, is refused its update with nothing run, in the sentence the
   app says on the person's machine. The host's own git credentials are never used for it.
3. **What the update commits is made as the person its start named**: the commit name and
   email the desktop sends with the branch folder (amendment of 2026-12-14, point 2), as the
   app's git for a chat commits as the operator.
4. **A chat the runner's host confined is judged as sandboxed**, whatever the runner's project
   says of a sandbox, for its update and for its commit alike: a rebase or merge that would
   write a file its sandbox denies does not start.
5. **A step that moved the branch tells the window to fetch**, as a commit made there does
   (amendment of 2026-12-17). A fetch alone, or an abort, tells it nothing.
6. **The window's refusal never sends the chat back to the command it ran.** An update that
   reaches the window came from a folder the runner did not make, or from an older runner's
   purlis, and the refusal says so.
