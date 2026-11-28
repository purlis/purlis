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

**Round 3** builds the round-2 critique's 17 changes
(`work/repos-view/reviews/proto-2/7997-critique.md`) and its two rulings: a second line only where
it says something beyond the first (a reason, a state, an owner that matters); the big tiles in
the Tall frame only, the chip strip in the Panel and the sidebar. Every bulk act keeps the sweep's
guards and lists what goes and what stays before anything goes; the first sweep is one path,
through that list. The repo lines and the filters are pinned; Working splits into a chat working,
waiting on a pull request and idle; each number is said once; the badge follows the view.

**Round 3b** (the proto-3 critique: 2a4fe37d6b is the design of record once these land) fixes its
two blockers (the frame bounds the Panel again; the view isolates its sticky parts so no dialog is
covered), its eight regressions, its three bugs left open, and D14.2 ("Remove them, and keep
removing" / "Keep listing them"), D14.4 (**Start anyway**, waiting tasks one at a time) and D10.5
("Remove finished folders"). It also stands for #7999 (`bulk-chosen`, `bulk-put-away-list`) and
#8000 (`disk-pressure`, `disk-pressure-review`, `waiting-for-disk`).

**Open it:** `cd app && npm run storybook`, then
http://localhost:6006/?path=/story/prototypes-repos-view-7997--the-view.
The floating bar switches the frame: Panel and Sidebar (chips), Tall (tiles). What would reach git or a chat is
written under the frame; the rest happens in memory: choosing (click, ⌘/⇧-click, arrows, Space,
⌘A) and the selection bar, the confirm list before Clear and Put away, Restore, the first sweep's
question, Try again, Merge.

Data: `ReposView.prototype.fixture.ts` holds the real folder and branch names under
`.worktrees/purlis`, plus real branch names standing in as the second repo's. Titles are real
purlis commit subjects matched to the branch's words; states, holders, ages and sizes are made up
and scaled to the map's numbers. The stories derive the sweep's Removed log from the fixture.
