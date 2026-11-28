# Repos view prototype (#7997, map #7990): never merged

**Question:** what does the one Repos view, which replaces Repos and Changes, look like and
read like at a glance, with 150+ branch folders across two repos?

**Round 2: variant C (triage)**, the person's pick (instruction 7). A and B are gone. It keeps
C's shape: repo lines, the tiles (need you · finished GB · dormant GB · Everything, GB in N
folders) as filters of the one list, "N removed today" as a toggle, needs you first, two-line
rows. It takes every fix of the Fable critique
(`work/repos-view/reviews/proto-1/7997-critique.md`) that is not A's, and the rulings:

1. Needs you is one list for the whole workspace, at the top, each row with its repo.
2. A failed clone counts on the badge and sits in Needs you. A repo that is merely not cloned here
   does not.
3. Unwired is needs-you only where the plane carries a layer the folder lacks; otherwise it is not
   shown at all.

C's own weak points, answered: in the 260 px Panel the tiles collapse into one strip of chips, so
four rows show; Working (and Finished, Dormant) fold behind one line ("107 working") past 8 rows;
the finished and dormant tiles show their bulk action on hover or focus ("Clear 46 · 61 GB",
"Put away 12 · 18 GB"); the second line is the reason or the state in plain words, never a
branch; in the sidebar the tiles are a 2×2 grid; the chosen tile is pressed and ticked, and
Everything is the way back.

**Open it:** `cd app && npm run storybook`, then
http://localhost:6006/?path=/story/prototypes-repos-view-7997--the-view.
The floating bar switches the frame: Panel, Tall, Sidebar. What would reach git or a chat is
written under the frame; the rest happens in memory: choosing (click, ⌘/⇧-click, arrows, Space,
⌘A) and the selection bar, the confirm list before Clear and Put away, Restore, the first sweep's
question, Try again, Merge.

Data: `ReposView.prototype.fixture.ts` holds the real folder and branch names under
`.worktrees/purlis`, plus real branch names standing in as the second repo's. Titles are real
purlis commit subjects matched to the branch's words; states, holders, ages and sizes are made up
and scaled to the map's numbers. The stories derive the sweep's Removed log from the fixture.
