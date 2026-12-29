# Amended 2026-12-25: a held commit joins only where its history is there, and a kept bundle is only its own work's

Amends §7 (code to the runner and back), after the amendments of 2026-12-19 (a first send is the
tip) and 2026-12-25 (chats that start together share one send). Issue #10463, and the second case
of #10440. The session protocol does not change.

**The problem.** git keeps the objects of a bundle it refuses. A tip one refused send left on a
runner was read as held, though nothing it stands on was there. A commit made on that tip, sent cut
after it, was then joined to it, and its branch's history on the runner ended in a commit that is
missing. A branch could also be moved onto such a tip with no bundle at all.

1. **A cut commit is joined to its parents only where they are there with all they stand on**, down
   to their first commit or to one recorded as cut. That is git's own check of a fetch
   (`git rev-list --objects <commits> --not --all`): what a ref of the repository reaches is there
   already, and the rest is walked, files included. Until then the commit stays recorded as cut.
   An update of the clone, which joins cut commits too and which no take waits on, never drops the
   record of a commit that is not there: a take records its cut before it brings the commit.
2. **No branch is moved onto a commit that fails that check**, nor onto what is no commit. Where
   the bundle did not carry the commit a ref names, and the runner does not have it with its
   history, the runner answers `missing_base` naming it, as it does for a bundle's own base. The
   send is then made again, cut beside what the runner holds and then whole, where before it was
   refused as `not_allowed`. The desktop still reads `not_allowed` to a send with no bundle as
   before, for an older runner. A move's take, the take of what came from the forge, and the
   desktop's own take of a runner's branches ask the same of a commit they are not sent.
3. **A clone's kept bundle is for the start that sends that clone with its checkout.** This narrows
   item 4 of "chats that start together share one send". Where such a send runs out of Longest
   code send and its bundle is kept, a start that waited to send the same goes on from it. One that
   waited to send a branch, or one ahead of a move or a move's own, cannot use it: it **ends as the
   other waiters with nothing kept do**, in that send's words and offering the same raise. It would
   otherwise send the same code from the beginning, and hold the slot from the start that can go on.
   So does a start of the same clone where the send that ran out had been made again whole, after the
   runner refused it with what it held left out: the next start begins with that first bundle again,
   which is not the one kept.
4. **A send is whole where it left nothing out**, not where the runner said it holds nothing. Where
   the runner holds only commits this clone does not know, the send carries all of it, so one that
   runs out of its time ends the starts that waited on it as any whole send does.

*Residuals, stated.* The check trusts what a ref of the repository reaches.

- A branch that stood on missing history before this change is not mended by it, nor by sending the
  whole history again, and a commit may still be joined to that history.
- A chat that points a ref of its own at a tip a refused send left makes the check pass for that
  tip. It can write to that repository already, so it gains nothing there, but the other chats that
  share the repository may then get a branch whose history is broken.

**Why not have a branch's send use the kept bundle.** It carries other refs, and the uncommitted
work of the clone's checkout, which a branch's send never takes to a runner.
