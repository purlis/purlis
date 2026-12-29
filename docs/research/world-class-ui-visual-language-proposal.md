# What makes it purlis: the visual language as rules

For [#10900](https://github.com/purlis/purlis/issues/10900), part of the map
[#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29 against `e19e37b86`.
**Second version**, after a separate session argued against the first. Nothing is built until the
maintainer has seen a prototype. It fits what may be visible (#10899), the layout (#10902) and what an
action answers with (#10903).

## The rules

| | Rule | Numbers | Held by |
| --- | --- | --- | --- |
| **1** | **Two edges, one scale.** In a panel, boxes start 8 px from its side and words 16 px, left and right alike. A state never changes size or padding | 4, 8, 12, 16, 24, 32; 2 only between rows | Lint on the scale; a story check that every state has one size |
| **2** | **One row.** Mark, name, one fact, fold. No ground at rest | 28 high; 44 with a second line; 24 for files. 2 between. 16 per level | Story check on height and columns |
| **3** | **An agent at work is lit.** Its mark is filled and its name at full strength; the others have an outlined mark. The state's shape sits in the mark's cut corner | Box 24, mark 20, shape 13 loud, 11 quiet | Story: no two outlines alike, nothing outside the box; contrast test |
| **4** | **Four sizes, two weights.** Mono only for what a machine said or will run | 18, 15, 13, 12; 400 and 600 | Type guard |
| **5** | **Words first.** A number waits for you, a dot went wrong, a badge is a rare word | 1 badge a row | A scene count; the rest is a reviewer's |
| **6** | **Three grounds.** A shadow only on what floats, a line only between panes and down a tree | 3 grounds, 1 shadow | Lint on `box-shadow` and borders |
| **7** | **Three levels of button and two special ones, each a step from whatever it stands on.** One main button on a page, dialog, card or pane | 28 high; rest and hover 1.16 apart, pressed at least 1.25 from hover | Lint on variants; contrast test on all three grounds |
| **8** | **A control you pick from is a plain button; only one you type in has an edge** | 28 high, 240 wide, one column | Lint on the families; story check |
| **9** | **One icon size and weight.** An icon stands alone only if it is on a short list | 16, drawn 1.5 thick; 12 for a chevron | Lint on size and the list |
| **10** | **Lavender means: the main answer, where you are, on.** A workspace's colour stays on its own chip | 3 uses | Token lint; the theme's tint list |
| **11** | **Three things are purlis's own:** the lit mark with its cut corner, the block cursor for work, the line from chat to chat | | Taste: a reviewer's |

**The largest change** is rules 2, 3 and 11 together. Drawn with injected styles on the real busy
window, side column 201 px wide:

| Today | With the rules, dark | Light |
| --- | --- | --- |
| ![Today](world-class-ui-visual-language/chats-before.png) | ![Dark](world-class-ui-visual-language/chats-after.png) | ![Light](world-class-ui-visual-language/chats-after-light.png) |

Names show 10 to 24 characters, 18 on average over thirty rows (measured), against about 2 today
(#10899's figure). The rail, header and panes are not redrawn.

## 1. Spacing and states

- **Two edges.** A chosen row, a field and a card are boxes: they start at 8. Titles, names and marks
  start at 16. The audit found 84 stray left edges.
- **A card has 12 on all four sides**, a dialog 24.

| State | How it is drawn |
| --- | --- |
| Rest | No ground |
| Hover | The first step (rule 7) |
| Pressed | The third step. A chosen row keeps its caret |
| Chosen, in a list | `list.selected`, and a **caret**: a plain edge, 3 x 14, at the row's start, in the accent |
| Chosen, a tile, a picture or a segment | An outline in the accent. Outside a tile, so it takes no room |
| Keyboard | The focus ring: inside a row, outside a button |

**Why a caret.** The chosen and the hovered ground differ by 1.0 : 1 (measured), so the edge alone
tells them apart. Today it follows the round corner and looks like an open bracket. An outline on every
chosen row is too strong; on a project, as the maintainer asked, there is room.

## 2. The row

| Column | Holds |
| --- | --- |
| 8 | Padding, or the caret |
| 16 per level | The line from its parent |
| 24 | The persona's mark, or a 16 icon in the middle. A list without marks has no such column |
| 4 | Gap |
| The rest | The name, cut at its end only |
| At the end | One fact, as plain words. Folded, the count takes its place: "3 ›" |
| 8 | Padding |

- **On hover or focus**, ⋯ lies over the end of the name with a short fade, and nothing else does below
  260 px. An open parent shows its chevron then too. At rest the line says that it has children.
- **The line** starts under the parent's mark, turns with a 6 px round corner into each child and ends
  at the last. It is the phone's drawing (`ui/list/list.css`). It is drawn for
  at most three steps, then the level is only said.
- **In a file tree** the chevron stays in front, rows are 24 high, and only the straight lines are drawn.
- **44 high** is for a row whose second line says *why*: Updates, Notices, an ask that is not open.

| It is a | When | It looks like |
| --- | --- | --- |
| Row | One of a list, pressed as a whole | No ground until hover |
| Card | It holds buttons of its own, or a picture to choose | A ground, 12 inside. Never a card in a card |
| Badge | A word on a row or card. It can't be pressed | See rule 5 |

So the open ask is a card, and every update and notice is a row:
![Updates as rows, drawn by hand](world-class-ui-visual-language/updates-after.png)

## 3. The persona's mark, lit or not

The lower end corner of the mark is cut away in a round bite, and the state's shape stands in it. All of
it stays inside a box of 24, so no neighbour, clip or ring can cut it. It is 20 px everywhere, in tabs
and pane heads too.

![Every state at twice its real size](world-class-ui-visual-language/marks.png)

| State | Shape | Mark | Name |
| --- | --- | --- | --- |
| Waiting on you | A raised hand, `needs-you.base` | Lit | Full |
| Stuck? | ? in a disc, `state.unreadable` | Lit | Full |
| Failed | × in a square, `state.failed` | Lit | Full |
| Working | A solid block cursor, 7 x 11, `text.primary` | Lit | Full |
| Idle | The same cursor, hollow, grey | Outlined | Full: it is left for you |
| Done, not looked at yet | A tick, grey | Outlined | Full, 600 |
| Done and read | A tick, grey | Outlined | Muted |
| Waiting on a chat | An hourglass, grey | Outlined | Muted |
| Can't tell | A short dash, grey | Outlined | Muted |
| Hibernated | A moon, grey | Outlined | Muted |

- **Lit** is the persona's colour at 34% with letters in `text.primary`. **Outlined** is a 1 px edge in
  that colour with letters in it.
- **Strength says who works or waits; weight says there is news.** They are two scales, so they don't
  fight: a working chat with news is lit, full and 600 ("Review the storef…" above). News always brings
  a name to full strength, so no name is muted and bold.
- **A muted name reads everywhere:** 6.4 : 1 at rest, 5.4 hovered and 5.4 chosen in dark; 5.8, 4.9 and
  4.9 in light. A full name is 2.1 to 2.3 : 1 stronger.
- **Colour still means only "needs you" or "went wrong"** (#10899). Those two are the same colour to the
  eye (0.004 apart in OKLab), so the shape tells them apart. The picture's last line has no colour.
- **On a screen that is not Retina** (one pixel per pixel, enlarged) all outlines differ:
  ![Shapes at one real pixel](world-class-ui-visual-language/quiet-1x.png)
- **Letters** are 10 px, and 8 where a pair is wider than 17: at 10 px "WW" is 20.0 wide, the whole mark.
- **High contrast:** grey becomes `text.secondary`. In forced colours a lit mark is filled with the
  system's text colour, an outlined one has an edge.

**A count on a project** (rail) uses the same bite.

## 4. Type

| Role | Size, weight | For |
| --- | --- | --- |
| Title | 18, 600 | A settings page, a dialog. One each |
| Heading | 15, 600 | A group on a page |
| Body | 13, 400 | Names, labels, controls. 600 for a side view's own name and for news |
| Small | 12, 400 | Help, facts, times, table heads, group names in a list |

- **Weight 500 goes**, and so do capitals: "SIGNED IN WITH" becomes "Signed in with", in the quiet tier.
- **Below 12 only inside a mark**: initials, a count, a key.
- **Mono** is for commands, output, paths, hosts, keys and values to copy. A row's name is never mono.
  The command in an ask stands on the terminal's own ground.

## 5. Badge, dot, count or words

Ask in order:

1. **Does it wait for you, outside a list?** A count, 1 to 9, then 9+.
2. **Did something inside go wrong, out of sight?** A dot, coloured.
3. **Is it a chat's state?** Its shape, on the mark.
4. **Is it a status that few rows have, and that changes what you would do?** A badge: "stale", "signed
   out". One word or two, a grey ground, no edge, never the accent.
5. **Otherwise:** plain words. "2 changed" is plain words.

If more than half of a list's rows wear a badge, it is a word.

## 6. Depth

- **Three grounds:** the desk (`surface.base`), the sheet (`surface.raised`, a column or a pane) and what
  floats (`surface.overlay`). A card is one step back to the desk's ground.
- **One shadow,** `elevation.overlay`, on menus, dialogs, popovers, tooltips and a pane being dragged.
- **To separate two things:** space first, then a ground, then a line. A line is left for two panes that
  touch, the tree, and the edge of a list scrolled under its header.
- **A corner inside a corner** is the smaller one: 12 a sheet, 10 what floats, 8 a row or a button, 6 a
  mark.

Doubtful: a menu over a sheet in dark, with no edge. If it sinks in the prototype, it gets a line.

## 7. Buttons

Today a plain button's ground is the dialog's own ground, 1.0 : 1, so Cancel is a bare word. Before and
after, with the real dialog:

![A dialog before and after](world-class-ui-visual-language/dialog.png)

| Level | For | Look |
| --- | --- | --- |
| **Main** | What you came to do. **One**, or none | Filled lavender |
| **Plain** | Other answers | The first step |
| **Quiet** | Icons in a header, ⋯, ways on | No ground until hover |
| **Allow** | A grant. Never main | Plain, with the accent's edge and the lock |
| **Danger** | What can't be undone | Plain, with words in the danger colour |

**The steps are see-through**, `text.primary` laid thinly over whatever is under it, so a button shows on
the desk, the sheet and a dialog alike:

| | Dark | Light | Contrast on the three grounds |
| --- | --- | --- | --- |
| First: a plain button at rest, a row hovered | 6.5% | 8.5% | 1.16 to 1.18 from the ground |
| Second: a button hovered | 12% | 16% | 1.16 to 1.18 from the first |
| Third: anything pressed | 20% | 27.5% | 1.27 to 1.28 from the second; a row 1.47 or more |
| Main: rest, hover, pressed | `#6d58bb`, `#7764c0`, `#5f4ca6` | the same | 1.16, then 1.42; white words 4.8 or more |

![Every kind at rest, hovered, pressed and off, on a dialog's ground](world-class-ui-visual-language/pressed.png)

- **Words on the third step:** primary 7.0 : 1 or more, danger 4.6, secondary 5.2. Quiet and muted words
  would be 2.8 to 3.9, so they become secondary while pressed. On a menu, a hovered row's quiet words
  become muted.
- **A link** has no ground: underlined on hover; pressed, its words turn primary (1.7 dark, 2.0 light).
- **High contrast** has the same steps, with words a tier stronger. A plain button's edge is `text.muted`
  there, or it falls under 3 : 1 while pressed.
- **Off:** the first step and quiet words, 4.2 : 1 or more, for every level. The main one is 1.18 : 1
  today. The lock stays.
- **Working:** the words change ("Creating persona") and a block cursor takes the icon's place. The width
  is kept from the start. When it blinks is #10903's.
- **Goes:** `soft-accent`, `warning-soft`, `link`, `quiet-link` and Danger's red hover.

## 8. Controls

![Settings controls before and after](world-class-ui-visual-language/controls.png)

| Control | Look |
| --- | --- |
| Select | A plain button, with its chevron at the end. "Not set" in muted words |
| Text field, combobox | A sunken ground and an edge at 3 : 1. The edge says "type here" |
| Segments | One plain ground. The chosen one has an outline in the accent and primary words, the others secondary |
| Switch, checkbox, radio | Lavender when on, an edge at 3 : 1 when off |

- **One column, one width:** they all start at one edge and are 240 wide, a number 80. ⋯ stands 8 px
  after that column, not at the far side of the page, and only on hover or focus.
- **A refused value** changes the edge and says why under it. A select gets the edge then.
- **A settings row** is not pressed, so it has no hover ground: 8 above and below, no line between.

## 9. Icons

- **16 px, 1.5 thick,** Lucide's outline.
- **Alone, without words, only these:** × + ⋯ search, back, a chevron, copy, stop, split, and the side
  bars' own. Each has its name in a tooltip.
- **A state's shape is never a button.** The hand is only "waits for you".
- **File icons are one grey.** Eight hues in Explorer break "colour means needs you or went wrong".

## 10. Colour

- **Lavender has three uses:** the main button and Allow's edge; where you are (caret, chosen, outline,
  ring); and on. Never a badge, a "new" dot, a card's edge or a state.
- **A workspace's colour stays on its chip** in the strip and in the switcher. Today it turns the accent
  of the whole window, so in the busy scene purlis is blue. The cost: workspaces are
  harder to tell apart at a glance.
- **Automatic persona colours** come from green, teal, blue, purple and pink only. Red and orange are
  drawn almost grey today, since they are held apart from the alarm colours. One a person chose is still
  honoured.

## 11. What makes it purlis

1. **The lit mark.** Every agent has a face, its state is part of the face, and at work it is switched on.
2. **The block cursor** means work, in a chat and in a button, and nothing else.
3. **The line from chat to chat.** One person asks an agent, which asks others. The same round turn is
   drawn in Chats, before "from …" in a chat's card, and in an ask that came from a sub-chat.

Rows, grounds and buttons are any good dark tool's, and should be. **What we avoid:** circles and pies for
a state; hairlines around everything; a glow or a gradient; shortcuts printed on every button.

**It would be wrong if** someone who sees the Chats column and one pane, without the name, says "Linear"
or "VS Code", or can't say which chats work.

**Tried and dropped:** a brighter line down to the chat that waits. The hand already says it, and with
seven waiting most lines would be bright.

## What it replaces, and what a custom theme sees

Every token and part stays valid. A theme that names a value keeps it; what it leaves out follows the
window (#10898).

| | What it replaces in `design-system.md`, or a ruling | Custom theme |
| --- | --- | --- |
| 1 | The edge on a chosen row (R21) | `list.selected-edge` colours the caret |
| 2 | One guide per level (#1672); hairlines between rows (#2877) | `tree.guide` colours the line |
| 3 | One colour for each state (ADR 0121, decision 17), already changed by #10899 | Its three loud colours are used; the other state tokens stay valid for words and builds |
| 4 | "Text roles"; "The section label"; `xl` only for marks (#6390) | Its own sizes count. A large `font-size.xl` gives large titles |
| 5 | "Counts are one pill" | None |
| 6 | "Separators stay inside surfaces" (#2877) | A theme with lines keeps them |
| 7 | The ten variants; #3177's hover, not its fill; the check's pair of quiet words on `control.hover` | Two new tokens, `control.pressed` and `accent.fill-pressed`. Unnamed, they are worked out from its own hover: same hue, 1.27 : 1 further from rest, or the other way where words would fall under 4.5. **#10898 starts a new token at the value that drew its part before; that would draw no press.** The two have to agree |
| 8 | The select drawn as a text field (`select.css`) | `border.input` still draws text fields |
| 9 | Lucide's default thickness | Its own icon set is drawn as it is |
| 10 | A workspace's colour turns the accent (ADR 0048, charter-app#281) | Only Purlis's own tint list changes |

A theme that names a solid `control.base` equal to its dialog's ground gets a warning, not a refusal.

## The maintainer's to judge by eye

1. **Lavender everywhere, or the workspace's colour?** You asked for the colour once, and today you said
   the lavender accent stays. I recommend lavender, with the colour on the chip. Shown side by side.
2. **The lit mark.** Can you say who works before you read a word?
3. **The chevron** that shows only on hover, or when folded.
4. **Selects without an edge**, beside a text field with one.
5. **No capitals** and no weight 500.

## What the prototypes have to show

Chats with every state, hover and folds at 201 and 260 px (#10905, #10906, #10907, #10913 share these
scenes); one list of each row height; an open ask over rows; General and Accounts; a menu and a dialog in
dark; a press that can be felt. Each also in light, high contrast and one custom theme, and the window
with a blue and an orange workspace, both ways.

## What was tried, and what was not

In Chromium, dark and light: Chats, Settings controls and one dialog in the real window; Updates by hand;
marks and buttons on sheets of their own, in the system's font. Contrasts are calculated from Purlis's own
values. **Not tried:** WebKit, Linux, high contrast in the window, forced colours, larger text, right to
left, motion, a custom theme, whether the theme check accepts see-through values for `control.*`, and
whether anyone but us reads the lit mark. No lint named here has been written.
