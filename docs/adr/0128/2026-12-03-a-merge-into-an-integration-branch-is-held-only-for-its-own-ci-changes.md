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

Where **one protected branch the push merged** holds every CI file the push would otherwise be
held for, byte for byte and mode included, and lacks every one the push deletes, those files are
no change of the push's own, just as one the branch's old tip had is not (`check_push_vouched`,
`check_push_merged`). The branches that count are those `Quarantine::merged_tips` names:

- **the branches the forge protects**, read now on the person's credential
  (`HeldForge::protected_tips`): GitHub's `branches?protected=true`, which covers branch
  protection and rulesets, and GitLab's branches whose `protected` is true, wildcard rules
  included. At most one page of 100. A chat cannot make a branch protected by pushing it, so it
  cannot leave a branch behind and have it vouch later. A forge that does not answer, or cannot say
  (no adapter for it), vouches for nothing;
- **only those in the tip's history and not in the default branch's tip** (one `git rev-list tip
  --not <default tip>`). A tip already in `main` is an older `main`, whose CI files #8377 holds.

**One branch vouches for all of them, or none is vouched for.** A workflow taken from one branch
and another from a second makes a tree neither has, so it is held whole.

The forge's protected branches are read only for a push the plain check would hold **or refuse**: a
merge with more CI files than the ask can name (`MOST_ROW`) is refused for their number before any
is vouched for, and is looked at again. Each merged protected tip costs one tree diff, never a
process per file. A run of `check_push_merged` that vouches for nothing leaves the first verdict as
it was.

## Still held

- A CI file that matches neither the default branch's tip nor the one protected branch that holds
  the rest: a conflict in a workflow resolved by hand, or a follow-up commit that edits one.
- **A branch the forge does not protect** (#8715). A stale branch cut before `main` fixed a
  workflow, still on the forge and never merged, could otherwise be merged (`git merge -s ours`)
  and its older workflows put back, or a workflow `main` added and it predates deleted, with no
  ask: that undoes `main`'s fix.
- **Workflows of two branches mixed** (#8715).
- A merge of a branch the forge does not have: no forge names it as protected, so nothing is
  excepted.
- A merge of a protected branch that has moved on since: its tip on the forge is no longer in the
  push's history, so nothing is excepted, and the chat merges again.
- A forge that does not answer the listing: nothing is excepted.

## What it leaves to the person

Only a branch the person protects vouches. An integration branch such as `m75-policy` that has no
protection or ruleset on the forge vouches for nothing, and a merge of `main` into it is held as
before. Protecting it, even with a ruleset that only forbids deleting it, is what lets such merges
go on. A protected branch that has gone stale still vouches for its own workflows: protection is
the person's word that a branch's content is theirs.

## What it does not change

`MOST_FILES` still bounds a **held** push, because the held act makes one commit on its base and
cannot replay a merge. A merge whose own resolution changes a workflow is held, and then refused as
more files than purlis sends, so the person still pushes it with git. What changes is that a merge
with no CI change of its own is not held at all and goes on as an ordinary push.
