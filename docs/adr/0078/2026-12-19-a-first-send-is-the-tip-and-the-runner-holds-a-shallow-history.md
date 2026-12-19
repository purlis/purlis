# Amended 2026-12-19: a first send is the tip, and the runner holds a shallow history

*Built by #9929* (map #7180). It amends the amendment of 2026-10-20 (code moves as git bundles),
those of 2026-12-16 (history a forge serves may come from the forge) and 2026-12-17 (a pool's code
limits bound a forge fetch too), and the fetch's offer of 2026-12-18. It changes the session
protocol, so it says what 1.118 adds.

**Why.** A first send carried a repository's whole history. purlis's own clone holds about 4 GB
of it: a send of 2550 MiB ran out of its time after 574 s on a remote pool, and the forge's whole
history was ended past 3200 MiB. The branch's tip alone, cut by git at depth 1, is a bundle of
998 MiB, 39 % of the whole. 1062 MiB of the tip's 1212 MiB of files are story screenshots
(#9630).

1. **A send that leaves nothing out is the tips alone.** Where a send to a runner of 1.118 or
   later stands on nothing the runner holds (a first send, a runner that holds nothing of the
   repository, or a send made again whole after a refusal), the desktop does not bundle the clone
   itself. It fills a repository apart, in the send's scratch folder, with `git fetch --depth=1`
   from the clone, of exactly the refs the send names, and bundles that repository. Each tip goes
   with its files whole and none of its history. The commits git cut there, its own `shallow`
   file, go with the send as `shallow` (`take_code`, 1.118). A runner before 1.118 is sent the
   history whole, as before.
2. **The runner records the cut as git records one.** Before it takes a bundle whose send names
   `shallow`, the runner's host adds each named commit it does not hold yet to the repository's
   `shallow` file: written as git writes it, under git's own lock `shallow.lock`, and renamed into
   place. The git folder is held open without following a link, and the lock, the file and the
   rename are all reached from it, so nothing is written through a link standing in for any of
   them. The file as it stood is read while the lock is held. A send names at most
   `MOST_SHALLOW` (64) commits. git then checks the bundle against that file as it checks any
   shallow clone's fetch: a bundle that does not carry a named commit and all its files is
   refused, nothing is taken, and the file is put back as it was. After a good take, each cut
   commit whose parents the repository now holds is dropped from the file, so a later whole send
   fills a cut history in.
3. **A later send stands on the tip.** What the runner holds is asked and left out as before
   (2026-11-29). A send the runner refuses for a base it lacks, because the history it needs lies
   below the cut, is made again as item 1 says, never as the whole history.
4. **The offer reaches the cut.** Each commit the runner holds without its parents is a tip this
   desktop sent it, and is noted under `refs/purlis/sent-to/<pool>/` (2026-12-18). A fetch from a
   pool the workspace runs on now offers those notes too, as a fetch from a pool it left already
   did. The runner then cuts its bundle against a commit it holds, and rules 1 to 3 of 2026-12-18
   stand as written: a bundle that reached below the cut would carry a commit without its
   parents, which rule 2's check refuses.
5. **The forge is fetched at depth 1.** Every want is fetched into the quarantine with
   `--depth=1`, so the pool's `codeSize` measures the tips' files and not the forge's whole
   history. That includes a want whose history parts from one already held, which a plain
   fetch would bring down whole. What is held still bounds what the forge sends. git cuts the
   new tip even where its parents are held, so after each fetch a cut commit whose parents the
   quarantine holds is dropped from its `shallow` file, as item 2 drops one in a clone. The
   quarantine keeps the `shallow` file git writes there; a link in its place, or in any other
   place, still makes the repository again from nothing. Only the quarantine's own fetches cut
   it: a base is taken from the clone without `--update-shallow`, so a base the clone holds cut
   is not taken, and the forge sends it instead. The bundle from the quarantine to the clone
   names, as item 1's do, the commits the quarantine holds without their parents that it carries,
   and the clone records them as item 2 says.
6. **A cut-off send resumes from its last byte**, as it did (2026-12-16: the desktop keeps the
   bundle, the runner keeps what came). git has no resumable transfer of its own, and the bundle
   is the unit both ends already keep and hash. The cut is git's own answer for the same refs, so a
   send of the same work again names the same `shallow` commits and goes on from where the kept
   bundle stopped.

**What the runner's chat sees.** A shallow clone: `git log` stops at the commit sent, and
`git blame` and a merge base below it are not there. Deepening it on demand is #9934. Measuring a
workspace's first send in pool setup, and offering the forge to a server pool, is #9935.

*Residual, stated.* A runner that already holds a commit's parents but not the commit, and is
sent it in a send made whole (item 3), records it as cut and stops showing the history below it,
though it holds it. Nothing it takes or gives is wrong for that; it shows less.
