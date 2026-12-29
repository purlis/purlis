# Does the window's layout stay: a proposal

For [#10902](https://github.com/purlis/purlis/issues/10902), part of the map
[#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29 against `3db9b50c96`.
**This is a proposal.** A second session argues against it before anything is recorded, and nothing
is built until the maintainer has seen the prototype
([#10905](https://github.com/purlis/purlis/issues/10905)).

## The decisions

| Part | Decision |
| --- | --- |
| **Project rail** | Stays as it is. |
| **Workspace strip** | Stays in the title bar. |
| **Side bars** | Stay, one column of icons on each side. All icons stand at the top, in groups. |
| **Four corners** | Become two. The bottom left and bottom right icons go. |
| **Horizontal bottom panel** | Goes. Its views open in the side column of their own side, at full height. |
| **Splitting the column** | Not the default. Offered on the left side only, when a person asks for it. |
| **Left side's first width** | 16%, as now, but never under 260 px. Today it is 184 to 201 px on a laptop. |
| **Right side's first width** | Stays: 20%, at most 300 px. |
| **Status bar** | Stays, one line. It stops repeating the title bar and the side bars. |

So the layout is a strong base, with one part that blocks: the bottom panel.

**On the maintainer's leaning.** "Only top left and top right icons" is right, and the numbers
support it. "Split the column vertically" is right about the terminal and wrong as the default: on a
1280 x 800 screen it leaves Chats four rows and cuts an ask off above its buttons.

## The three candidates

- **A:** all icons at the top. One view at a time fills the side column.
- **B:** the bottom icons stay. A bottom view opens in the lower half of its side's column.
- **C:** today. A bottom view opens in a panel under the whole window.

### What the terminal gets

Columns x rows, measured in the busy window. "One pane" is the scene `calm`. "Three panes" gives the
lower right pane of the scene `busy`; its left pane is 35 columns wide in every case.

A and B give the terminal exactly the same room, so they share a column.

| Window | Open | One pane, A and B | One pane, C | Three panes, A and B | Three panes, C |
| --- | --- | --- | --- | --- | --- |
| 1280 x 800 | left only | 116 x 36 | 116 x 23 | 76 x 28 | 76 x 14 |
| | right only | 110 x 36 | 110 x 23 | 70 x 28 | 70 x 14 |
| | both | 91 x 36 | 91 x 23 | 51 x 28 | 51 x 14 |
| 1440 x 900 | left only | 133 x 42 | 133 x 25 | 93 x 34 | 93 x 17 |
| | right only | 126 x 42 | 126 x 25 | 87 x 34 | 87 x 17 |
| | both | 100 x 42 | 100 x 25 | 60 x 34 | 60 x 17 |
| 1920 x 1080 | left only | 184 x 53 | 184 x 32 * | 145 x 44 | 145 x 24 * |
| | right only | 182 x 53 | 182 x 32 * | 142 x 44 | 142 x 24 * |
| | both | 145 x 53 | 145 x 32 | 106 x 44 | 106 x 24 |

\* Worked out, not measured: the panel takes the same height whatever is open beside it.

**The panel takes 13 to 21 rows from every terminal at once**, and halves the lower pane of a split
tab. It does so even for one narrow list in one half. It is also open on a first launch.

### What the view gets

Width x height in px, and the rows that show whole. Both sides are open.

| Window | View | A, full column | B, half a column | C, half the panel |
| --- | --- | --- | --- | --- |
| 1280 x 800 | Chats | 184 x 728, 16 rows | 184 x 360, **4 rows** | 184 x 504, 9 rows |
| | Repos | 184 x 696, 26 rows | 180 x 320, 11 rows | 574 x 176, **6 rows** |
| | Asks | 230 x 684, 2 rows | 230 x 316, **1 row, its buttons cut off** | 230 x 460, 1 row |
| | Memory | 230 x 684, 14 rows | 226 x 320, 9 rows | 574 x 176, **4 rows** |
| 1440 x 900 | Chats | 201 x 828, 19 rows | 201 x 410, 6 rows | 201 x 541, 10 rows |
| | Repos | 201 x 796, 30 rows | 197 x 370, 13 rows | 628 x 239, 8 rows |
| | Asks | 251 x 784, 2 rows | 251 x 366, 1 row | 251 x 497, 2 rows |
| | Memory | 251 x 784, 14 rows | 247 x 370, 10 rows | 628 x 239, 6 rows |
| 1920 x 1080 | Chats | 278 x 1008 | 278 x 500, 10 rows | 278 x 660, 15 rows |
| | Repos | 278 x 976 * | 274 x 460, 17 rows | 868 x 300, 11 rows |
| | Asks | 300 x 964 | 300 x 456, 2 rows | 300 x 616, 2 rows |
| | Memory | 300 x 964 | 296 x 460, 13 rows | 868 x 300, 8 rows |

\* Worked out. Rows in A were not counted at 1920.

Memory in A is 14 rows because that is its whole first page, not because the column ends.

What this shows:

1. **The panel is the wrong shape for its content.** Every view in it is a list of short rows. It
   gets 574 to 868 px of width, most of it empty, and 4 to 11 rows.
2. **B takes its room from the two lists that matter most.** Chats and Asks are what a person works
   from and what needs them. B halves both, to keep Repos and Memory in view.
3. **A costs the terminal nothing** when the side is already open, and gives every list the most rows.

![Today at 1440 x 900, both halves open](world-class-ui-layout-proposal/today-1440.png)

![Candidate B at 1280 x 800, drawn with injected CSS](world-class-ui-layout-proposal/split-1280.png)

### When the side is closed

Opening one bottom view from a window with nothing open, one pane at 1440 x 900 (160 x 42):

| | Terminal after | Characters lost |
| --- | --- | --- |
| A or B, left | 133 x 42 | 1,134 |
| C, any half | 160 x 25 | 2,720 |

C loses more than twice as much at today's width, and nearly twice as much at the wider left side
proposed below (126 x 42, 1,428 characters). But it keeps the **width**. That is its one real advantage; see
the objections.

### How it was measured

Every size was measured in a page of the busy window (#10888), dark, in Chromium. A and C are
the app's own code: a view can already be moved to its side column ("Move to sidebar"), so A was
tested by giving the page a layout file with all six views moved. B does not exist, so a script laid
each panel half over the lower half of its column. A terminal cell is 7.8 x 17 px at the default 13 px
text. Rows are those a list draws whole.

## Where each view opens

"Needs" is my judgement from the pictures, and from the overflow measured on each row.

| View | Today | After | Width it needs | Taken from the terminal |
| --- | --- | --- | --- | --- |
| **Chats** | Left, top | Left, 1st | 260 px. Under about 240 px the tree loses its levels | Nothing if the left is open; else 34 columns at 1440 |
| **Explorer** | Left, top | Left, 2nd | 200 px for most rows | Same |
| **Search** | Left, top | Left, 3rd | 260 px. No results were tried | Same |
| **Repos** | Bottom left | Left, 4th | 260 px: the new Repos view was drawn at 260 and 300 px | Same. Today 17 rows |
| **Changes** | Bottom left | Goes into Repos, as [#7994](https://github.com/purlis/purlis/issues/7994) ruled. Until then, left, 5th | 230 px for most rows | Same |
| **Skills** (preview) | Left, top | Left, after Repos | 200 px | Same |
| **Pinned artifacts** | Left, own group | Left, own group under the views | None: each opens a tab | Nothing |
| **Asks** | Right, top | Right, 1st | 300 px: at 251 its six buttons take four lines | Nothing if the right is open; else 34 columns at 1440 |
| **Updates** | Right, top | Right, 2nd | 300 px | Same |
| **Notices** | Bottom right | Right, 3rd | 300 px, its text wraps | Same. Today 17 rows |
| **Memory** | Bottom right | Right, 4th | 300 px: 2 of 30 texts are cut there, 4 at 251 | Same. Today 17 rows |
| **Todos** | Bottom right | Right, 5th | 300 px | Same. Today 17 rows |
| **Sessions** | Bottom right | Right, 6th | 300 px | Same. Today 17 rows |
| **Personas** | Right, top | Right, 7th | 250 px | Same |
| **Vaults** | Right, top | Right, 8th | 250 px | Same |
| **Extension panels** | Right, after purlis's | Right, last | The extension's own | Same |

- The right bar has three groups with a gap between them: what happened (Asks, Updates, Notices), what
  you keep (Memory, Todos, Sessions), and what the project has (Personas, Vaults, extensions).
- Eight icons of 36 px and two gaps take about 310 px. The shortest bar here is 736 px, so they fit.
  Eight is still more than the "3 to 5" VS Code recommends. Which of them show at rest is the
  visibility rule's question ([#10899](https://github.com/purlis/purlis/issues/10899)). This ticket
  only gives each one a home.
- **No view needs more than 300 px.** That is the main reason the panel can go. Anything that does
  need width, such as a diff, a memory entry or a session record, is read in a tab in the middle.

![Memory at 300 px](world-class-ui-layout-proposal/memory-300.png)

## Each part, with its reason

### 1. The bottom panel goes

**Why it blocks.** It costs every terminal 13 to 21 rows. It opens a second axis: the same icon,
drawn the same way, opens a column at the top of a bar and a full-width row at the bottom (audit
finding 18). It crosses under the other side's column and under the work, so opening a left-hand list
moves everything in the window.

**Why it was made** ([#1736](https://github.com/purlis/purlis/issues/1736)): the sides were crowded,
and reference lists hid what you work in and what needs you. That reason still stands. Two things have
changed: Repos and Changes are to become one view (#7994), and that view was drawn at 260 px.

**Strongest objection.** *Two things can no longer be seen at once.* Today Repos stands under Chats
and Notices under Asks. In A, opening Repos hides Chats. **Answer:** true, and it is the real price. The count on
the Asks icon stays in view while Asks is hidden, and one press or key brings a view back. On the left, a
person who wants both can have both (part 2).

**Second objection.** *A terminal that needs width loses it.* With both sides put away, today's panel
shows Repos and keeps 160 columns at 1440. In A the left side takes 27, or 34 at the new width. In a
tab split into two equal panes that is the difference between about 78 and 61 columns each, below
the usual 80 either way. **Answer:** width matters more than rows to a coding agent, so this is a
fair point. But the panel does not help the common case, where a side is already open, and a list can
be put away with a second press. I found no measurement of how people actually arrange the window.

**Would change my mind:** a view that is planned and truly needs more than 450 px, such as program
output or a wide table; or people reading Repos beside Chats most of the day.

### 2. The split is offered, on the left, and never by default

A view's menu on the left bar has **Show below**. It draws that view in the lower part of the left
column, under the open one, until it is put away. It takes the place of "Move to panel".

- **Why keep it at all.** A press on a branch in Repos opens Explorer, narrowed to that branch
  ([#7998](https://github.com/purlis/purlis/issues/7998)). Today Repos stays in view below while the
  files change above. In A, Explorer replaces Repos. For anyone going through several branches that is
  a real loss, and "Repos below Explorer" gives it back.
- **Without the split** the narrowed Explorer needs a visible way back to Repos in its head. The
  prototype has to show this in any case, since the split is not the default.
- **Why not on the right.** An ask has to show its buttons. At 1280 x 800, half a column shows an ask
  without them.
- **⌘J** puts the lower view away and brings it back. With none chosen, it shows Repos below. The key keeps its meaning: the lower part.

**Strongest objection.** *It is a second mechanism for a few people, against "calm wins".*
**Answer:** it draws nothing until it is asked for. It also gives people who have a bottom left view
open today somewhere to land. If a part has to be cut, cut this one first.

**Would change my mind:** the prototype showing that going from Repos to Explorer and back is quick
enough without it.

### 3. All icons at the top

**Why.** With no lower region there is nothing for a bottom group to mean. One rule is left: an icon
opens its side's column. The icons stay in the 44 px bar and do not move into the title bar, which is
already crowded (29 of 48 in the audit).

**Strongest objection.** *Eight icons in one column are harder to tell apart than four and four, and
two of three were already guessed wrong.* **Answer:** three groups with gaps help, and better icons are a
separate matter. If the visibility rule puts some of them under More, the bar gets shorter.

**Would change my mind:** people failing to find Memory or Notices in the prototype within a few
seconds.

### 4. The left side starts at 260 px or more

**Why.** At 1440 it is 201 px wide today, which cuts the tree of chats to one level (audit finding 3)
and cuts most names. At 257 px the levels come back. Repos now has to fit there too.

| Window, both sides open | Terminal at today's width | Terminal at 257 px |
| --- | --- | --- |
| 1280 x 800 | 91 x 36 | 81 x 36 |
| 1440 x 900 | 100 x 42 | 92 x 42 |
| 1920 x 1080 | 145 x 53 | the same: 16% is already 278 px |

One pane keeps 80 columns even in the smallest case.

**Strongest objection.** *It takes 8 to 10 columns from everyone, and a split tab at 1280 drops from
51 to 42.* **Answer:** yes. A width a person has already set is kept, so this is only the first width.
A split tab at 1280 with both sides open is too narrow today as well.

**Would change my mind:** the visual language (#10900) giving rows that read well at 200 px.

![Today's Repos at 256 px](world-class-ui-layout-proposal/repos-256.png)

Today's Repos row still runs out of room at 256 px, because it repeats "in storefront" on every
branch. The new Repos view does not.

### 5. The rail and the workspace strip stay

**Why.** Neither blocks. The rail takes 52 px, hides itself where it would crowd the work, and can be
put away. The strip takes no room of its own. What is wrong with both is the marks on them (audit
findings 11 and 12), which other tickets decide.

**Strongest objection.** *Two columns of icons side by side, 108 px with the gap, are the noisiest
part of the left edge.* **Answer:** they answer different questions, which project and which list, and
one was split from the other on purpose. Putting projects behind a menu would hide which one is
waiting for you.

**Would change my mind:** most people working in one project. The rail then shows one button all day.

### 6. The status bar stays, and says each thing once

It keeps its one line, 24 px high, at the bottom at all times, so the terminal never changes size when
something appears in it.

| Item | After |
| --- | --- |
| Project, workspace | Go: the title bar says both. "Copy project path" moves to the project's menu and the palette |
| Todos, branches, "ws" | Go: Todos, Repos and the workspace menu say them |
| Notices | Goes: Notices has its icon at the top right |
| Running chats, builds, Doctor, a pin that drifts | Stay: what runs or is wrong in the background |
| What extensions add | Stays |

**Strongest objection.** *A line that is nearly empty is a waste. Drop it and gain a row.*
**Answer:** the gain is 24 px, one row. Builds, Doctor and the extensions' facts would then have to go
to the title bar, which is the busiest place in the window.

**Would change my mind:** the prototype showing that it is empty most of the time.

## Earlier rulings this reverses

| Ruling | What changes | Why |
| --- | --- | --- |
| A full-width Panel in a left and a right half ([ADR 0038, 2026-10-11](../adr/0038/2026-10-11-03-a-full-width-panel-in-a-half-per-side.md), #1736; kept by #2805) | Gone, with its handles, its 30% height and its narrow-window rule | 13 to 21 rows from every terminal, for lists that need at most 300 px |
| The Panel opens at first launch (same, P-14) | Gone | It showed two reference lists before anyone asked |
| The left bar's lower group stands at its foot ([ADR 0038, 2026-10-24](../adr/0038/2026-10-24-the-left-bar-is-a-column-beside-the-rail.md)) | One group at the top | Nothing is left for the foot to open |
| Repos stays in the Panel's left half ([#7994](https://github.com/purlis/purlis/issues/7994)) | It opens in the left column. Everything else ruled there stays | It was drawn at 260 px |
| Notices is read under Asks or Updates, not in their place ([ADR 0119](../adr/0119-the-inbox-is-the-persons-own-in-three-views-on-the-right-bar.md)) | It opens in their place | At laptop sizes, half a column cannot hold an ask |
| The status bar says where you are, with its counts and Notices ([ADR 0038, 2026-10-13](../adr/0038/2026-10-13-the-status-line-draws-no-region-toggles.md)) | Only what has no other place | Where you are is said up to five times (audit finding 24) |

**Kept:** one view at a time per side, narrowed only by the split a person asks for; Asks pinned to the
right; a second press puts a side away; the bars stand while their side is away; a view never changes
sides; the rail's own hiding; 1024 px as the narrowest window and 1440 x 900 as the first one.

**Words.** When this is built, `CONTEXT.md` loses **Panel**, **Panel half** and **Lower icons**, and
**Side** becomes the bar and its column. The split needs one new word: a view **shown below**.

**Cost.** The research on earlier rulings counts 33 files that name the halves, 22 of them tests or scenarios. It calls this
the largest layout reversal in the window. A layout file that names the halves needs a reading rule,
as the old `bottom` region got.

## What people lose, and the way back

| What they lose | The way back |
| --- | --- |
| Repos in view under Chats | Repos' menu, **Show below**, or ⌘J |
| Notices or Memory in view under Asks | One press at the top right. There is no way to see both. The Asks count stays in view |
| A wide, short list | None. The same rows, more of them, in a column |
| The bottom icons | The same icons, higher up the same bar. Asks and Updates do not move; Personas and Vaults go down to the end |
| "Move to panel" | "Show below", on the left only |
| Notices in the status bar | Its icon at the top right, and the palette |
| Todo and branch counts in the status bar | Their views |

**Moving over.** On the first launch after the change, a bottom left view that was open is shown below in
the left column, so that person's window keeps what it had. A bottom right view that was open becomes an
icon at the top right. One line says where the icons went, with a Dismiss. The changelog names every
move, and the palette still finds each view by its name.

## What is the maintainer's to choose

Only one question is large enough: **is it acceptable that Notices, Memory and Todos can no longer be
seen beside Asks?** That is what giving up the bottom panel costs. I say yes, because an ask needs the
whole column. Judge it in the prototype, not here.

## What the prototype has to show

1. The busy window with A, beside today's, at 1280 x 800 and 1440 x 900.
2. A press on a branch in Repos, Explorer taking its place, and the way back.
3. **Show below**, with Repos under Explorer and under Chats.
4. Both bars with all icons at the top in groups, and one that has fewer.
5. The status bar on a quiet day and on a busy one, and the window without it.

## What I could not check

- **How people arrange the window today.** There is no record of use, so "how often are two views open
  at once" is unknown. It is the fact that could most easily overturn part 1.
- **The new Repos view in the window.** It is not mounted yet. Its 260 and 300 px come from its
  stories.
- **Todos, Notices and Sessions** were measured by script in invented data, not used.
- **Search with results**, WebKit, Linux, and larger text sizes. Bigger text makes every column
  narrower in characters.
- **How it feels** when the column swaps. That needs a hand on it.
