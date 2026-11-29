# Amended 2026-11-29: a reconnect asks the runner what code it holds

**Built by #7866** (map #7180, M79) on §7 and the amendment of 2026-10-20 on code moving as git
bundles. It is Q6 of the steward's resolution of #7186 (T6), decided under the operator's
delegation. It changes the session protocol, so it says what 1.100 adds.

Until now the window kept, in memory, what a runner held of each repository after its last send
there, and left those commits out of the next. A hold of the project again (a re-link the runner
did not carry over, a runner made again, a start after the link was down) forgot all of it, so
the next start sent every repository whole, though the runner kept its folders on disk.

1. **The window asks, it does not assume.** Where the window does not know what a runner holds
   of a repository (the project was held again, the app started, or the last send there failed),
   it asks the runner before its next send there: `heads_held`, the branches and snapshots the
   runner holds of that one repository, as a take there would answer them (session protocol
   1.100). The send leaves out every commit named, and that is all a send carries of the
   repository it already has. It is one quick call per repository a send touches, never the
   fresh runner's whole look (`repos_held`), which walks the runner's home.
2. **A wrong claim fails safe.** A bundle names its prerequisites by hash, and git on the runner
   refuses one whose prerequisites it lacks. Every send that left anything out and was refused is
   made again whole, the send before a start, the send ahead of a move and the move itself alike.
   A runner that cannot say what it holds (one before 1.100, or one that does not answer) is sent
   the repository whole, as before. What the runner names is used only to leave commits out:
   nothing the runner says is trusted as what it holds beyond what git checks.
3. **The same uncommitted work is the same snapshot.** A snapshot of uncommitted work is dated as
   the commit it is on, so the same work makes the same commit each time and a send of work the
   runner holds is empty. A snapshot made with another date than before was a new commit at
   every send, so a start re-sent uncommitted work the runner already had. The snapshot's commit,
   which ran with no deadline before, now has one of its own: 60 seconds (`SNAPSHOT_WITHIN` in
   `codelink`), since setting its dates runs git through the timed call. It writes one commit of
   a tree already written, so a git that takes longer is stuck, and the send is refused,
   saying so, rather than held up.
4. **Only the window asks, relayed for it**, as with `clones_of` and `repos_held`: `heads_held`
   is the `code` power, and a runner answers it only for a project it keeps itself.

What is remembered stays in this run of the app only, in memory, as before: it names no store and
no tier (ADR 0069).
