# Amended 2026-12-17: a fetch back has a base from the first, and a refused one waits for a change

*Built by #9793.*

A fetch from a pool the workspace does not run on tells the pool only what came back from it
(#4590), so it learns of nothing made here since. At the first fetch nothing had, and the runner
bundled its whole history: past 1 GiB that was refused, at every focus of the window, and the
commit a dispatch made there never came home.

1. **What this desktop sent the pool is a base too.** Each send that lands notes what the runner
   says it then holds under `refs/purlis/sent-to/<pool>/`, and the marks of branches that run or
   ran there count as well. The pool has those commits already, so #4590's rule stands.
2. **Where nothing here records a send, the runner's own heads are the base**: of the commits the
   runner itself names, it is told which this repository holds. It learns nothing it did not say.
3. **A fetch refused as too large is not asked again while both ends hold the same commits.** A
   runner that can't say what it holds is asked again after an hour.
4. **The person is told once per repository**, by a Notice in the Inbox with what to do.
5. **The bound stays 1 GiB for every pool**, and the refusal names it. The pool's "Largest code
   sent to a runner" is for what it is sent: the runner's own bound on what it gives does not read
   it, and moving that would be a change of the session protocol.
