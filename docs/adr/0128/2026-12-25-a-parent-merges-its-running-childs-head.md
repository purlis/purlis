# Amendment 2026-12-25: a parent merges its running child's head

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8 and D8.1, and
point 3 of `2026-12-05-a-chat-opens-and-deletes-only-its-own-pull-request-heads.md`, which left a
running task's head to "a separate ruling". This is that ruling: the person's, of 2026-12-25,
option B, "Allow it", recorded on #9745.

## What was wrong

Under `guards.merge` = `log` or `off`, a merge that may delete its head was carried for the direct
parent of the task that pushed it **only once the task had ended**. A long-running task reports
after its pull request has merged, so it is always still running when its parent enqueues it, and
every such merge was held for the person's press.

It was reported as lineage not reaching chats on a pool's runner. It does reach them: a runner's
chat pushes through the desktop's own route (amended 2026-12-03 and 2026-12-04), which records the
push under the chat id the desktop minted, never on the runner or on its word. A local task still
running was held the same way.

## Decision

1. **A direct parent may merge or enqueue the head its still running task pushed**, though the
   merge deletes it, where all of these hold:
   - the task's record is running, its asker is the merging chat and its worker the head's
     recorded owner, in the same workspace and persona, on exactly the branch purlis cut for it;
   - the line that stands for the branch is the task's own push through the route
     (`"via": "route"`), never the person's Allow nor a line with no `via`;
   - its tip is the head the forge says now, and the merge is pinned to that very commit;
   - `[policy] lineage` allows it, every record naming the task's chat reads as the app's own, and
     no unreadable record file names it.
2. **The merge alone.** The running task's tip has a source of its own (`RunningTaskTips`), which
   only the check of a merge reads. A push to a running task's branch, update-branch, a rebase, a
   pull request opened from it and making its name again are refused as before.
3. **Nobody else.** A grandparent, a sibling and an unrelated chat gain nothing, a task gains
   nothing over its parent's branches, and a protected branch is refused before any owner is read.
4. **A held merge's 403 names the rule that held it** (`MergeHeldBy`): the forge could not say the
   head, the pin is another commit, the branch is a fork's or protected, the chat has it only by
   the person's Allow, it moved since the recorded push, or whose push stands. The words are made
   after the merge is held and decide nothing.

5. **The parent merges from this desktop.** A chat that itself runs on a pool's runner or a native
   SSH host has every merge held, as before: its route is given the strict chain. Where the task
   runs does not matter, save that a push made through a native host's own route is recorded on that
   host and so gives its parent nothing here.

## The accepted cost

The forge deletes the branch while the task may still work on it. The pin means only the commit the
task pushed is merged, so a push that lands after it is not merged unseen. The task's record of the
name stands until its own route sees the name gone, so the parent does not gain the name by the
merge.

## Tier

No store and no setting is added. `docs/plane-format.md`'s row for `forge-created-branches.jsonl`
(Machine, device-bound) names the new reader.
