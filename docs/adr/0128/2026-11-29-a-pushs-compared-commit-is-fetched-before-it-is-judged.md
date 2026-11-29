# Amendment 2026-11-29: a push's compared commit is fetched before it is judged

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8.3 (what decides
a CI-file push), and the amendment of 2026-11-23, "a push's base is read through a cache each push
tops up". From #8243.

## What was wrong

A held CI-file push was refused with "A push that may change CI files is refused, because its
changes could not be shown: purlis could not compare the push with 9273248024c7: the clone has no
commit 9273248024c7: fatal: Not a valid object name …". The gate reads a push in a quarantine that
holds the base and the default branch's tip as the gate read them. The ask, and each press, read
the default branch's tip from the forge again. When main had moved on in between (the merge queue
lands every few minutes), that newer tip was not in the quarantine, and the check refused at once.
The refusal said the push "may change CI files", which nobody had looked at, and carried git's own
`fatal:` line. A press that hit it ended the ask, so each try left one more Notice whose only way
out was Dismiss.

## Decision

- **A compared commit the quarantine lacks is fetched first** (`Trees::compared`,
  `heldact::FetchingTrees`): the default branch's tip, or the branch's tip on the forge, fetched
  through the repo's object cache with the route's own credential, as the gate fetches the base.
  Only a commit the forge reported is ever fetched. The pushed tip never is: its objects are the
  chat's pack alone.
- **A fetch that fails refuses as a push purlis could not check** (`PushCheck::CannotCheck`,
  `Refused::CannotCheck`): "purlis could not check this push for CI files, because it could not
  fetch the forge's commit … to compare with. Nothing was sent: push again in a minute, which reads
  it again." Git's words go to the log. It is still a refusal: nothing is sent and nothing is let
  through.
- **A press that could not check leaves the ask waiting.** Its refusal shows on its row, and
  pressing again is the retry. No ended-ask Notice is made for it, so tries do not stack.
- **What is compared is unchanged.** A push is still judged against the default branch's tip now,
  less what the branch had on the forge already (the amendment of 2026-11-22, #7361), never against
  the merge base. A branch on the forge that is behind main's workflow change and touches no CI
  file is not held. A new branch cut from a main older than a workflow change is still held: its
  CI files are not main's, and the merge base would let a stale base's CI files through.

## Consequences

A push read just before main moves is judged on its real diff, at the ask and at the press, at the
cost of one small fetch. A branch that is behind main after the fetch is refused as behind (#7690),
which names its remedy.
