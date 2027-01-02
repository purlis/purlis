# Amendment 2027-01-02: the dispatch frees an ended task's branch, and the give hands it over

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md) and its amendment
[a chat above merges its lineage's vouched
heads](2026-12-26-a-chat-above-merges-its-lineages-vouched-heads.md), whose section on giving a branch
said what a give needs and not how the second task comes to stand on the branch (#10674).

## What was wrong

A give goes to a running task that was started on the branch. But the ended task's folder is kept, with
the branch checked out, and git checks a branch out in one folder at a time. So the dispatch of the
second task was refused, and no give could ever be made. The first design had the give itself take the
old folder off the branch, which is too late: the receiver has to stand on it by then.

## Decision

**A dispatch onto a branch an ended task's folder has takes that folder off it**, by `git switch
--detach`, only where all of these hold:

- the asking chat is above the ended task, at any distance, by the app's own dispatch records;
- that task has ended: its chat is not open and no dispatch of it runs. Idle is not ended;
- `[merge_lineage]` is in force for the project;
- the folder holds nothing uncommitted, and no open chat stands in it;
- no push from the branch is on its way, and none is sent while the folder is taken off it.

Otherwise the dispatch is refused as before, naming the folder, whose it is and what is in the way. The
folder and its commits are kept. A line in the asking chat's enforcement log says which folder leaves
which branch and whose it is, on the disk before git runs, and then whether it did; where that line
can't be written the folder stays. An Update says what was done. The new task's first words say that it
can't push the branch until it is given to it. Taking the folder off the branch gives nobody
anything: the ended task is still the head owner.

**The give** is asked of the app, which takes the giver from the run that asked and the branch from its
own record of the folder's task. In order:

1. every condition is checked;
2. a line goes into the giver's enforcement log, on the disk;
3. from here no push of that commit is sent, and the pushes already on their way are waited for, up to
   60 seconds;
4. every condition is checked again, the forge's commit included;
5. the give is written to the created-branches record, as that record's one writer, where the owner and
   the commit still stand as the log line says;
6. the person, the receiver and the giver are told, and the log line gets its ending.

A step that fails ends the line `not given`, and the branch stays whose it was, so the same give can be
made again. A launch ends a line purlis was killed after, by the record alone.

**The giver's vouches from before the give count for no head of the branch**, a later one included:
what it said was of another chat's work. It may vouch again after the give.

## Tier

No new store. `docs/plane-format.md` records the give line's `at`, the lock file beside the
created-branches record, and the enforcement log's fields for a give
and for a folder taken off its branch.
