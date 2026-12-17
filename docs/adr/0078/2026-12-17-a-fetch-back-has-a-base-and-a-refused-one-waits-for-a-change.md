# Amended 2026-12-17: a fetch back has a base from the first, and a refused one waits for a change

*Built by #9793.*

A fetch from a pool the workspace does not run on tells the pool only what came back from it
(#4590), so it learns of nothing made here since. At the first fetch nothing had, and the runner
bundled its whole history: past 1 GiB that was refused, at every focus of the window, and the
commit a dispatch made there never came home.

1. **What this desktop sent the pool is a base too.** Each send that lands notes the branch tips
   it carried under `refs/purlis/sent-to/<pool>/`, and the marks of branches that run or ran there
   count as well. A fetch from a pool offers only what was sent there, so #4590's rule stands.
   With nothing recorded, it offers nothing.
2. **A note goes** once a later send's commit reaches it, once every runner of the pool has
   answered a fetch, or as the pool is removed or forgotten. No other send drops it, so work made
   on a branch rewritten since still has its base.
3. **A fetch refused as too large is not asked again while both ends hold the same commits.** A
   runner that can't say what it holds is asked again after an hour.
4. **The person is told once per repository**, by a Notice in the Inbox that says what saves the
   work and what clears the Notice. It is not said once the runner or the pool is gone, or the
   repository is no longer here.
5. **The bound stays 1 GiB for every pool.** A refusal names the bound where this machine's own
   reading hit it, and otherwise says it is the runner's word. The pool's "Largest code sent to a
   runner" is for what it is sent: moving the bound on what a runner gives would be a change of
   the session protocol.
