# Does the window's layout stay

For [#10902](https://github.com/purlis/purlis/issues/10902), part of the map
[#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29 against `3db9b50c96`.
A second session argued against the first version, and this one holds what changed. Nothing is built
until the maintainer has seen the prototype ([#10905](https://github.com/purlis/purlis/issues/10905)).

## The decisions

| Part | Decision |
| --- | --- |
| **Project rail** | Stays. |
| **Workspace strip** | Stays in the title bar. |
| **Side bars** | Stay, one column of icons on each side. |
| **Four corners** | Become two: all icons stand at the top. How many show, and in what order, is [#10899](https://github.com/purlis/purlis/issues/10899)'s. |
| **Horizontal bottom panel** | Goes, once the new Repos view is in the window and not before. |
| **Where its views open** | In their own side's column. One view fills it; a second can stand below it, in the lower third. One rule for both sides. |
| **The sides' first widths** | Stay. The rows are fixed first. If the left still needs 260 px, it gets it only in windows from 1440 px. |
| **Status bar** | Stays, one line. It keeps Notices, and stops saying where you are. |

The layout is a strong base. One part blocks: the bottom panel.

**On the maintainer's leaning.** Both halves of it hold. All icons can go to the top, and splitting
the column is better than the panel. The one condition is the height: at a third it works, at a half
it does not.

**The maintainer chooses** between two versions in the prototype: one view at full height, or a
second view always in the lower third. My recommendation is one view at full height, with the lower
third there for whoever wants it.

## The candidates

- **Full:** one view at a time fills the side column.
- **Third:** a second view stands in the lower third of the column.
- **Half:** the same, in the lower half.
- **Panel:** today. The second view opens in a panel under the whole window.

### What the terminal gets

Columns x rows, measured in the busy window. "One pane" is the scene `calm`. "Three panes" is the
lower right pane of the scene `busy`, whose left pane is 35 columns wide in every case. Full, third
and half give the terminal the same room, so they share a column.

| Window | Open | One pane, side column | One pane, panel | Three panes, side column | Three panes, panel |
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

\* Worked out: the panel takes the same height whatever is open beside it.

**The panel takes 13 to 21 rows from every terminal**, even for one narrow list. It is open on a
first launch.

### What the views get

Rows that show whole, with both sides open. Every number is measured, the third included.

| Window | View | Full | Third | Half | Panel (today) |
| --- | --- | --- | --- | --- | --- |
| 1280 x 800 | Chats | 16 | 8 | 4 | 9 |
| | Repos | 26 | 7 | 11 | 6 |
| | Memory | 14 | 5 | 9 | 4 |
| | First ask | whole | Allow and Deny show; Go to chat, Snooze and Stop are cut | its buttons are cut off | all but Stop |
| 1440 x 900 | Chats | 19 | 10 | 6 | 10 |
| | Repos | 30 | 8 | 13 | 8 |
| | Memory | 14 | 6 | 10 | 6 |
| | First ask | whole | whole | not checked | whole |
| 1920 x 1080 | Chats | not counted | 15 | 10 | 15 |
| | Repos | not counted | 10 | 17 | 11 |
| | Memory | not counted | 8 | 13 | 8 |
| | First ask | whole | whole | not checked | whole |

Memory at full height is 14 rows because that is its whole first page.

**The third gives what today's panel gives, to within a row, and gives the terminal its height back.**
What it does not give is width: a lower Repos is 180 to 274 px wide, against 574 to 868 today.

![The lower third at 1440 x 900, drawn with injected CSS](world-class-ui-layout-proposal/third-1440.png)

![The lower third at 1280 x 800](world-class-ui-layout-proposal/third-1280.png)

![Today at 1440 x 900](world-class-ui-layout-proposal/today-1440.png)

### When the sides are closed

Opening one bottom view with nothing else open, one pane at 1440 x 900 (160 x 42 before):

| | Terminal after | Characters lost |
| --- | --- | --- |
| Left column | 133 x 42 | 1,134 |
| Panel | 160 x 25 | 2,720 |

The panel loses more, but it keeps the **width**. That is its one real advantage.

### How it was measured

In a page of the busy window (#10888), dark, in Chromium. "Full" and "panel" are the app's own code:
a view can already be moved to its side column, so the page was given a layout file with the views
moved. "Third" and "half" do not exist, so a script laid each panel half over the lower part of its
column. A terminal cell is 7.8 x 17 px at the default 13 px text.

## The column's rule

1. **A press on an icon opens its view in that side's column, at full height.**
2. **Show below**, in a view's menu, puts it in the lower third, under the view that is open. **Show
   on top** puts it back. It takes the place of "Move to panel" and "Move to sidebar", on both
   sides. Asks is always the upper one.
3. **The lower part is 34% of the column**, today's share of the panel, with a handle to change it. A
   double-click on the handle resets it.
4. **In a column under 700 px high, one view shows at a time.** The view used last takes the whole
   column. Nothing is written, so a taller window brings both back. At 1024 x 700 the lower third
   cuts an ask above its Allow button; the 1280 x 800 window's column is 728 px.
5. **⌘J** puts the lower part away and brings it back. With no view chosen, it shows Repos below.
6. **F6** goes down one column and then on: left, left below, editor, right, right below.

### Who lands where

| Who | What they see after the change |
| --- | --- |
| A new project | One view on each side. No lower part |
| Someone whose panel is open, which includes everyone who never closed it | The same two views, below Chats and below Asks, in the lower third |
| Someone who put a half away | One view on that side |
| Someone who moved a view into the panel, an extension's included | That view keeps its place below |

So many people who use purlis today will start in the split. That is intended: they lose no view,
and their terminals gain 13 to 21 rows.

## Where each view opens

"Below" says whether the view may be shown below. The width is my judgement from the pictures and the
overflow measured on each row.

| View | Today | After | Below | Width it needs |
| --- | --- | --- | --- | --- |
| **Chats** | Left, top | Left | Yes | 201 px with the row fixes; 260 px today |
| **Explorer** | Left, top | Left | Yes | 200 px for most rows |
| **Search** | Left, top | Left | Yes | Not tried with results |
| **Repos** | Bottom left | Left | Yes | Not known: the new view is not finished. Its stories are 260 and 300 px wide |
| **Changes** | Bottom left | Part of Repos ([#7994](https://github.com/purlis/purlis/issues/7994)) | – | – |
| **Skills** (preview) | Left, top | Left | Yes | 200 px |
| **Pinned artifacts** | Left, own group | Left, own group. Each opens a tab | – | – |
| **Asks** | Right, top | Right | No | 300 px. At 251 its buttons take four lines |
| **Updates** | Right, top | Right | Yes | 300 px |
| **Notices** | Bottom right | Right | Yes | 300 px, its text wraps |
| **Memory** | Bottom right | Right | Yes | 300 px. At 251, 4 of 30 texts are cut |
| **Todos** | Bottom right | Right | Yes | 300 px |
| **Sessions** | Bottom right | Right | Yes | 300 px |
| **Personas**, **Vaults** | Right, top | Right | Yes | 250 px |
| **Extension panels** | Right | Right | Yes | The extension's own |

**What each takes from the terminal:** nothing if its side is open. If not, 27 columns on the left or
34 on the right at 1440. Today the six bottom views take 17 rows there whatever is open.

What needs more width, such as a diff, a memory entry or a session record, is read in a tab.

## Each part, with its reason

### 1. The bottom panel goes, with or after the new Repos view

**Why it blocks.** It takes 13 to 21 rows from every terminal. The same icon opens a column at the
top of a bar and a full-width row at its foot (audit finding 18). Opening a left-hand list moves
everything in the window.

**Why it was made** ([#1736](https://github.com/purlis/purlis/issues/1736)): the sides were crowded,
and one list hid another. The lower third answers that.

**Why it waits for Repos.** Today's Repos view does not fit a narrow column. At 197 px its branch
names are cut, and at 256 px most of its "2 changed" marks are still out of sight. The new view is
only a status mark and a name so far, and is not in the window.

![Today's Repos at 256 px](world-class-ui-layout-proposal/repos-256.png)

**Strongest objection.** *A terminal that needs width loses it.* With both sides away, today's panel
shows Repos and keeps 160 columns at 1440. A left column takes 27. In a tab split into two equal
panes that is about 78 against 64 columns each. **Answer:** true, but only when both sides are closed. A second
press puts the list away.

**The fallback** is today's code with the panel closed on a first launch. It gives the terminal the same room as
the column until someone opens a view; then the rows go again. If the new Repos view is late, this
can ship first.

**Would change my mind:** a planned view that truly needs more than 450 px, such as program output.

### 2. Full height by default, the lower third on request

**Why not the third for everyone.** It halves the two lists that matter most: Chats goes from 19 rows
to 10 at 1440 x 900, and from 16 to 8 at 1280 x 800. A longer ask than the one drawn here will need
more height than a third leaves it.

**Why offer it.** With one view at a time, reading Notices hides the next ask. A press on a branch in
Repos opens Explorer narrowed to it ([#7998](https://github.com/purlis/purlis/issues/7998)), which
would replace Repos. Both are solved by the lower part. With Repos not shown below, the narrowed
Explorer needs a visible way back to it.

**Strongest objection.** *Two ways to arrange a column is one too many.* **Answer:** purlis has both places
today, with a menu to move a view between them. This moves the second place into the column and adds
nothing.

**Would change my mind:** the maintainer preferring the third in the prototype, or most people turning
it on.

### 3. All icons at the top

**Why.** With no lower region, a bottom group has nothing to mean. The icons stay in their own bar and
do not go into the title bar, which is already crowded.

**Strongest objection.** *Eight icons on the right are too many.* VS Code suggests 3 to 5 views.
**Answer:** agreed, and today's bar has eight too. #10899 decides which ones show. I decide only where
they stand.

**Would change my mind:** people not finding Memory or Notices in the prototype.

### 4. The rows first, then the width

**Why.** At 1440 the tree of chats is flat because of a rule for narrow lists, and names are cut
because each row keeps room for a hidden menu. I lifted the first rule in the page at 201 px: the
levels came back and the terminal lost nothing. The arguing session found that not keeping the
menu's room gives most names 10 to 28 px more; I did not draw that.

| Window, both sides open | Left as now | Left at about 257 px |
| --- | --- | --- |
| 1024 x 700 | 154 px, 63 columns | 50 to 51 columns |
| 1280 x 800 | 184 px, 91 columns | 81 columns |
| 1440 x 900 | 201 px, 100 columns | 92 columns |
| 1920 x 1080 | 278 px, 145 columns | already wider |

**The rule.** If the prototype shows that rows still do not read at 201 px, the left starts at 260 px
in windows from 1440 px wide. Below that it stays 16%. At 1024 px the terminal has 63 columns today
and must not lose any.

**Strongest objection.** *A deep tree at 201 px leaves names very short.* In the drawing one reads
"revi…". **Answer:** that is what the prototype has to settle.

### 5. The rail and the workspace strip stay

**Why.** Neither blocks. The rail is 52 px and hides itself where it would crowd the work. The strip
takes no room of its own. What is wrong with both is the marks on them (audit findings 11 and 12).

**Strongest objection.** *Two columns of icons side by side are the noisiest part of the left edge.*
**Answer:** they answer different questions, which project and which list. A menu would hide which
project waits for you.

**Would change my mind:** most people working in one project, where the rail shows one button.

### 6. The status bar stays, and stops saying where you are

It keeps its one line at all times, so the terminal never changes size when something appears.

| Item | After |
| --- | --- |
| Project, workspace | Go: the title bar says both. Copying the project's path moves to the project's menu and the palette |
| Todos, branches, "ws" | Go: their own views say them |
| **Notices** | **Stays.** Results for the project and the app open as cards from it, and it is the one item a person cannot hide, so the keyboard always reaches the bar's menu |
| Running chats, builds, Doctor, a pin that drifts, what extensions add | Stay |

**Strongest objection.** *Drop the bar and gain a row.* **Answer:** it is 24 px, one row. The cards,
builds, Doctor and the extensions' facts would have to go to the title bar, the busiest place in
the window.

**Would change my mind:** another fixed place for the result cards, and a bar that is empty most days.

## Earlier rulings this reverses

| Ruling | What changes | Why |
| --- | --- | --- |
| A full-width Panel in two halves ([ADR 0038, 2026-10-11](../adr/0038/2026-10-11-03-a-full-width-panel-in-a-half-per-side.md), #1736; kept by #2805) | Each half becomes the lower part of its side's column | 13 to 21 rows from every terminal, for lists that a column holds |
| The Panel opens at first launch (same, P-14) | A new project has no lower part | It showed two reference lists before anyone asked |
| F6 visits both sides, then both halves (same, P-13) | It goes down each column in turn | The halves are no longer a row of their own |
| Lower icons at the bar's foot ([ADR 0038, 2026-10-24](../adr/0038/2026-10-24-the-left-bar-is-a-column-beside-the-rail.md)) | All icons at the top | The foot has nothing left to open |
| Repos stays in the Panel's left half ([#7994](https://github.com/purlis/purlis/issues/7994)) | It opens in the left column. The rest of that ruling stays | There is no Panel |
| Notices opens under Asks or Updates, not in their place ([ADR 0119](../adr/0119-the-inbox-is-the-persons-own-in-three-views-on-the-right-bar.md)) | It opens in their place, unless it is shown below | An ask gets the whole column first |
| The status bar says where you are ([ADR 0038, 2026-10-13](../adr/0038/2026-10-13-the-status-line-draws-no-region-toggles.md)) | It does not | It is said up to five times (audit finding 24) |

**Kept:** views never change sides; Asks is pinned to the right; a second press puts a side away; the
bars stand while their side is away; the first widths; the rail's own hiding; Notices in the status
bar; 1024 px as the narrowest window and 1440 x 900 as the first one.

**Words.** When this is built, `CONTEXT.md` loses **Panel**, **Panel half** and **Lower icons**.
**Side** becomes the bar and its column. The new term is a view **shown below**.

**Cost.** Between 33 and 48 files name the halves, depending on the words searched for. Those are
mentions, not edits. The kept layout can stay as it is: a half becomes the lower part.

## What people lose, and the way back

| What they lose | The way back |
| --- | --- |
| A wide, short list | None. The same number of rows, in a narrow column |
| Two views on one side, in a new project | **Show below**, or ⌘J |
| Two views on one side in a column under 700 px high | A taller window, or a press on the other icon |
| The bottom icons | The same icons, higher up the same bar |
| "Move to panel" | **Show below** |
| Project, workspace and counts in the status bar | The title bar and the views |

**Moving over.** One line on the first launch says where the icons went, with a Dismiss. The changelog
names each move, and the palette still finds every view by its name.

## The objections, and what they changed

| # | Objection | Answer |
| --- | --- | --- |
| 1 | The split was rejected on a half only | **Changed.** Drawn at a third, it matches today's rows and holds an ask at 1440 x 900. It is no longer called wrong, and is offered on both sides |
| 2 | Notices in the status bar anchors the result cards and the bar's menu | **Changed.** It stays |
| 3 | "Never by default" contradicted the move, and no height was given | **Changed.** 34%, and a table of who lands where |
| 4 | "Repos was drawn at 260 px" is weak evidence | **Changed.** The panel goes only with or after the new Repos view |
| 5 | 260 px is partly a row problem, and "80 columns even in the smallest case" was false | **Changed.** Rows first; a width only from 1440 px; nothing is taken at 1024 px |
| 6 | Losing two views on the right is a real cost | **Changed**, by the first point |
| 7 | "Show below" on the left only is a hedge | **Changed.** One rule for both sides |
| 8 | Today's panel, closed by default, was not listed | **Added** as the fallback |
| 9 | Eight icons are more than the 3 to 5 cited | **Changed.** Their order and number are #10899's |

**What did not change.** The third is not the default for a new project: it halves Chats at both laptop
sizes, and nobody knows how often two views are needed at once.

**What the arguing session could not break:** removing the panel, all icons at the top, the rail, the
strip and the status bar's line.

## What the prototype has to show

1. **The two versions side by side**, on both sides of the window, at 1440 x 900 and 1280 x 800, beside
   today's: one view at full height, and a second view in the lower third.
2. A longer ask than the one drawn here, in both.
3. A press on a branch in Repos, Explorer taking its place, and the way back; the same with Repos
   shown below.
4. The tree of chats at 201 px with the row fixes, and at 260 px.
5. The narrowest window, 1024 px wide.
6. Both bars with all their icons at the top, and with fewer.
7. The status bar on a quiet day and on a busy one.

## What I could not check

- **How people arrange the window today.** There is no record of it, so how often two views are open at
  once is unknown.
- **The new Repos view** in a real column.
- **A longer ask**, Search with results, WebKit, Linux, and larger text sizes.
- **How it feels** when a column swaps its view.
