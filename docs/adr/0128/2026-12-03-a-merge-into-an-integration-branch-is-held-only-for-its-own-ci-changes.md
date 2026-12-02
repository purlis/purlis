# Amendment 2026-12-03: a merge into an integration branch is held only for its own CI changes

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8.3 (which
pushes touch CI files). Refs #8588, #8377.

## What was wrong

A CI file of a push's tip counted as a change when it differed from the default branch's tip, less
what the branch's own old tip on the forge had (#8377). A merge of `main` into an integration
branch (`m75-policy`, `phase-1-proven`), pushed as a new branch, carries that integration branch's
own workflows, which `main` does not have. The push was therefore held as "changes CI files". The
held act then makes one commit through the forge's REST API, which for such a merge is thousands of
`main`'s files: past `MOST_FILES`, so it was refused. Each such sync was a push the person had to
make from their own terminal (#8301, #8649, #8710).

## Decision

A CI file the tip holds **byte for byte, mode included, as a branch the push merged has it on the
forge now** is no change of the push's own, just as one the branch's old tip had is not
(`check_push_merged`). The branches that count are those `Quarantine::merged_tips` names:

- **the forge's own branch tips**, listed now (`ls-remote --heads` on the person's credential, at
  most `KNOWN_AT_MOST`), never named by a chat;
- **only those in the tip's history and not in the default branch's tip** (one `git rev-list tip
  --not <default tip>`). A tip already in `main` is an older `main`, whose CI files #8377 holds.

The forge's branches are listed only for a push the plain check would hold, and each merged tip
costs one tree diff, never a process per file.

## Still held

- A CI file that matches neither the default branch's tip nor any merged branch's tip: a conflict in
  a workflow resolved by hand, or a follow-up commit that edits one.
- A merge of a branch the forge does not have: its tip is advertised by no one, so nothing is
  excepted.
- A merge of an integration branch that has moved on since: its tip on the forge is no longer in the
  push's history, so nothing is excepted, and the chat merges again.
- A forge that does not answer the listing: nothing is excepted.

## What it does not change

`MOST_FILES` still bounds a **held** push, because the held act makes one commit on its base and
cannot replay a merge. A merge whose own resolution changes a workflow is held, and then refused as
more files than purlis sends, so the person still pushes it with git. What changes is that a merge
with no CI change of its own is not held at all and goes on as an ordinary push.
