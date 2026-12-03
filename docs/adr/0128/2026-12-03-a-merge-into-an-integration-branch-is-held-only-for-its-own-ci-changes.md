# Amendment 2026-12-03: a merge into an integration branch is held only for its own CI changes

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8.3 (which
pushes touch CI files). Refs #8588, #8377, #8715, #8728.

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

- **the branches whose rules stop a direct push and the branch's creation**, read now on the
  person's credential (`HeldForge::protected_tips`, #8728):
  - **GitHub:** of the branches `branches?protected=true` lists, those whose
    `rules/branches/<branch>` include a `pull_request` rule (require a pull request) or an
    `update` rule (restrict updates) **and** a `creation` rule (restrict creations), or, failing
    that, whose classic `branches/<branch>/protection` restricts who pushes (`restrictions`)
    **and** blocks creations (`block_creations.enabled`);
  - **GitLab:** of the branches whose `protected` is true, those that `protected_branches` gives a
    rule of **their own exact name** letting only maintainers (40) or no one (0) push **and
    merge** (`push_access_levels`, `merge_access_levels`), and unprotect where the rule lists
    `unprotect_access_levels` (absent, GitLab keeps it to maintainers), each by role alone (no
    named user, group or deploy key), and that **no wildcard rule matches**. Merging counts
    because a user allowed to merge may create the protected branch through the API or the UI,
    as one allowed to unprotect may lift the rule (#8737). GitLab
    grants the most permissive of the rules that match, and a chat's new branch may match the
    same wildcard. GitLab reads one page of 100 rules: a full page may hide a wildcard rule past
    it, so it vouches for nothing.

  Being "protected" is not enough. GitHub counts a branch as protected when any ruleset matches
  it, a `~ALL`, `*` or `release/*` pattern included, and GitLab when any wildcard does; protection
  that only forbids deleting or force-pushing a branch, or only requires checks, stops no push
  either. Under such rules a chat could push `release/x` at `main` plus a trivial commit, wait for
  `main`'s workflows to change, then merge `release/x` and put the old workflows back, vouched
  for. **Nor is stopping a push enough on GitHub.** `rules/branches/<branch>` answers with the
  rules of every ruleset that matches the branch, and purlis does not read which ruleset matched
  it, by name or by pattern. A `release/*` or `~ALL` ruleset requiring pull requests therefore
  answers the same for `release/x`, which a chat may make itself while its CI files equal
  `main`'s (#8728 round 4); and a branch deleted and made again under its old name keeps the rules
  of the old one. A `creation` rule (classic: `block_creations`) is what keeps the branch one only
  the person made. At most one page of 100 branches. A branch whose rules the forge does not show (an error,
  a missing permission) vouches for nothing, and a forge that does not list its branches or
  rules, or cannot say (no adapter for it), vouches for nothing at all;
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
- **A branch the forge does not protect** (#8715), **or protects without stopping a direct push
  and its creation** (#8728): rulesets requiring pull requests that let the branch be made (a
  `release/*` or `~ALL` pattern's included), classic protection without blocked creations,
  deletion-only protection, a GitLab wildcard. A stale branch cut before `main` fixed a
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

Only a branch whose rules stop a direct push vouches. For a merge of `main` into an integration
branch such as `m75-policy` or `phase-1-proven` to go on without the person, **the person sets on
that branch**:

- **GitHub:** a ruleset targeting it that **requires a pull request before merging** (or
  **restricts updates**) **and restricts creations**; or classic branch protection that
  **restricts who can push** with **"Restrict pushes that create matching branches"** on. A ruleset
  that only forbids deletion or force pushes is not enough, and neither is one that requires pull
  requests but lets the branch be created.
- **GitLab:** a protected branch rule of the branch's exact name with **Allowed to push and
  merge** set to Maintainers or No one, by role and with no user, group or deploy key, and
  **Allowed to unprotect** (where the plan has it) left at Maintainers; and no wildcard rule that
  also matches it.

purlis reads which rules apply, not who may bypass them: a ruleset's bypass list, or classic
protection without "Do not allow bypassing the above settings", is the person's to keep to people.

Without that, a merge of `main` into it is held as before. A branch so ruled that has gone stale
still vouches for its own workflows: those rules are the person's word that the branch's content
arrived through them.

## What it does not change

`MOST_FILES` still bounds a **held** push, because the held act makes one commit on its base and
cannot replay a merge. A merge whose own resolution changes a workflow is held, and then refused as
more files than purlis sends, so the person still pushes it with git. What changes is that a merge
with no CI change of its own is not held at all and goes on as an ordinary push.
