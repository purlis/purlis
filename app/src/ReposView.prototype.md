# Repos view prototype (#7997, map #7990): never merged

**Question:** what does the one Repos view, which replaces Repos and Changes, look like and
read like at a glance, with 150+ branch folders across two repos?

**Round 2:** variant A (the grouped list) won. From C it takes the reason line under needs-you
rows, one workspace total and Removed today as a quiet link; from B, only sort by size. B and C
are gone. It is built on the Fable critique's 21 changes
(`work/repos-view/reviews/proto-1/7997-critique.md`) and the rulings on its three open questions:

1. Needs you is listed once, at the top, for the whole workspace, each row with its repo; each
   repo's own groups follow.
2. A failed clone counts on the badge and sits in Needs you. A repo that is merely not cloned here
   does not.
3. Unwired is needs-you only where the plane carries a layer the folder lacks; otherwise it is not
   shown at all.

**Open it:** `cd app && npm run storybook`, then
http://localhost:6006/?path=/story/prototypes-repos-view-7997--the-view.
The floating bar (or ← and → outside the list) switches the one sub-choice still open: the
needs-you reason **under** the name (A1) or **beside** it (A2). Its Panel, Tall and Sidebar
buttons switch the frame. What would reach git or a chat is written under the frame; the rest
happens in memory: choosing (click, ⌘/⇧-click, arrows, Space, ⌘A) and the selection bar, the
confirm list before Clear and Put away, Restore, the first sweep's question, Try again, Merge.

**The view:** the workspace total (GB, what can go, free disk, "N removed today"); Needs you;
then per repo its own row (only what is worth saying, sticky) and its groups: Chats working,
Waiting on a pull request, Idle (with days until dormant), Finished (each row says why it is
still here) and Dormant. A working group starts folded past 8 rows; folds are remembered per
workspace. One grid: the arrows cross groups, → and ← fold them, → reaches a group's action.

Data: `ReposView.prototype.fixture.ts` holds the real folder and branch names under
`.worktrees/purlis`, plus real branch names standing in as the second repo's. Titles are real
purlis commit subjects matched to the branch's words; states, holders, ages and sizes are made up
and scaled to the map's numbers. The stories derive the sweep's Removed log from the fixture.
