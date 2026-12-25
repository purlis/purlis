# Amended 2026-12-25: chats that start together share one send of the code

Amends §7 (code to the runner and back), after the amendments of 2026-11-01 (a send of code follows
its pool's limits) and 2026-12-19 (a first send is the tip). Issue #10411. The session protocol
does not change.

**The problem.** Four chats dispatched within a minute to a fresh runner each sent the same 1086 MiB,
at about a quarter of the link each. All four were headed past the pool's 20-minute Longest code
send, where one send alone took about 7 minutes. Only the project's own repository took turns: a
workspace's clones and a chat's branch did not.

1. **One send of a repository to a runner goes at a time**, a start's, one ahead of a move and a
   move's own alike, whichever of the desktop's windows or links it goes over. Any other waits, then
   asks the runner what it holds, or knows it from the send before, and sends its difference.
2. **A start that waits says so**: the step `code_wait`, with how much of the send it waits on has
   gone, its rate and about how long is left. Its own Cancel ends its wait, and the send goes on.
3. **Longest code send holds for the send, never for the wait.** A send's time starts once it is
   its turn and what the forge had is fetched.
4. **A whole send that runs out of that time ends the starts that waited on it only where nothing
   of it is kept**, in its words and offering the same raise. That is a branch's send and one ahead
   of a move, whose bundles are never kept, and one too large to keep: each start would otherwise
   send the same code from the beginning and run out in turn. The project's own repository and a
   clone sent with its checkout keep theirs (2026-12-16), so the next start goes on from what the
   runner has of it. So does the next after a send that ended any other way, one that carried a
   difference alone, or a move, where a start would send its tip cut.
5. **A sibling branch goes cut beside what the runner holds.** This replaces the second sentence of
   item 3 of 2026-12-19 ("A send the runner refuses for a base it lacks … is made again as item 1
   says"). A runner that holds one branch's tip cut holds none of the history a sibling branch
   shares with it, so that send went whole again. It now goes first as the sibling's tip, cut, less
   the files of the commits the runner holds, and whole only where that is refused too, or where the
   runner lacks a commit it said it held. The desktop bundles it from a repository apart that
   borrows the clone's objects, so nothing of the clone is copied. The bundle names no prerequisite:
   git's own check, as the runner takes it, refuses one whose left-out files are not there, and
   nothing moves. git keeps the commits such a refused bundle carried, so a cut is recorded for a
   commit the runner holds without its parents too: else the whole send after it is refused.

**What stays.** The runner still orders takes of one repository itself (2026-12-16): two desktops
do not see each other's turns, and each may still send whole.

*Residual, stated.* A sibling's send is refused once before it goes beside what the runner holds, as
the desktop is not told which of the runner's commits are cut. That first bundle carries the
commits between the two branches, never the whole.
