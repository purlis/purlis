# Amendment 2026-12-26: a chat above merges its lineage's vouched heads

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8 and D8.1, by
the person's rulings of 2026-12-25 and 2026-12-26 for the merge-lineage effort (#10500). Two
amendments of the same day go with it: ADR 0090's [a task waits on its
request](../0090/2026-12-26-a-task-waits-on-its-request.md) and ADR 0125's [merging further down is
a pressed loosening](../0125/2026-12-26-merging-further-down-is-a-pressed-loosening.md).

**Built in part.** In: the record of vouches (#10501) and the `vouch` tool (#10645), the pin and the
head owner, one step down (#10651), the request's shape (#10668), the vouch every carried merge
needs (#10660) and its one exception (#10661), a held merge's words (#10656), the log line and its endings (#10657, #10662,
#10664), the Updates (#10662, #10664), the `given` line's shape (#10658), the lineage a resumed or
reopened chat keeps (#10640), giving a branch (#10674, [amended
2027-01-02](2027-01-02-the-dispatch-frees-an-ended-tasks-branch-and-the-give-hands-it-over.md)),
and the key's parsing (#10502) and its refusal to a chat (#10506).
The rest comes with the issue named beside it, and
[`docs/policy.md`](../../policy.md#merges-by-lineage) says which parts run.

**It replaces:**

- **For every project:** the part of `2026-11-22-the-route-honours-guards-merge.md` and
  `2026-12-05-a-chat-opens-and-deletes-only-its-own-pull-request-heads.md` under which a chat's own
  head, and any head on a repository that keeps head branches, merged with nobody else looking.
- **For a project with the key below:** point 3 of the 2026-12-05 amendment and points 1 and 3 of
  `2026-12-25-a-parent-merges-its-running-childs-head.md`, which stop at the chat that dispatched
  the task.
- **For the receiver of a give:** ADR 0090's rule of 2026-12-23 that naming a branch gives no
  permission to push it, and this record's first-push press of 2026-11-23.
- **For a carried merge's log line:** "never a body, a path or a number" (2026-11-22). The line now
  names the request, the head and the vouching chat, and is written under `off` too.

## What was wrong

A chat that dispatched many tasks could merge only the heads of tasks it had started itself, so a
request two steps down waited for the person each time. On a repository that keeps head branches the
problem was the reverse: any chat could merge any request, with no test of whose head it was and
nobody else having looked at it.

## Decision

The route carries a merge or an enqueue only when **all** of these hold, **whether or not the forge
deletes the head**. They are checked in this order, so a chat is never sent for a vouch and then
held:

1. **Pinned** to the head the forge reports now (#10651).
2. **The request's shape** (#10668): no `jump`; and a chat above the head owner does not set
   GitLab's source-branch delete, which the head owner's own merge still may.
3. **Owned in the lineage** (#10651). The head has a head owner: its standing line in the
   created-branches record is a push through the route, or a give. The merging chat is that chat, or
   above it by the app's own task records, within the reach the key allows. A head with no head
   owner is never carried. A merging chat on a runner or a native host is held.
4. **For a chat above the head owner** (#10667): lineage is allowed, every record between the two
   reads, and the branch is one purlis cut, or one given, in that lineage.
5. **The holds:** the base is no branch another chat's record holds (#10663); and, for a chat above
   the head owner, the GitLab project has no merge train and says so (#10669). A chat's own merge is
   exempt from the train hold.
6. **Vouched** (#10660). A *ready* vouch stands for that request at exactly that commit, no eligible
   chat's *not ready* stands there, and the request's base is the one it was vouched for. This holds
   for a chat's own head too, and whether lineage is allowed or not.

**Who may vouch (#10645).** A chat above the head owner, or a chat in another lineage, that has no
push line on the branch and was not given it. Refused: the head owner and any chat below it; a chat
of the same lineage that is not above; a chat on a runner or a native host; and a chat whose lineage
purlis can't read. A chat started by Resume or Reopen carries the lineage of the chat it came from
(#10640), so it is never "another lineage" over its old one. Standing is read again at the merge.

**With no vouch the merge is refused, and nobody is asked.** The chat is told who may vouch. **One
exception (#10661):** where the merging chat is the head owner and its own record shows the person
started it, no chat above it exists, so the merge is held for the person's press. A record that does
not read never counts as one, and a standing *not ready* still refuses. Every other hold asks, and
names its rule.

**A vouch settles no ask.** It is a condition the app checks on a merge it would carry. A merge
already held stays held until the person answers.

**The merge alone.** Every push path keeps its own rule, so more chats that may merge doesn't mean
more that may push. A push to a queued head is refused (#10670).

**The key.** A top-level `[merge_lineage] reach = "any"` lets a chat merge a head more than one step
below it, and give a branch. Absent, the reach is one step. Its reach and its press are ADR 0125's
amendment of this day. Everything else here applies to every project with the update.

**Giving a branch (#10674).** With the key, a chat above both the head owner and a running task on
this machine, started on that branch, may give the branch to that task. The head owner must have
ended, the recorded tip must be the forge's, and the branch must be one purlis cut, unprotected and
not queued. The app writes a line with a `given` field to the created-branches record. The receiver
then owns the head; the previous owner and the giver can't push there. The giver's earlier vouches
on the branch are void, and it may vouch for later heads. A give is explicit and logged, so a record
is still never inherited.

**Deletion** stays the forge's own, after the merge. purlis sends no delete and writes nothing to
the record for one.

**Checks** stay the forge's to require. purlis checks the vouch, not CI.

## What the person sees

- **One Update for each merge carried without their press** (#10662), in every mode, and a second
  where the ending comes later (#10664).
- **The log line is the lasting record** (#10657): the request, the head and the vouching chat,
  written before the merge is sent, and its ending after. A merge whose line can't be written, or
  whose Update this machine's Inbox can't keep, is not carried.
- **A held merge says its rule and its vouch** (#10656).

## What the change note says

The pull requests that turn conditions 3 and 6 on carry it in `changes/`, not this one, so no build
announces what it doesn't do: a chat's merge of its own head now needs a vouch, and a merge on a
repository that keeps head branches now needs the lineage condition and a vouch.

## The accepted cost

- **A commit the vouching chat wrote but the task pushed is not seen.** Eligibility is read from the
  push lines, which name who pushed, not who wrote. A vouch can then come from a chat that wrote
  part of what it vouches for.
- **A chat that dispatches tasks should never push a request's head itself**, but send the fix to
  the task that owns it: a head it pushed needs a chat in another lineage, or the person's press.
  This is the steward's practice. purlis does not enforce it.

## Left for later

Each is to be filed once the rules above are in:

- merging chats on runners and native hosts, and vouching chats there, after #10379;
- a push line a native host reported: it keeps its own marker and counts for no lineage merge until
  a ruling after #10379;
- the named policy actions of M75, which move an accepted key with them.

Closing and reopening a request carry no owner test today. That is #10467, outside this amendment.

## Tier

One store, `vouches.jsonl` (Machine, device-bound), already in `docs/plane-format.md`, which also
records the key, its accepted pair, the `given` line and the log's fields.
