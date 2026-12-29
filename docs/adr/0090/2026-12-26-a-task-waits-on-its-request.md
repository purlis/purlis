# Amendment 2026-12-26: a task waits on its request

Amends [ADR
0090](../0090-agents-work-together-as-chats-that-are-listed-observable-and-stoppable-and-no-agents-word-is-consent.md),
by the person's rulings of 2026-12-25 for the merge-lineage effort (#10500). It goes with ADR 0128's
[a chat above merges its lineage's vouched
heads](../0128/2026-12-26-a-chat-above-merges-its-lineages-vouched-heads.md).

**Not in force yet: nothing waits until #10659.** In are the waiting state (#10636), its hibernation
(#10641), who may wake it (#10646), the cap and what an ended asking chat leaves (#10649), how a wait
ends (#10650) and the row (#10654). #10652 and #10653, the head owner's word and relaunch, are open.
Until then a task ends at its report, as before.

**It replaces, for a task whose request is open:** item 1 of 2026-10-08 ("a task ends at its
report") and "a task that had reported when the app quit is not started again". The "reported, still
running" state of 2026-10-30 is not used for it. The stand-downs of 2026-10-08, item 2, apply as
before.

## What was wrong

A task that opened a request and reported ended at once, so a fix round had nobody to go to. A
resumed chat has another id and owns none of the old branches. The asking chat then pushed the fix
itself, which made it the one that pushed the head, or asked the person to let it push.

## Decision

**A task waits on its request** when it reports `done` while a request from the branch its dispatch
record names is open. purlis asks the forge afresh and never reads the report for it. A read that
fails ends the task as today, and a request opened or reopened later starts no wait. It applies in
every project, with or without `[merge_lineage]`.

- **It has not ended.** Its dispatch record stays open, so no chat takes up its branch, its pushes
  stay its own, and its folder is not a finished folder (ADR 0110).
- **It hibernates.** Its program ends and its conversation is kept. A message wakes it under the
  same chat id. Each later report is delivered, ends nothing, and hibernates it again.
- **Who may wake it:** its asking chat, or an open chat above it, within the fixed number of steps,
  whatever the key says. While awake it counts against the task limits. A message past a limit is
  queued, goes out in order once there is room, and its sender is told both times.
- **At most 16 wait in one lineage**, not counted against `live-per-lineage` while hibernated. The
  17th ends at its report, and its asking chat is told.
- **One that can't hibernate** for a reason that passes waits awake and tries again. One that never
  can, or that runs on a runner, ends at its report, and its asking chat is told why.

**It ends when:**

- the forge says the request merged, at any head: it ends without being woken, and its asking chat
  is told;
- the request closes, whoever closed it;
- no chat that may wake it is open: the nearest open chat is told that only the person can merge the
  request now, and the person gets an Update;
- the person presses Close now, or its asking chat cancels or closes it. The words say who can still
  merge.

**It keeps waiting** when the request leaves a merge queue unmerged (it is told), when the forge
can't be read, and when its program stops, which its asking chat is told. After a relaunch it waits
again under the same id. One that was awake with a message unanswered is told to carry on, and one
that can't be put back ends, with its asking chat told once.

## What the person sees

The task's row reads `waiting on request N`, with the hourglass. Its report reaches them when it is
made, not at the merge. When the request merges or closes, the row moves to Finished.

## Tier

Behaviour. No store is added: the dispatch record says it. A waiting task costs its stored
conversation and its folder.
