# What may be visible by default, and how much: a proposal

For [#10899](https://github.com/purlis/purlis/issues/10899), part of the map
[#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29 against `e19e37b86`.
**This is a proposal.** A second session argues against it before anything is recorded, and nothing
is built until the maintainer has seen a prototype.

## The card

Everything drawn has one **rest level**: **always**, **on hover or focus**, **one step away** or
**gone**. (Not just "level": that word already means You, Project and Workspace in Settings.)

Ask in order. The first yes decides.

| | Question | Rest level |
| --- | --- | --- |
| 0 | **Danger?** Is it less protected than usual, about to lose work, or the way to stop something running? | Always |
| 1 | **Said already?** Can it be read in view now, on the thing itself? The thing always keeps its own; only the places around it give way. | Gone from here |
| 2 | **Would I miss it?** Without it, would I miss something waiting for me, lose my place, or not see what is running or what to do next? | Always |
| 3 | **Is it for what I point at?** Does it act on the one row or pane under my pointer or keyboard? | On hover or focus |
| 4 | **Would someone look for it?** | One step away |
| | None of these | Gone |

The answer may change with the state: context at 33% is one step away, at 90% it is "always".

## The limits

**Gates** hold for one part whatever the data, so a story or a guard test can check them.

| | Limit | Today | Why this number |
| --- | --- | --- | --- |
| G1 | A row has its name, **1** state mark, on its icon, and at most **1** more fact | A chat row has up to 3 marks | Zed's default is one mark per fact; "one more" is judgement |
| G2 | A row draws **0** actions at rest and at most **2** on hover or focus, ⋯ included. A row that asks draws its answers, at most **3** | An ask draws 6 | Fluent says 1 to 2. An ask's answers are what to do next |
| G3 | A view's header has its title, at most **2** actions (one main, then ⋯) and at most **1** line under it: a field or a switch | Chats: 3 actions and 4 lines. Notices: 7 filters | Apple says one main action. The audit's best mark is 6 controls in a whole view |
| G4 | Outside a view's own list, **a number only counts what waits for the person**. One cap everywhere, 99+ | 4 kinds of number on the side bars, two caps | Apple, Windows |
| G5 | **1** coloured signal per row or button, and only for "needs you" or "went wrong" | Working, new, unsaved and chosen are coloured too | 38 of 70 marks ask for nothing |
| G6 | A side bar has at most **6** icons, More included | 6 and 8 | VS Code says 3 to 5; six keeps every left view |
| G7 | Whatever shows on hover also shows on focus, has a row in a menu **and** the palette, and has a way in without hover | Partly | WCAG 2.1.1; Raycast's return from hidden actions |
| G8 | On a Settings page, help at rest is **1** sentence of at most 25 words per row and per introduction | Up to 7 lines | 25 words is already the audit list's limit for a sentence |

**Reports** grow with the person's data, so a fixed limit on them would fail an honest window. They
are counted on the same invented scene for every pull request. When a surface is rebuilt, its number
becomes "no worse than this".

| Whole window, scene `busy` | Today | Under the rule | Aim |
| --- | --- | --- | --- |
| Controls | 132 | about **83** | 90 |
| of those, standing whatever the data | not counted | about 50 | 55 |
| Marks, by hand | 70 | about **32**, 22 of them coloured | 35 |
| Marks that say "waits for you" | 26 | 16 | 16 |
| Places one permission ask shows | about 17 | 4 | 4 |
| Coloured signals, by script | 76 | about 40 | 45 |
| Badges, by script | 54 | about 21 | 25 |
| Words before the first setting | up to 296 | 40 | 40 |

**This does not reach the audit list's best mark.** That asks for 24 controls in the whole window. The
busy scene has 33 that *are* its content: 7 projects, 5 workspaces, 3 tabs, 3 pane names, 9 folds and
6 answers.
The list should score standing controls instead.

## What the window comes to

Today's split is my own count from the picture, except Asks (12) and the panes (41), which the audit
counted. It adds up to 132 and fits each surface's audit score, but no script made it. Everything
under "After" is worked out by hand. The bottom panel is kept, to compare like with like.

| Where | Controls today | After | What is left | Marks today | After |
| --- | --- | --- | --- | --- | --- |
| Title bar and workspace strip | 14 | 10 | Home, 5 workspaces, their list, ✋, saving, Stop everything | 14 | 6 |
| Project rail | 9 | 8 | 7 projects, + | 10 | 2 |
| Left bar | 6 | 6 | | 2 | 0 |
| Right bar | 8 | 6 | 5 views, More | 7 | 2 |
| Chats | 16 | 10 | +, ⋯, field, 7 folds | 13 | 9 |
| Tabs | 8 | 6 | 3 tabs, one ×, +, "2 more" | 5 | 3 |
| Panes (3) | 41 | 15 | Front pane 8, the others 4 and 3 | 8 | 4 |
| Asks | 12 | 10 | ⋯, 3 scopes, and **two** asks with 3 answers each | 7 | 2 |
| Repos | 3 | 2 | Folds | 4 | 4 |
| Memory | 4 | 3 | +, ⋯, field | 0 | 0 |
| Status bar | 6 | 2 | What runs, what is broken | 0 | 0 |
| Handles between regions | 5 | 5 | Not drawn at rest, but counted | 0 | 0 |
| **Total** | **132** | **83** | | **70** | **32** |

- **With every pane's buttons always drawn** (#5318), the panes come to 23 and the window to **91**.
- **If the layout proposal (#10902) stands**, the bottom panel's 5 controls go too: about 78. Nothing
  else here depends on it.
- **The 40 signals** are 22 coloured marks, 4 numbers the script counts twice, and 14 coloured
  initials and chosen icons. Those 14 are not marks; their colour belongs to #10900.

## Twenty real things

| Thing | First yes | Rest level | |
| --- | --- | --- | --- |
| "Stop every chat" in the title bar | 0 | Always | |
| "No sandbox" on a pane's foot | 0 | Always | **Was silly:** hidden, since nothing waits. Question 0 mends it |
| Stop on a working pane | 0 | Always | **Was silly:** hover only, while a chat runs wild. Same mend |
| The hand on a waiting chat's own row | 1, but it is the thing itself | Always | **Was silly:** gone, because the ✋ says it. "The thing keeps its own" mends it |
| The same hand on its parent's row | 1 if the child is in view, else 2 | Gone, or always | |
| Ring on a working chat | 2 | Always, without colour | **Was silly:** hidden. "What is running" mends it |
| Tick on a done chat | 4 | One step: its card | |
| Hourglass, waiting on a chat | 2 | Always, drawn as working | Its work goes on elsewhere |
| 30 on the Chats icon | 1 | Gone | |
| 9+ on another project | 2 | Always | |
| Amber "unsaved" dot on every project | 4 | One step: the project's card | Shown when about to lose work, by question 0 |
| 15 on Updates | 4 | A dot at most | G4 |
| Split right, in the pane in front | 3 | Shown, since that pane has focus | |
| Split right, in another pane | 3 | On hover or focus | The maintainer's to judge, below |
| `ctx 33%` | 4 | One step: the chat's card | Always from 75% |
| "in storefront" on a branch under storefront | 1 | Gone | |
| Project and workspace in the status bar | 1 | Gone | |
| "All chats" button | 4 | One step | |
| Filter chats field | 2 | Always | Finding your place in 238 chats |
| 130 words of help on "Your level" | 2 | First sentence always, the rest one step | **Was silly:** all of it, as "what to do next". G8 mends it |

**Still a judgement:** question 2 stretches if someone wants it to. The guard against that is G1 to
G6: when a place is full, something must leave before something enters.

## Before and after

| Place | Stays | Moves one step or to hover | Goes |
| --- | --- | --- | --- |
| **Chats header** | "Chats", +, ⋯, one field | "All chats", Workspace or All, "needs you" and "working": choices that open under the field when it has focus. "Clear finished": the group's ⋯ | The project and workspace as heading; the unseen "Go to" button |
| **Chats rows** | Persona's icon with the state merged in, name, one fact | ⋯ over the row's end, without keeping room. Persona's name, exact state, notices: the card | A second hand, the bell, ticks, colour on working. New: "3 more wait below", only when true |
| **Pane head in front** | Persona and state, name, Stop or Answer, ⋯, splits, Close; the bell while it holds something | Brief, activity: ⋯ | A bell with nothing in it |
| **Other pane heads** | Persona and state, name, Stop or Answer | ⋯, splits, Close: on hover or focus, **over** the end of the line, so nothing shifts | Room kept for hidden buttons, which cuts names today |
| **Pane notices** | One line, partly open, with one button, **only for what needs an action** | The rest: behind the bell | The empty strip; numbers on the bell |
| **Pane foot** | Its line; "from …"; work item; skills warning; sandbox when off; workspace when it is not the one in front; `ctx` from 75% | Harness, cache, lower `ctx`: the card | |
| **Title bar** | Home, workspaces, ✋, one saving control when there is something to save, Stop everything | About: palette and the app's menu. Save: inside the saving control | An app update until it is ready |
| **Workspace strip** | Name, and one dot when it waits and is not in front | How many wait, what works there: the switcher | Number, ring, ▲ and pip together; the worst one speaks |
| **Project rail** | Projects, +, a number on *other* projects that wait | Hide the rail: palette and right-click. Unsaved: the project's card | Its own project's number, which the ✋ says |
| **Left bar** | Its six icons | | Counts of chats and files |
| **Right bar** | Asks, Updates, Notices, Memory, Todos, More | Sessions, Personas, Vaults, extensions: under **More**, by name. An open one shows its icon, and a person can pin any | Counts of todos and updates. At most one dot per icon |
| **Asks** | Title, ⋯, three scopes, then: **what is asked**, which chat, three answers | Quiet now, Snooze all: the header's ⋯. Snooze, Stop: the row's ⋯. Go to chat: a press on the row | Scope counts, the second name, "Asks your permission", the shield, the second time |
| **Updates** | Title, ⋯, one switch, rows | Mark all read, Dismiss all: ⋯ | The second "Project" switch, "UPDATES", the word "new" |
| **Notices** | Title, ⋯, field, rows with what needs an action first | Seven filters: under the field, on focus. Dismiss all: ⋯ | "NOTICES", "Other notices", "Dismissed (0)" |
| **Tabs** | Name, one state on the icon, × on the front tab, +, "2 more" | Tile all: palette and the tab's menu | The hand beside an hourglass; the front tab's mark when its panes show it |
| **Status bar** | Running chats and builds, Doctor when it found something, extensions | Copy project path: palette, project's menu | Project, workspace, todos, branches, "ws", Notices |
| **Settings page** | Name, one sentence, each row's label, control and one sentence | The rest of the help: one **More** per row. "Kept in … · Edit as TOML": the page's ⋯ | The page's name as its first row; a warning repeated on top of its own row |

**The ×** on side views goes too: the pressed icon puts the side away, as it already does on the left.
"Put away" is also in ⋯.

## How a person finds what is hidden

- **Keyboard.** Focus counts as hover: a focused row or pane shows its actions. F6 goes from region
  to region, as today. Shift+F10 opens the menu that ⋯ opens. When a pane's buttons are not drawn,
  they are also not Tab stops until focus is in that pane.
- **Touch.** Where there is no hover, each row and pane head always draws its ⋯, and only that. Chat
  rows do this today. Press and hold opens the same menu.
- **Screen reader.** Nothing is hidden from it by quietness: each icon's name still says the count
  and the exact state ("writer, needs you, 2 notices"). Actions are reached by ⋯, always in the tree.
- **Palette.** Every action moved here is a row in it, found by its old name too. G7 checks it.
- **First day.** The main action and ⋯ are always drawn, so each view shows a way in. An empty view
  says its one next step. No tour.
- **After the change.** For one release, the first press in a changed view shows one line saying where
  things went, with Dismiss. The changelog lists every move.

## Never hidden, whatever the limits say

1. An ask that stops a chat, with its answers, at least at the ✋.
2. That a chat runs without its sandbox, or with less than the project sets.
3. Stop everything, and "Stopped · Re-arm".
4. An error, until it is fixed or dismissed. That includes two Settings warnings that mean no chat can
   start, and an ended forge sign-in: today they show almost nowhere.
5. Work about to be lost: a failed save, a conflict.
6. Where the keyboard is, and which project, workspace and chat are in front.
7. A way back to anything put away.

If these alone break a limit, the limit gives way and the report says so.

## Reasons, strongest objections, and what would change my mind

**One test, in order.** *Objection:* two people will still answer question 2 differently. *Answer:*
yes, which is why the gates exist beside it. *Would change my mind:* two readers sorting the twenty
things above and differing on more than three.

**Working has no colour.** *Objection:* seeing many agents at work is purlis's whole promise.
*Answer:* it stays visible as a shape; colour is kept for the chats that need the person. *Would change
my mind:* people in the prototype failing to say which chats are working.

**Done, idle and waiting-on-a-chat lose their own mark.** *Objection:* "done" is what you wait for.
*Answer:* a finished chat makes an Update, and its ring disappears. *Would change my mind:* people
opening chats only to see whether they are done.

**Numbers only for what waits.** *Objection:* VS Code shows changed files, and people like the glance.
*Answer:* the saving control still says it once, in words. *Would change my mind:* the maintainer
missing it within a week of use.

**Three views under More.** *Objection:* there is no record of use, so the choice of Sessions, Personas
and Vaults is a guess. *Answer:* true. What a person opened before stays pinned. *Would change my
mind:* any real figure of use.

**Totals are reports.** *Objection:* a report nobody must obey changes nothing. *Answer:* it turns
into "no worse than" per surface as each is rebuilt. A fixed total would fail on the day the scene gets
one more project.

**Settings help folds.** *Objection:* some of it is a safety warning. *Answer:* a warning is not help;
question 0 keeps it in view. The rewrite is real work on most of the 48 pages.

## Earlier rulings this changes

| Ruling | Change | Why |
| --- | --- | --- |
| Counts on Changes, Todos and Chats ([ADR 0038](../adr/0038/2026-10-10-02-each-side-has-an-activity-bar-and-shows-one-view.md)) | Gone | G4. Changes was already ruled out by #7997 |
| A number on the bell of Updates ([ADR 0119](../adr/0119-the-inbox-is-the-persons-own-in-three-views-on-the-right-bar.md)) | A dot | An update waits for nobody |
| Each project's own count on the rail ([ADR 0121, 2026-11-12](../adr/0121/2026-11-12-asks-scopes-chat-workspace-project.md)) | Not on the project in front | The ✋ says it |
| Counts on the three Asks scopes (same) | Gone, the scopes stay | Three numbers for one queue |
| Five actions on a waiting row ([2026-11-25](../adr/0121/2026-11-25-a-hibernated-chat-is-a-state-and-hibernate-is-a-row-action.md)) | Answers at rest, the others in ⋯ | The command is the fourth thing in the row today |
| The foot always shows harness, workspace, `ctx` and cache ([ADR 0111](../adr/0111-a-chats-pane-has-a-head-and-a-foot.md)) | Only what is unusual | Three panes repeat the same words |
| "All chats" as a button in the header (#6013) | Under the field | The maintainer wants the header emptied |
| "Kept in … · Edit as TOML" on each page (#2799) | In the page's ⋯ | The file is not what the page is about |

**Kept:** answers in view on an ask's row (2026-11-09), one view per side, one state per chat, the ✋ as
the one thing that moves.

**Not reversed, only recommended against:** pane buttons always drawn, #5318 and
[ADR 0111, 2026-11-05](../adr/0111/2026-11-05-the-head-s-controls-are-always-drawn.md).

## The maintainer's to choose

1. **The pane's buttons.** You asked for them to be always drawn (#5318). I recommend: always in the
   pane in front, on hover or focus in the others. That keeps them where you work and takes 8 controls
   off a three-pane tab. The earlier version you turned down hid them in *every* pane. **Judge both
   side by side.**
2. **Colour on working chats.** Without it, only "needs you" and "went wrong" are coloured. It changes
   how the window feels more than anything else here.

## Handed on

- **#10900 (visual language):** how the merged state, the quiet ring and the dot look; coloured
  initials and chosen icons; how buttons lie over a line's end without hurting its text.
- **#10912 (one signal):** whether the ✋ or the Asks icon holds the one total (I counted the ✋); what
  the workspace dot stands for; which notices "need an action"; when the partly open line goes.
- **#10903 (feedback):** how fast hover actions appear and leave, and the change at 75% context.

## What the prototypes have to show

1. The busy window under this rule beside today's, and the calm one.
2. Three panes with both kinds of buttons, one of them waiting, one 35 columns wide.
3. Chats with and without colour on working chats, with "3 more wait below".
4. Chats' field at rest and with focus, with its choices open.
5. Two asks in view, the command first, by keyboard alone.
6. The right bar with More, and "Your level" with folded help.

## What I could not check

- **All "after" numbers are worked out, not measured.** The prototype's own script should count them.
- **The calm scene** (80 controls, 36 signals, 27 badges today) was not worked out.
- **How often anything is used.** purlis has no such record; JetBrains' 5% test cannot be applied.
- **That every moved action has a palette row.** I found rows for Tile all, Quiet now, Stop and the
  splits, and did not look up the others.
- **WebKit, Linux, a real touch screen**, and light or high contrast.
