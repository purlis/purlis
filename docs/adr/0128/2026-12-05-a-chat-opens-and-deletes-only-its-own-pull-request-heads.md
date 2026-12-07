# Amendment 2026-12-05: a chat opens, and deletes by a merge, only its own pull request heads

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8 (what the
route lets a chat write) and D8.1 (a merge is a held act), and extends the lineage of
`2026-11-24-a-parent-pushes-its-ended-childs-branch.md` to the one delete a forge makes after a
merge. It serves ADR 0125, amended 2026-11-27, §5: ownership of a branch moves only by hand-over
or the person's press. Refs #7848 (items 1 and 2), #9099.

## What was wrong

- **A chat could open a pull request from any branch** of its repo, another chat's included,
  and on GitLab ask the forge to delete that source branch once merged.
- **Under `guards.merge` = `log` or `off` a pinned merge was carried whatever its head was.** A
  forge deletes a pull request's head once merged where it is told to: GitHub's repository setting
  *Automatically delete head branches* (`deleteBranchOnMerge`), GitLab's merge request flags
  (`forceRemoveSourceBranch`, `shouldRemoveSourceBranch`) and a GitLab merge's own
  `should_remove_source_branch`. A deleted branch ends its owner's record
  (`forge-created-branches.jsonl`), so the merging chat could then make the name again and own it:
  ownership moved by neither hand-over nor press.

## Decision

1. **A pull or merge request is opened only from a head the chat owns** (item 1). The route reads
   the head of every form that opens one (GitHub REST `POST pulls` `head`, GraphQL
   `createPullRequest` `headRefName`; GitLab REST `POST merge_requests` `source_branch`, GraphQL
   `mergeRequestCreate` `sourceBranch`). It is let through only where the ownership record names
   this chat, by its own push or the person's Allow, at any tip, or where the chat holds the branch
   in a branch folder of its own at the forge's tip (#8356). Anything else is refused as
   **`UnownedPullHead`**: a body with no head, a head key in another case, a `headRepositoryId` of
   another repo, and a head another chat owns or nobody does. **Refuse, not ask**: the refusal's
   advice sends the chat to the existing *Let this chat push it* ask (push to the branch first),
   and to the person for another chat's branch. Asking the forge to delete the source branch on
   merge (`remove_source_branch`, `should_remove_source_branch`, `force_remove_source_branch`, and
   GraphQL's `removeSourceBranch`, `shouldRemoveSourceBranch`, `forceRemoveSourceBranch`) needs a
   branch the chat pushed itself: never one it holds by the person's Allow, whose fast-forward-only
   marker a delete would drop.
2. **A merge that may delete a head the chat does not own falls back to the hold** (item 2), under
   `log` and `off` as under `enforce`, and asks the person exactly as `enforce` does. A carried
   merge (REST on both forges, `mergePullRequest`, `enqueuePullRequest`, `mergeRequestAccept`)
   reads the pull request's head from the forge first. It is carried only where:
   - the chat owns the head by its own push through the route, at the tip the forge says now,
     **and the merge is pinned to that very tip** (a pin to another commit would let the forge
     merge, and delete, a head pushed after the read, which the record never saw); or
   - the forge says it keeps the head and the merge itself does not ask it to delete it.

   **It fails closed**: a pull request or head the forge cannot read, or a setting it does not
   say, is read as a delete.
3. **Lineage counts: the person's ruling of 2026-12-05, "Let lineage count".** The chat that
   dispatched the task whose branch is the head may merge or enqueue it, though the merge deletes
   the branch. It is the lineage of the 2026-11-24 amendment, read by the same rule
   (`createdbranches::owned_tip_for` with `dispatchrecord::lineage_allows`), and nothing wider:
   - **only the direct parent** of the task, never a grandparent;
   - **only once the task has ended**: a task still running, or any record naming its worker that
     has not ended or does not read, holds the merge;
   - in the **same workspace**, run by the **same persona**;
   - on **the branch purlis cut for the task**, whose last line is the task's **push through the
     route** (`"via": "route"`): never a line of the person's Allow, nor one with no `via`;
   - at the tip the forge says now, with the merge pinned to it, as in point 2;
   - and while `[policy] lineage` allows it (a `deny`, an administrator's lock, or a value that
     does not read, means no lineage).

   The link is read from the app's own dispatch records, which no sandboxed chat can write, and
   runs one way: a task never deletes its parent's branch. A sibling's, an unrelated chat's, a
   grandchild's and a running task's head stay held. **Widening it to grandparents or running
   tasks would also widen who may push**, so it is a separate ruling, not part of this one.

## What the person sees

On a repo with *Automatically delete head branches* on (`purlis/purlis` has it), a chat's merge or
enqueue of another chat's pull request, under `log` or `off`, now waits for their press where it
went through before. That includes a steward's `enqueuePullRequest` of a pull request a task opened
when the steward is not that task's direct parent, or the task has not ended. A chat's merge of its
own head, or its ended task's, goes through as before.

## What stays as it was

- **A chat still never sends a delete**: a push or API call that deletes a branch is refused
  before any owner is read, lineage included. The one delete point 3 reaches is the forge's own,
  after a merge the parent makes.
- Nothing that was held becomes carried: the rules only hold or refuse more.

## Tier

No store is added. `docs/plane-format.md`'s row for `forge-created-branches.jsonl` (Machine,
device-bound) names its new readers: opening a pull or merge request, and a merge that may delete
the head, lineage included.
