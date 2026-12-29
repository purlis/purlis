# Audit: the shell and the side panels

Resolves [#10895](https://github.com/purlis/purlis/issues/10895), part of the map
[#10887](https://github.com/purlis/purlis/issues/10887). It finds and ranks. It fixes nothing and
decides no design. Settings is #10894, and what an attention mark should mean is #10896.

Every name in the pictures is invented. File paths are under `app/src`; line numbers are those of
`3db9b50c96`.

## In short

Five patterns explain most of the findings:

1. **One fact is drawn at every level.** The number of waiting asks alone stands in nine kinds of
   place at once.
2. **In a narrow panel the controls keep their room and the content gives way.** Names, tree levels
   and even a waiting ask are what is cut.
3. **Marks are hung on corners.** They cover icons, each other and the neighbour's edge.
4. **Each panel sets its own heading, field, row height and inset**, although the shared families
   exist.
5. **Everything is drawn at rest.** 132 controls, 76 coloured signals and 54 badges are in view at
   1440 x 900, and nothing is ranked.

The lowest scores: the whole window (5 of 27), the panes (21 of 48), Chats (23 of 48), Updates
(19 of 42) and Explorer (27 of 48).

![The busy window, dark, 1440 x 900](world-class-ui-audit-shell/window.png)

## Scores

The 16 checks are those of the prototype's `AUDIT.md` (3 is best). Scene `busy`, dark, 1440 x 900,
Chromium. Checks 1, 2, 4, 5, 7, 12, 13 and 14 are counted by the prototype's own code; the others
are my judgement. A dash is a check that was not done or does not fit, and is left out of the total.

1 signals, 2 controls at rest, 3 said twice, 4 left edges, 5 spacing, 6 hierarchy, 7 text steps,
8 like its neighbours, 9 guessed presses, 10 answers a press, 11 motion, 12 cut words, 13 WCAG,
14 small targets, 15 keyboard, 16 copy.

| Surface | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | Total |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Title bar + workspace strip | 0 | 1 | 3 | 0 | 2 | 3 | 2 | 0 | 3 | 2 | 2 | 3 | 3 | 2 | 3 | 0 | **29/48** |
| Project rail | 1 | 2 | 3 | 3 | 3 | 1 | 3 | 0 | 2 | 2 | 1 | 3 | 3 | 3 | 3 | 1 | **34/48** |
| Left side bar | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 0 | 1 | 3 | 2 | 3 | 3 | 3 | 3 | 1 | **40/48** |
| Right side bar | 2 | 2 | 2 | 3 | 3 | 2 | 3 | 0 | 3 | 3 | 2 | 3 | 3 | 3 | 3 | 1 | **38/48** |
| Chats | 1 | 1 | 2 | 0 | 2 | 0 | 3 | 1 | 3 | 3 | 3 | 0 | 3 | 0 | 0 | 1 | **23/48** |
| Explorer | 3 | 1 | 1 | 2 | 2 | 0 | 2 | 0 | 3 | 3 | 3 | 2 | 3 | 0 | 1 | 1 | **27/48** |
| Search | 3 | 3 | 2 | 2 | 3 | – | 2 | 2 | – | – | 3 | 3 | 3 | 3 | – | 2 | **31/36** |
| Skills | 3 | 3 | 3 | 2 | 3 | 0 | 2 | 1 | 3 | 3 | 3 | 3 | 3 | 3 | 2 | 3 | **40/48** |
| Asks | 2 | 2 | 1 | 0 | 1 | 2 | 3 | 1 | 1 | 3 | 3 | 3 | 3 | 1 | 2 | 1 | **29/48** |
| Updates | 3 | 2 | 1 | 0 | 1 | 0 | 1 | 1 | – | – | 2 | 2 | 3 | 1 | 1 | 1 | **19/42** |
| Personas | 1 | 3 | – | 2 | 3 | – | 3 | – | – | – | – | 3 | 3 | 3 | – | – | **21/24** |
| Vaults | 3 | 3 | – | 2 | 3 | – | 2 | – | – | – | – | 3 | 3 | 3 | – | – | **22/24** |
| Repos (below) | 3 | 3 | 2 | 0 | 3 | 3 | 1 | 0 | 3 | 3 | 3 | 3 | 3 | 2 | 3 | 2 | **37/48** |
| Memory (below) | 3 | 3 | 3 | 2 | 3 | 1 | 2 | 3 | 2 | 1 | 3 | 3 | 3 | 3 | 2 | 2 | **39/48** |
| Changes (below) | 3 | 3 | – | 2 | 3 | – | 3 | – | – | – | – | 3 | 3 | 3 | – | – | **23/24** |
| Tabs | 2 | 2 | 2 | 1 | 2 | 0 | 3 | 0 | 2 | 3 | 3 | 0 | 3 | 3 | 3 | 2 | **31/48** |
| Pane heads and panes | 1 | 0 | 2 | 0 | 2 | 0 | 2 | 1 | 2 | 3 | 2 | 2 | 3 | 0 | 0 | 1 | **21/48** |
| Status bar | 3 | 3 | 3 | 0 | 3 | – | 3 | 0 | 2 | 1 | 3 | 3 | 3 | 3 | 3 | 1 | **34/45** |
| Whole window | 0 | 0 | – | 0 | 0 | 0 | 1 | – | – | – | – | 1 | 3 | 0 | – | – | **5/27** |

How to read it:

- **The side bars score too well.** Their counts are drawn by CSS, so the script does not see them.
  By eye they are among the noisiest places (finding 7).
- Check 4 (left edges) and check 8 (compare with the Memory panel) fit a horizontal bar badly. The
  low scores of the title bar, tabs and status bar there say little.
- A total hides a zero. Chats has five zeros, the panes five, Explorer three.
- Check 13 is 3 everywhere: axe found no WCAG 2.2 AA violation. It does not see finding 5.

### Evidence for the low scores

| Surface | What was counted or seen |
| --- | --- |
| Window | 76 signals, 132 controls, 54 badges, 84 stray left edges, 8 gap sizes, 6 text steps, 27 of 163 texts cut, 34 targets under 24 px |
| Panes | 41 controls in three panes, 25 stray edges, 9 small targets. The pane in front does not show its name |
| Chats | 10 of 21 texts cut, 11 stray edges, 8 small targets, 7 key stops before the first row, one of them with no focus shown |
| Updates | 5 text steps, 6 gap sizes, 11 stray edges. The newest title is cut |
| Explorer | 16 controls, 10 small targets, 6 key stops before the first row |
| Title bar | 15 signals, 11 badges. Seven numbers, only one with a word beside it |
| Asks | 6 gap sizes, 10 stray edges. The chat, the time and the kind of ask are each said twice |
| Tabs | 3 of 5 names cut, the front one too |

### The second reader

A second reader (an Opus sub-agent) scored Chats and the tabs without seeing my scores.

| Surface | Mine | Theirs | Where we differ |
| --- | --- | --- | --- |
| Chats | 23 | 22 | Check 8: 1 against 0. They also counted the number inside a row's label |
| Tabs | 31 | 33 | Check 3: 2 against 3. I count the third tab's hand beside its own hourglass. Check 8: 0 against 1 |

No check differs by more than one point. My first tab press failed, so checks 9 to 11 on the tabs
rest on the second reader's presses, not on two separate readings.

## Findings, by how much they hurt

"Real" means the cause is in the product's code. "Data" means the invented scene exaggerates it.

### 1. A pane hides the ask that is waiting on you

![Pane heads](world-class-ui-audit-shell/pane-heads.png)

The top right pane has a line saying that a decision is needed, with a Show button. It is drawn as
an empty rounded bar, 8 px high, with 24 px of content inside. The pane is short, so the line is
squashed instead of the terminal.

**Where:** `paneFrame.css:44-48` and `:64-81` (`min-block-size: 0`, `overflow: hidden`).
**One place**, in short splits. Also seen at 1100 and 1920. **Real.**

### 2. The chat in front has no name

The same picture. The left pane's head reads "· working": the name has a width of 0. The others lose
the *start* of their name ("ter Write the failing test", "Audit" with half an A). At 1100 one reads
"ld for…", and "needs you" runs into the next icon. The buttons beside the names lose nothing.

**Where:** `App.css:1445-1452` (`justify-content: flex-end; overflow: hidden`), `:1457`.
**Pattern 2.** **Real.**

### 3. The Chats tree is flat at the normal window size

| 1440 wide | 1920 wide |
| --- | --- |
| ![Chats at 1440](world-class-ui-audit-shell/chats.png) | ![Chats at 1920](world-class-ui-audit-shell/tree-1920.png) |

At 1440 the panel is 201 px wide. Below 16rem every level under the first gets the same indent, so
levels 2, 3 and 4 all start at x = 188. A sub-chat of a sub-chat looks like its parent's sibling. The
levels come back at 1920.

**Where:** `App.css:3448-3452` (`--tree-depth-cap: 1`), used in `ui/tree/tree.css:84` and `:118`.
**One place, on purpose**, to leave room for the state. **Real.**

### 4. Names are cut while their row has room

The same picture. A name gets 65 to 81 px of a 177 px row. Room for the hidden ⋯ is always kept, and
the persona's name comes before the chat's, so two different rows both read "accessibilit…". At 1100
the names are "a…" and "r…". The hand and the bell follow the name instead of standing at the row's
end.

**Where:** `App.css:1413-1433`. **Pattern 2.** Length of the names: data. The kept room: **real.**

### 5. A button nobody can see is in the Chats header

"Go to …" leads to a chat that waits on you but is not in view. Its box has a width of 0, so the
message is never seen. The keyboard still stops on it, and shows no focus there.

**Where:** `ChatsSection.tsx:1097-1110`, `App.css:3573-3582` (`flex: 1 1 0; overflow: hidden`).
**One place.** **Real.**

### 6. The Chats header does not fit its panel

![A long workspace name](world-class-ui-audit-shell/chats-long-name.png)

The heading is the workspace and the project, in what is left beside "All chats", + and ⋯. An
ordinary name takes three lines, and a long one takes eight and pushes the list down. The ⋯ touches
the panel's edge, and at 1100 it is cut away. Every other view but Explorer is headed by its own
name.

**Where:** `PlaneView.tsx:12731-12736`, `ChatsSection.tsx:1068-1170`, `App.css:3428-3438`.
**One place.** Name length: data. The layout: **real.**

### 7. Counts cover the icons they belong to

![The top of the right side bar](world-class-ui-audit-shell/personas.png)

The count sits on the top right of the icon and hides a good part of the bubble, the bell, the hand
and the Changes icon. A blue "new" dot is added at the bottom right, so Asks, Updates and Notices
each carry two marks for one piece of news.

**Where:** `ui/activity/activity.css:199-204`, `PlaneView.tsx:12984-13048`.
**Pattern 3.** Big counts: data. The place: **real.**

### 8. The same number, everywhere

Thirty waiting asks are shown as 30 on the title bar's hand, 30 on Chats, 9+ on Asks, 9+ on the
project, 9+ on the Asks scope, split into 5, 3, 4, 4 and 3 on the workspaces, 7 on the Chats
filter, and again on tabs and pane bells. Two caps are used for one fact (30 and 9+). Even the
`calm` scene, with one ask, draws its "1" about ten times.

**Where:** the counts at `PlaneView.tsx:12984-13048`, plus the rail, the strip, the tabs and the
pane heads. **Pattern 1.** **Real.**

### 9. Outlines that are only half there

![Asks](world-class-ui-audit-shell/asks.png)

A line drawn down one side of a rounded box bends into an open bracket. It is on chosen rows, on
chats shown in another pane, on ask cards and on new updates. In Chats a speck of it also shows at
the row's right end. It looks like a border that failed to draw.

**Where:** `App.css:3484-3490`, and the chosen edges in `ui/list/list.css` and `ui/tree/tree.css`.
**Pattern**, on Chats, Repos, Asks and Updates. **Real.**

### 10. The tree's lines do not reach the rows

| The window | The phone |
| --- | --- |
| ![Desktop tree](world-class-ui-audit-shell/chats.png) | ![Phone tree](world-class-ui-audit-shell/phone-tree.png) |

The window draws one straight line per level. It touches no row, and does not end at the last child.
The phone starts the line under the parent's mark, turns it with a round corner into each child, and
stops it at the last one. Repos and [Changes](world-class-ui-audit-shell/changes.png) have the
window's kind of line; in Changes it also starts to the left of the parent's icon.

**Where:** `ui/tree/tree.css:151-169` against `ui/list/list.css:420-470`. The good one is already a
shared family. **Pattern** (two drawings of one thing). **Real.**

### 11. Rail: marks and rings run into the next project

![Rail](world-class-ui-audit-shell/rail.png)

Projects stand 6 px apart. The current project's ring reaches 3.5 px out, the count 5 px and the
unsaved dot 2 px, so one project's count covers the dot of the project above it, and the current
ring is broken at two corners. All seven projects have the amber dot, so it tells nothing. A
project whose own colour is blue looks chosen.

**Where:** `ui/rail/rail.css:133-137`, `:157-171`. **Pattern 3.** Seven dots: data. Overlaps:
**real.**

### 12. Workspace strip: up to four marks on one chip

![Workspace strip](world-class-ui-audit-shell/workspace-strip.png)

A count, a "working" ring that hangs off the corner, a warning triangle and a "new" dot. The last two
belong to docs-site but float between two chips, and read as belonging to the one before.

**Where:** `ui/titlebar/titlebar.css:268-281`. **Pattern 3.** **Real.**

### 13. State marks are cut in half

In the pane heads (the picture of finding 1) the ring and the hand on a persona's mark stand 4 px
outside a box that cuts what leaves it.

**Where:** `App.css:1250-1253` (`overflow: hidden`), `ui/chat-mark/chat-mark.css`.
**One place**, split panes. **Real.**

### 14. An ask says who and when twice, and what is asked third

The picture of finding 9. The chat is named in the group's heading and again in the card. "Allow this
action?", a shield, a hand and "Asks your permission" say one thing, as do "now" and "Waiting under a
minute". The command itself, the one thing to judge, comes after them. Then come six buttons in three
styles. "Quiet now" and "Snooze all" do not look like buttons, and differ from each other. The
initials "WR" break onto two lines.

**Where:** `InboxAsks.tsx`, `Inbox.tsx`, `App.css:6356-6381`, `:2542-2557`. **Pattern 1.** **Real.**

### 15. Updates offers "Project" twice

![Updates](world-class-ui-audit-shell/updates.png)

Two switches stand one above the other, and both offer "Project" with a different meaning. "UPDATES"
is repeated under "Updates". "New" is a word, a blue edge and a dot on the icon.

**Where:** `Inbox.tsx:832-863`. **One place.** **Real.** The order of the times is data.

### 16. A press with no visible answer

Pressing the project's name in the status bar copies its folder path. Nothing on screen changes: 0
pixels. "Directory copied." goes to a screen reader only. The name looks like a menu, not a copy
button.

**Where:** `StatusLine.tsx:416-448`. **One place.** **Real.** A press on a Memory row also changed
nothing; I could not tell whether that is the product or the invented core.

### 17. Icons that name something else

The Explorer icon is a network tree, which I took for the tree of chats. The folder is Repos, not
files. Memory is an archive box, and its header has a second archive box for the archive. Changes is
a flow chart. Two of my three guesses on the left bar were wrong.

**Where:** `theme/railIcons.vendor.ts:17-35`. **Pattern.** **Real.**

### 18. The same icon opens a different place

Icons at the top of a side bar open a side panel. Icons at the bottom, drawn the same, open a panel
below. (Already on the ticket.) The icon at the foot of the rail hides the rail; I guessed the side
panel. Right and lower panels close with an ×; the four left ones have none.

**Where:** `RegionFrame.tsx:290-320`, and `regions.ts` for which view opens where. **Pattern.**
**Real.**

### 19. Every panel is built a little differently

| Explorer | Search | Skills |
| --- | --- | --- |
| ![Explorer](world-class-ui-audit-shell/explorer.png) | ![Search](world-class-ui-audit-shell/search.png) | ![Skills](world-class-ui-audit-shell/skills.png) |

- **Search field:** a 20 px glass with text far from it in Chats, a 13 px glass elsewhere, a funnel
  in Explorer, and a taller, wider field in Skills.
- **Heading:** starts at x = 126 in Chats and 130 in its neighbours, and at two heights.
- **Row pitch:** 32 px in Chats, 26 in Repos, Changes and Explorer, 30 in Memory and Personas.
- **Skills:** the chat's name stands on an edge of its own, left of the heading.
- **Explorer:** the heading and both choices are cut ("checkou…", "Selected: checkou…", "All re…"),
  and its coloured file icons are a second icon style.

**Where:** `App.css:2419-2441`, `:3554-3563`, `:3046-3064`; `Explorer.tsx:1317`, `:1445`.
**Pattern 4.** **Real.**

### 20. Tabs mix up whose state they show

The front tab says "analyst" but wears the initials of the writer, the most urgent chat in its
panes. The state mark covers the initials. The third tab has an hourglass and a hand. The pin floats
like a superscript, and the Tile all icon sits 3.5 px above its row. The picture of finding 1 shows
all of it.

**Where:** `ChatRows.tsx:200-300`, `StripMarks.tsx:354`. **One place.** **Real.**

### 21. Three panes, 41 controls

Each pane head draws Stop or "Brief", a bell, ⋯, split right, split down and close all the time. One
pane closes with an ×, the others with a −, which I guessed would fold the pane.
**Pattern 5.** **Real** (always drawn on purpose, ADR 0111).

### 22. Chat filters look broken

"needs you 7" and "working 20" have a gap before the word: the room of a tick that is not there. At
201 px they wrap onto two lines of different width. They are in lower case, unlike the other
controls.

**Where:** `ui/choice/choice.css:144-166`, `ChatsSection.tsx:161-162`. **One place.** **Real.**

### 23. Repos repeats the repo on every branch

![Panels below](world-class-ui-audit-shell/panels-below.png)

Each branch under "storefront" ends with "in storefront"; Changes leaves that out. The "2 changed"
pills follow the names, so they stand at a different x in every row.

**One place.** **Real.** I did not trace the line.

### 24. Where you are is said up to five times

Project and workspace are in the title bar, the Chats heading and the status bar. The workspace is
also in each pane's foot and the first row of Repos. The status bar adds "ws 8", which nothing
explains. See the [status bar](world-class-ui-audit-shell/status-bar.png). **Pattern 1.** **Real.**

### 25. Notices brings its own header

![Notices](world-class-ui-audit-shell/notices.png)

"Notices" and then "NOTICES", a field, seven filter pills on two lines, and another heading, before
the first notice. One count has a style of its own ("Dismissed (0)" beside "All · 50").

**Pattern 4.** Fifty notices: data. The layout: **real.**

### 26. The window's accent changes with the workspace

![A chosen row in another workspace](world-class-ui-audit-shell/repos-orange.png)

The pictures are mostly blue because the invented workspace is blue. That is a feature: a workspace
with a colour turns the accent, so purlis's lavender is only there when a workspace has none. In
this workspace the chosen row is brown while its edge stays lavender.

**Where:** `App.tsx:2259-2266`, `theme/tint.ts`. The mechanism is **real**, and matters if purlis is
to stay recognisable.

## What the other scenes showed

- **Calm:** the same chrome. 80 controls, 36 signals and 27 badges with one chat waiting.
- **Light:** the same defects. The amber dots turn near black, and state colours are harder to tell
  apart.
- **Unfolded, 1440:** no visible difference from busy.
- **1100 wide:** the project's name shrinks to one letter, the strip is cut in the middle of a word,
  and the Chats header loses its + and ⋯.
- **1920 wide:** tree levels return. The squashed ask of finding 1 stays.

![1100 wide](world-class-ui-audit-shell/narrow-1100.png)

## A bug found on the way

**Tile all empties the whole window.** Pressing it in the busy scene leaves a blank page: three
times out of three, by two readers. The page error is `Could not find Group with id …`, and the
trace leads to the layout effect in `LayoutPanes.tsx:2025-2032`. It was only seen in the prototype;
I have not tried it in the real app. It is a behaviour bug, so it is outside this map.

## What could not be checked

- **Personas, Vaults and Changes** were counted and looked at, but not pressed or walked by keyboard.
  **Notices and Sessions** were only opened, and **Todos** was not looked at.
- **Search with results:** no search was run.
- **Updates:** two of its three presses were made, so checks 9 and 10 are left out.
- **Tabs, checks 9 to 11** rest on one reader. The pane's keyboard walk stopped before the terminal,
  so its 0 comes from the stops counted in the head.
- **WebKit and Linux.** All pictures are Chromium on a Mac.
- **Speed.** The Mac was heavily loaded and the core is invented, so times are only rough.
- The prototype does not have `0016d981f6`, which changes what a press on a chat with sub-chats does.
- Counts, presses and key walks used a wrapper around the prototype's own code, to start fewer
  browsers.
