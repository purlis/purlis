# Amended 2026-12-23: a runner is told what a chat's branch was cut from

Amends §7 (code to the runner and back), after the amendment of 2026-12-19. Issue #10313.

**The problem.** The desktop sent a branch folder's branch, never the base it was cut from. The
runner's clone is cut to its tips and holds no `origin/main`, so `purlis worktree update
--fetch-only` there asked for the folder's own branch alone, said it had fetched `origin`, and
left no ref the chat could merge.

1. **The base crosses with the branch folder**: the name recorded for its branch, `origin/main`
   say, never a path. The runner records it for that branch where it has none recorded, so a base
   the chat has since moved its branch onto there is kept. A name git takes for no branch is not
   recorded, and the chat starts all the same.
2. **A fetch in a branch folder with no base recorded asks for the remote's default branch** as
   well as the folder's own. That is also what a runner does for a desktop too old to say a base.
3. **A fetch says which branches it brought**, as the folder reads them (`origin/main`). One the
   remote does not have is not said to be fetched.
4. **`<remote>/<branch>` names the remote's branch in a clone cut to its tips**, as it does in a
   whole one, where the clone does not hold it yet.

**What stays.** The runner's host fetches, merges and pushes, through the chat's own forge route.
The chat's sandbox still writes no `.git`.
