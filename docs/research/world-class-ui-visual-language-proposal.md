# What makes it purlis: the visual language as rules

For [#10900](https://github.com/purlis/purlis/issues/10900), part of the map
[#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29 against `e19e37b86`.
**First version**, before a second session argues against it. Nothing is built until the maintainer
has seen a prototype. It fits what may be visible (#10899) and the layout (#10902).

## The rules

| | Rule | Numbers | Held by |
| --- | --- | --- | --- |
| **1** | **Two edges, one scale.** In a panel, boxes start 8 px from its side and words 16 px, left and right alike. A state never changes size or padding | 4, 8, 12, 16, 24, 32; 2 only between rows | Lint on the scale; a story check that every state has one size |
| **2** | **One row.** Mark, name, one fact, fold. No ground at rest | 28 high; 44 with a second line; 24 for files. 2 between. 16 per level | Story check on height and columns |
| **3** | **The state sits in the cut corner of the persona's mark.** Three loud shapes are filled and coloured, the rest are small and grey | Box 24, mark 20, shape 13 loud, 11 quiet | Story: no two outlines alike, nothing outside the box |
| **4** | **Four sizes, two weights.** Mono only for what a machine said or will run | 18, 15, 13, 12; 400 and 600 | Type guard |
| **5** | **Words first.** A number waits for you, a dot went wrong, a badge is a rare word | 1 badge a row | Reviewer; a scene count |
| **6** | **Three grounds.** A shadow only on what floats, a line only between panes and down a tree | 3 grounds, 1 shadow | Lint on `box-shadow` and borders |
| **7** | **Three levels of button and two special ones.** One main button a surface. Off loses its fill | 28 high; off 3.3 : 1; pressed in the next frame | Lint on variants; contrast test |
| **8** | **One icon size and weight.** An icon stands alone only if it is on a short list | 16, drawn 1.5 thick; 12 for a chevron | Lint on size and the list |
| **9** | **Lavender means: the main answer, where you are, on.** A workspace's colour stays on its own chip | 3 uses | Token lint; the theme's tint list |
| **10** | **Three things are purlis's own:** the persona's mark with its cut corner, the block cursor, the line from chat to chat | | Reviewer: is each on this surface, where it applies? |

**The largest change** is rows 2, 3 and 10 together. Tried with injected styles on the real busy
window, dark, side column 201 px wide:

| Today | With the rules |
| --- | --- |
| ![Today](world-class-ui-visual-language/chats-before.png) | ![With the rules](world-class-ui-visual-language/chats-after.png) |

Names show 11 to 22 characters, 16 on average over twelve rows (measured), against about 2 today
(#10899's figure). All four levels are visible. The rail, header and panes are not redrawn.

## 1. Spacing and states

- **The scale loses 6.** Nobody can say which of 4, 6 and 8 a gap should be. The audit counted 8 gap
  sizes in the window.
- **Two edges.** A chosen row, a field and a card are boxes: they start at 8. Titles, names and marks
  are words: they start at 16, which is where a row's own padding of 8 puts them. The audit found 84 stray
  left edges.
- **A card has 12 on all four sides**, a dialog 24.

| State | How it is drawn |
| --- | --- |
| Rest | No ground |
| Hover | `surface.hover` |
| Pressed | One step past hover, in the next frame |
| Chosen, in a list | `list.selected`, and a **caret**: a straight bar, 3 x 14, at the row's start, in the accent |
| Chosen, a tile or a picture | A 2 px outline, 2 px outside it, which takes no room |
| Keyboard | The focus ring: inside a row, outside a button |

**Why a caret.** The chosen and the hovered ground differ by 1.0 : 1 in dark and in light (measured),
so the edge alone tells them apart. Today it follows the round corner and looks like an open bracket.
Settings already draws a straight bar. It is at least 5.7 : 1 on its row.

**The other way:** an outline on every chosen row. It is the strongest thing in a list for the least
news. The maintainer asked for an outline on the project, and there it is right: a tile has room
around it.

## 2. The row

| Column | Holds |
| --- | --- |
| 8 | Padding, or the caret |
| 16 per level | The line from its parent |
| 24 | The persona's mark, or a 16 icon in the middle. A list without marks has no such column |
| 4 | Gap |
| The rest | The name, cut at its end only |
| At the end | One fact, as plain words |
| 16 | The chevron, only when rows hang under it. Folded, it says how many: "3 ›" |
| 8 | Padding |

- **On hover or focus**, ⋯ and at most one more action lie over the end of the *name*, on the row's own
  ground with a short fade. They stand before the fact and the chevron, so neither is covered.
- **The chevron moves to the end.** At the start it takes 16 px, and stands between a parent and its
  line. At the end all marks share one edge and the line runs from mark to mark. The tree family can do
  this already (`data-twist="trail"`).
- **The line** starts under the parent's mark, turns with a 6 px round corner into each child and ends
  at the last. It is the phone's drawing in `ui/list/list.css`; the window's own goes. It is drawn for
  at most three steps, then the level is only said.
- **In a file tree** (Explorer, Files, Changes) the chevron stays in front, rows are 24 high, and only
  the straight lines are drawn: hundreds of rows, and no marks to connect.
- **44 high** is for a row whose second line says *why*: Updates, Notices, an ask that is not open.

| It is a | When | It looks like |
| --- | --- | --- |
| Row | One of a list, pressed as a whole | No ground until hover |
| Card | It holds buttons of its own, or a picture to choose | A ground, 12 inside. Never a card in a card |
| Badge | A word on a row or card. It can't be pressed | See rule 5 |

So the open ask is a card, and every update and notice is a row, with its padding the same at rest as
on hover: ![Updates as rows, drawn by hand](world-class-ui-visual-language/updates-after.png)

A settings row has no hover ground, because it is not pressed: 8 above and below, no line between.

## 3. The persona's mark and its state

The lower end corner of the mark is cut away in a round bite, and the state's shape stands in it.
Everything stays inside a box of 24, so no neighbour, clip or ring can cut it. The letters move up 2 px
to clear the bite. It is 20 px everywhere: in tabs and pane heads too, where today's 16 smears.

![Every state at twice its real size](world-class-ui-visual-language/marks.png)

| State | Shape | Look |
| --- | --- | --- |
| Waiting on you | A raised hand | Filled, `needs-you.base` |
| Stuck? | ? in a disc | Filled, `state.unreadable` |
| Failed | × in a square | Filled, `state.failed` |
| Working | A block cursor, solid | Grey |
| Idle | The same cursor, hollow | Grey |
| Waiting on a chat | An hourglass | Grey |
| Done | A tick | Grey |
| Can't tell | A short dash | Grey |
| Hibernated | A moon | Grey |

- **Why shapes must carry it.** "Needs you" and "failed" are the same colour to the eye: `#f0aaa5` and
  `#f0aaa2`, 0.004 apart in OKLab, where 0.02 is the least a person can see. The values stay.
- **Loud is told by mass, not only by colour:** larger and filled. The last line of the picture has no
  colour, and the three still stand out.
- **Why a cursor.** A terminal draws a solid cursor where it is live and a hollow one where it is not.
  Working and Idle are that pair. It is also not a circle, Linear's shape for a state, from memory.
- **A ninth state.** `CONTEXT.md` lists Hibernated, and the ticket says eight. It gets its shape now.
- **High contrast** needs no other drawing: grey becomes `text.secondary`. In forced colours the shape
  takes the system's text colour and the mark an edge.
- **The other way,** drawn too: fill the whole mark with the loud colour. It carries further, but hides
  which persona it is, and seven in one list shout.
- **Nothing moves here** except the hand, which knocks when it arrives, as today.

**A count on a project** (rail) uses the same bite, so it can't run into the next project.

## 4. Type

| Role | Size, weight | For |
| --- | --- | --- |
| Title | 18, 600 | A settings page, a dialog. One per surface |
| Heading | 15, 600 | A group on a page |
| Body | 13, 400 | Names, labels, controls. 600 for a side view's own name and for what is unread |
| Small | 12, 400 | Help, facts, times, table heads, group names in a list |

![General with the four sizes](world-class-ui-visual-language/settings-after.png)

- Today's page title is 15, a row's label 14 and a group 13, so the group is smaller than what it holds.
- **Weight 500 goes.** At 13 px it is hard to tell from its neighbours.
- **No capitals.** "TODAY" and "SIGNED IN WITH" become "Today" and "Signed in with", in the quiet tier.
- **11 px stays only inside a mark**: initials, a count, a key.
- **Mono** is for commands, output, paths, hosts, keys and values to copy. A row's name is never mono,
  whatever it names: 26 branches in mono are a wall. The command in an ask stands on the terminal's own
  ground, so what you allow looks as it will when it runs.

## 5. Badge, dot, count or words

Ask in order:

1. **Does it wait for you, outside a list?** A count, 1 to 9, then 9+.
2. **Did something inside go wrong, and is the thing itself out of sight?** A dot, coloured.
3. **Is it a chat's state?** Its shape, on the mark.
4. **Is it a status that few rows have, and that changes what you would do?** A badge: "stale", "signed
   out". One word or two, a grey ground, no edge, never the accent.
5. **Otherwise:** plain words. "2 changed" is plain words.

**The test for 4:** if more than half of a list's rows wear the badge, it is a column or a word. Unread
is weight 600, not a dot, a word and an edge.

## 6. Depth

- **Three grounds:** the desk (`surface.base`, behind everything), the sheet (`surface.raised`, a column
  or a pane) and what floats (`surface.overlay`). A card is a sheet's own inset, one step back to the
  desk's ground. Hover and chosen are states, not grounds.
- **One shadow,** `elevation.overlay`, on menus, dialogs, popovers, tooltips and a pane being dragged.
- **To separate two things:** space first, then a ground, then a line. A line is left for two panes that
  touch, the tree, and the edge of a list scrolled under its header. Rows of Settings get space instead.
- **A corner inside a corner** is the smaller one: 12 a sheet, 10 what floats, 8 a row or a button, 7 a
  mark.

Doubtful: a menu over a sheet in dark, with no edge and a shadow on near black. The prototype has to
show it; if it sinks, it gets a line.

## 7. Buttons

![Buttons in every state](world-class-ui-visual-language/buttons.png)

| Level | For | Look |
| --- | --- | --- |
| **Main** | What you came to do. **One per surface**, or none | Filled lavender |
| **Plain** | Other answers | `control.base` |
| **Quiet** | Icons in a header, ⋯, ways on | No ground until hover |
| **Allow** | A grant. Never main | Plain, with the accent's edge and the lock |
| **Danger** | What can't be undone | Plain, with words in the danger colour |

- **Off:** every level drops its fill and edge and takes the plain ground with faint words: 3.27 : 1 in
  dark, 3.33 in light, against **1.18 and 1.33** now for the main one. The lock stays.
- **Working:** the words change ("Creating persona") and a block cursor takes the icon's place. The
  width was kept from the start, as `ui/button` does now. When it starts and blinks is #10903's.
- **Goes:** `soft-accent`, `warning-soft`, `link` and `quiet-link`. A link is words in a sentence.
- Buttons stand 8 apart. Accounts has two main ones today.

## 8. Icons

- **16 px, 1.5 thick,** Lucide's outline. The default draws 1.33 at this size.
- **Aligned by eye:** its middle on the middle of the words' small letters.
- **Alone, without words, only these:** × + ⋯ search, back, a chevron, copy, stop, split, and the side
  bars' own. Each has its name in a tooltip. Anything else has words or is only words.
- **One thing, one icon.** The hand is only "waits for you". A state's shape is never a button.
- **File icons are one grey.** Eight hues in Explorer break "colour means needs you or went wrong".

## 9. Colour

- **Lavender has three uses:** the main button and Allow's edge; where you are (caret, chosen, outline,
  ring); and on (switch, tick). Never a badge, a "new" dot, a card's edge or a state.
- **A workspace's colour stays on its chip** in the strip and in the switcher. Today it turns the accent
  of the whole window, so in the busy scene purlis is blue: a blue ring, blue icons, a blue main button.
  Settings, opened over the same window, is lavender.
- **Initials** keep their persona's colour, on a wash of it (20%), so the mark also shows on a chosen
  row. Automatic picks come from green, teal, blue, purple and pink only. Red and orange are drawn
  almost grey today (`#b1a4a2`, `#b1a59b`), since they are held apart from the alarm colours, and
  yellow sits beside them. One a person chose is still honoured.

## 10. What makes it purlis

Cover the logo. These three have to be enough:

1. **The mark with its cut corner.** Every agent has a face, and its state is part of the face.
2. **The block cursor.** Working, the caret on the chosen row and a button at work are one shape, taken
   from the terminal that purlis is built around.
3. **The line from chat to chat.** One person asks an agent, which asks others. That line, with the same
   round turn, is drawn in Chats, before "from …" in a chat's card, and in an ask that came from a
   sub-chat.

**What we avoid, so that it does not read as Linear:** circles and pies for a state; grey without a hue;
hairlines around everything; a glow or a gradient; shortcuts printed on every button; one flat list of
issues as the shape for everything.

**It would be wrong if** someone who sees the Chats column and one pane, without the name, says "Linear"
or "VS Code", or can't say which chats work.

## What it replaces, and what a custom theme sees

Every token and part stays valid. A theme that names a value keeps it; what it leaves out follows the
window (#10898).

| | Written rule it replaces in `design-system.md`, or ruling | Custom theme |
| --- | --- | --- |
| 1 | The edge on a chosen row (R21 in `tree.css`, `list.css`) | `list.selected-edge` colours the caret. `space.3` is still read, by nothing of ours |
| 2 | One guide per level (#1672); hairlines between rows (#2877, "the lines between rows"); counts as pills on tabs | `tree.guide` colours the new line. `separator.width` still sets what lines are left |
| 3 | One colour for each state (ADR 0121, decision 17), already changed by #10899 | Its three loud colours are used; the state tokens it names for the others stay valid for words and builds |
| 4 | The table under "Text roles"; "The section label, one spelling"; `xl` is only for marks (#6390); three weights | Its own sizes count. A theme that made `font-size.xl` large for marks gets large titles |
| 5 | "Counts are one pill" | None |
| 6 | "Separators stay inside surfaces" (#2877) | A theme with lines keeps them: `panel.border-width`, `border.control` |
| 7 | The ten variants. #3177's filled main button stays | Two new tokens for pressed. Their default is derived from the theme's own hover, so no foreign colour appears. **#10898 says a new token starts as the value that drew its part before; that would draw no press.** The two have to agree |
| 8 | Lucide's default thickness | A theme's own icon set is drawn as it is |
| 9 | A workspace's colour turns the accent (ADR 0048, and the maintainer's own request, charter-app#281) | Only Purlis's own tint list changes. A theme with its own list keeps it; one that extends Purlis gets the short one |

## The maintainer's to judge by eye

1. **Lavender everywhere, or the workspace's colour?** You asked for the colour once, and today you said
   the lavender accent stays. I recommend lavender, with the colour on the chip. Shown both ways.
2. **Grey working chats with a block cursor.** Is it read as "working" without being told?
3. **The chevron at the end** of a row.
4. **The caret** against a full outline on the chosen row.
5. **No capitals** and no weight 500.

## What the prototypes have to show

- **Chats** at 201 and 260 px: nine states, four levels, a long name, hover with ⋯, folded with "3 ›".
- **One list each** of 24, 28 and 44, side by side, at rest, hovered, pressed, chosen and with the ring.
- **An open ask** as a card over rows, its command on the terminal's ground.
- **General and Accounts** with four sizes, one main button and no lines.
- **A menu and a dialog** in dark, for the edge.
- The same in light, high contrast and one custom theme with square corners and lines.
- The window with a blue and an orange workspace, both ways.

## What was tried, and what was not

Tried in Chromium on the busy scene: rules 1, 2, 3 and the lavender of 9 in the window, dark and light;
rule 4 on General and Accounts; Updates drawn by hand; marks and buttons as a sheet of their own, which
uses the system's font. Contrasts are calculated from Purlis's own values.

**Not tried:** WebKit, Linux, high contrast in the window, forced colours, larger text, compact density,
right to left, motion, a custom theme, and whether anyone understands the cursor. No lint named here has
been written.
