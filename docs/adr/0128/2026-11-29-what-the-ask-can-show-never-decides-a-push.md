# Amendment 2026-11-29: what the ask can show never decides a push

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8.3 (what decides
a CI-file push and what its Ask shows). From #8275.

## What was wrong

The person approved a held CI-file push. It then failed with "the forge did not do it:
app/src-tauri/src/lib.rs cannot be read within the push's size: git's answer is more than 41745
bytes, more than purlis can show". The limit that fired was the push's send budget (4 MiB of whole
file contents, every changed file, CI file or not), not the Ask's. But git's read cap worded every
limit as "more than purlis can show", and the press called every failure of the push the forge's.
Separately, a CI file whose patch did not fit the Ask's 256 KiB was refused outright, so the
size of what could be drawn decided the act.

## Decision

- **Which files are CI files is read from the tree entries, whatever their size.** Only the CI
  files' patches are read for the Ask, all at once where they fit its 256 KiB.
- **Where they do not fit, the smallest files are shown first** (review round 2, F1). The order is
  the size of each file at the base and at the tip together (`git ls-tree -l`), never the path's
  order and never the line count, which a single long line defeats. The longest run of the
  smallest files that fits is found by halving, so git is asked for a patch at most one time
  more than the halvings of the list, never once per file (F2). A CI file goes unshown only when
  it is larger than every one shown, so a large file a chat adds never hides a small change.
  This is the person's ruling Q340.6: a CI file too large to show may be approved unseen, but
  only when the file itself is large.
- **The CI files' row is held to its length before any patch is read.** That also bounds how
  many CI files a push can have.
- **A CI file too large to show is still held**, never refused for its size and never passed. The
  Ask names it in a "CI files not shown" row, right after the "CI files" row (Q340.6):
  "`<path>`: +A / −R lines, too large to show here. Read it at the new tip before you approve:
  approving pushes it unseen". A file the push removes reads "`<path>`: removed, −R lines, too
  large to show here. Approving removes it unseen", and is never pointed at in the tip. The
  counts and removals come from `git diff-tree --raw --numstat`. A file that git counts as binary is refused, as before, and so
  is one whose lines purlis could not count.
- **Every changed file is recorded with its counts** (`CiDiff::changes`: path, lines added and
  removed, whether it is a CI file, whether its lines are shown), the data the summary of #8274
  draws.
- **What purlis sends is its own limit, said as one**: up to 200 files and 32 MiB of content
  (was 4 MiB). A push past it is refused as "purlis did not send the push: … more than purlis
  sends through the forge's API" (`PushError::NotSent`, `NotDone::NotSent`). The forge was asked
  nothing, so its name is not in the sentence. A push past 200 files is refused before the
  person approves it. A branch that moved from the base the Ask showed, and a branch name git does
  not allow, are refused as purlis's too. Every such cause is permanent for that tip, so the Ask
  ends.
- **Every changed path is checked**, not only the CI files': one that is not text, or that holds
  a control character or one that draws nothing, refuses the push, so #8274's summary never draws
  it raw.

## Consequences

The person can approve a CI change they were not shown in full, and the Ask says so in words.
Until #8274's "Open diff" lands, reading such a file means opening it at the new tip.
