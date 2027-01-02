# A line that holds a merge is merged, and what was settled is kept, 2026-12-28

Amends
[ADR 0051](../0051-the-app-saves-the-plane-and-each-repo-by-a-mode-the-project-declares.md) and its
note of [2026-11-09](2026-11-09-resolve-runs-in-a-folder-off-to-the-side.md), for #10581. That note
says a replay made off to the side picks what `git rebase` picks: no merges. In a push-mode
project the commit that settles a conflict is a merge, so a replay left it out and asked for the
same files again.

- **Where the project's own commits hold a merge, the whole line is merged with the target**, as
  one merge commit, and no commit is replayed. A line with no merge is replayed as before.
- **A save made here while a resolve is open may change the lines that were settled.** Continue
  then keeps the settled merge as a commit and merges it with that save. Where the two conflict,
  the resolve folder is made again for that conflict alone, and the project does not move.
  *Rejected:* asking for Abort and a new Resolve, which threw away what was settled.
- **Such a folder is never made again from the remote's newer commits**, even when nobody has
  edited it, since it holds what was settled. It is said to be out of date, and Continue brings the
  newer commits in after it.
