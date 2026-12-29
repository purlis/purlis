# What may be visible by default, and how much

For [#10899](https://github.com/purlis/purlis/issues/10899), part of the map
[#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29 against `e19e37b86`.
**Second version**, after a separate session argued against the first (`171a1c2fb`). What that changed
is [at the end](#what-the-objections-changed). Nothing is built until the maintainer has seen a
prototype.

**What it must not cost:** one person steers many agents here. Which chats work, wait, are done or are
stuck is read at a glance, without a hover. Calm comes from quiet shapes and fewer repeats.

## The card

Everything drawn has one **rest level**: **always**, **on hover or focus**, **one step away** or
**gone**. (Not just "level": that already means You, Project and Workspace in Settings.)

Ask in order. The first yes decides.

| | Question | Rest level |
| --- | --- | --- |
| 0 | **Danger?** Is it less protected than usual, about to lose work, or the way to stop everything or the chat in front? | Always |
| 1 | **Said already?** Is it said on the thing itself, and is that thing unfolded? The thing always keeps its own; only the places around it give way. | Gone from here |
| 2 | **Would I miss it?** Without it, would I miss something waiting for me, lose my place, or not know a chat's state or what to do next? | Always |
| 3 | **Is it for what I point at?** Does it act on the one row or pane under my pointer or keyboard? | On hover or focus |
| 4 | **Would someone look for it?** | One step away |
| | None of these | Gone |

The answer may change with the state: context at 33% is one step away, at 90% it is "always".

## The limits

**Gates** hold for one part whatever the data, so a story or a guard test can check them.

| | Limit | Today | Why this number |
| --- | --- | --- | --- |
| G1 | A row has its name, **1** state mark, on its icon, and at most **1** more fact | A chat row can draw nine others | Zed: one mark per fact. "One more" is judgement |
| G2 | A row draws **0** actions at rest and at most **2** on hover or focus, ⋯ included. A row that asks draws its answers, at most **3** | An ask draws 6 | Fluent: 1 to 2 |
| G3 | A view's header has its title, at most **2** actions (one main, then ⋯) and at most **1** line under it: a field or a switch | Chats: 3 actions, 4 lines. Notices: 7 filters | Apple: one main action |
| G4 | Outside a list, **a bare number only counts what waits for the person**, drawn 1 to 9, then 9+. A number with its word ("2 more", "27 chats running") is text: one per place | 4 kinds of number on the side bars | Apple, Windows. The cap is ADR 0121's |
| G5 | **Colour on a mark means only "needs you" or "went wrong"** (Failed and Stuck? included), one per row or button | Eight states, eight colours | 38 of 70 marks ask for nothing |
| G6 | A side bar has at most **7** icons, More included | 6 and 8 | VS Code says 3 to 5. Seven is what purlis's own views need |
| G7 | Whatever shows on hover also shows on focus, has a row in a menu **and** the palette, and never covers a state or an answer | Partly | WCAG 2.1.1; Raycast brought hidden actions back |
| G8 | On a Settings page, help at rest is **1** sentence of at most 25 words per row and per introduction | Up to 7 lines | The audit list's limit for a sentence |

**Reports** grow with the person's data, so a fixed limit would fail an honest window. They are
counted on the same scenes for every pull request, on **visible** controls. When a surface is rebuilt,
its number becomes "no worse than this". The length of each ⋯ menu is reported too, in groups, so that
nothing is hidden by being tipped into one.

| | Busy today | Busy after | Aim | Calm today | Calm after | Aim |
| --- | --- | --- | --- | --- | --- | --- |
| Visible controls | 118 | about **79** | 85 | 80 | about **58** | 60 |
| with every pane's buttons always drawn | | about 87 | | | about 58 | |
| Marks | 70 | **30** | 35 | 37 | **15** | 18 |
| of those, coloured | not counted | 18 | 20 | not counted | 5 | 6 |
| Marks that say "waits for you" | 26 | 12 | 12 | 14 | 3 | 4 |
| Places one permission ask shows | about 17 | 4 | 4 | about 14 | 3 | 4 |

"Today" controls are measured: 118 and 80 by the second session, whose script leaves out clipped items
(the audit's 132 counts them). Marks today are the audit's for busy, mine from its picture for calm.
**Everything "after" is worked out by hand.** The four places are the ✋, the chat's row, its pane or
tab, and the ask itself.

**The audit list's best mark, 24 controls in the window, cannot be reached.** The busy scene has 30
that are its content: projects, workspaces, tabs, pane names, folds and answers.

## What the window comes to

| Where | Controls after, busy | Calm | Marks today, busy | After | Today, calm | After |
| --- | --- | --- | --- | --- | --- | --- |
| Title bar and strip | 10 | 7 | 14 | 2 | 5 | 2 |
| Project rail | 8 | 3 | 10 | 2 | 3 | 0 |
| Left bar | 6 | 5 | 2 | 0 | 2 | 0 |
| Right bar | 7 | 7 | 7 | 2 | 5 | 1 |
| Chats | 11 | 5 | 13 | 10 | 6 | 3 |
| Tabs | 6 | 4 | 5 | 4 | 2 | 2 |
| Panes | 10 | 6 | 8 | 5 | 3 | 2 |
| Asks | 8 | 7 | 7 | 1 | 7 | 1 |
| Repos | 2 | 4 | 4 | 4 | 4 | 4 |
| Memory | 3 | 3 | 0 | 0 | 0 | 0 |
| Status bar | 3 | 2 | 0 | 0 | 0 | 0 |
| Handles between regions | 5 | 5 | 0 | 0 | 0 | 0 |
| **Total** | **79** | **58** | **70** | **30** | **37** | **15** |

Of today's 118, the panes are 29 and Asks 12, both measured. The bottom panel is kept, to compare like
with like; without it ([#10902](https://github.com/purlis/purlis/issues/10902)) its 5 controls go too.

## A chat's state, on its persona's icon

All eight states are on the icon, each with its own shape, everywhere a chat is drawn. That is already
one component (`ui/chat-mark`). What goes is everything that repeats them *beside* it.

| State | At rest |
| --- | --- |
| Waiting on you, Stuck?, Failed | Coloured |
| Working, Waiting on a chat, Idle, Done, Can't tell | Quiet: own shape, no colour of its own |

- **One slot for one more fact**, at the row's end, the first that holds: sandbox off, disk almost
  full, "2 new blocked", "new". If two of the first two hold, both show.
- **A folded parent** shows the hand for a chat under it. An unfolded one never does. Waiting rows
  scrolled out of sight are one line at the list's edge, "3 more wait below", and a press goes there.
- **Names get the room.** The row drops the persona's name (the icon says it, the card and a screen
  reader say it whole), the bell, and the room kept for ⋯, which lies over the name's end instead.

| Characters of a chat's own name in view, 201 px wide | Today | After |
| --- | --- | --- |
| Average of the nine rows in the busy picture | about **2** ("writer Write…" shows 5, "accessibilit…" none) | about **17** |
| A row with the one more fact | | about 13 |

Worked out from the picture at about 6 px a character.

## Before and after

| Place | Stays | Moves one step or to hover | Goes |
| --- | --- | --- | --- |
| **Chats header** | "Chats", +, ⋯, one field | All chats, Workspace or All, "needs you", "working": choices under the field when it has focus. Clear finished: the group's ⋯ | Project and workspace as heading; the unseen "Go to" button |
| **Chats rows** | Icon with state, name, one fact | ⋯; persona's name, time, notices: the card | Second hand, bell, the blue edge for "open in another pane" |
| **Pane head in front** | Icon with state, name, Stop, ⋯, splits, Close; the bell while it holds something | Brief, activity: ⋯ | The state's word beside its mark |
| **Other pane heads** | Icon with state, name | ⋯, splits, Close, on hover or focus | Room kept for hidden buttons |
| **Pane notices** | One line, partly open, with **Answer** or its one button, only for what needs an action | The rest: behind the bell | The empty strip; bell numbers |
| **Pane foot** | Its line, so the terminal never changes size: sandbox when off, skills warning, workspace when not the one in front, `ctx` from 75% | Harness, "from …", work item, cache: the card | |
| **Title bar** | Home, workspaces, ✋, one saving control, Stop everything | Save: inside the saving control. About: palette, app menu | An app update until it is ready |
| **Workspace strip** | Names | What waits, works or is wrong there: the switcher. An ask names its workspace when it is not the one in front | Number, ring, ▲, pip |
| **Project rail** | Projects, +, a number on *other* projects that wait | Hide the rail: palette, right-click. Unsaved: the project's card | The number of the project in front |
| **Right bar** | Asks, Updates, Notices, Memory, Todos, Personas, More | Sessions, Vaults, extensions: under More, by name; any can be pinned | Counts. A dot only when something went wrong |
| **Left bar** | Its icons | | Counts of chats and files |
| **Asks** | Title, ⋯, three scopes; what is asked, its chat **once**, three answers with the lock on Allow; "29 more in this project ›" at the end | Snooze all, Quiet now: header's ⋯. Snooze, Stop: row's ⋯. Go to chat: a press on the row | Scope counts, second name, "Asks your permission", shield, second time |
| **Updates** | Title, ⋯, one switch, rows | Mark all read, Dismiss all: ⋯ | Second "Project" switch, "UPDATES", "new" |
| **Notices** | Title, ⋯, field, what needs an action first | Seven filters: under the field | "NOTICES", "Other notices", "Dismissed (0)" |
| **Tabs** | Name, one state on the icon, × on the front tab, +, "2 more" | Tile all: palette, tab menu | The hand beside an hourglass |
| **Repos** | Branch, "2 changed" at the row's end | | "in storefront" |
| **Status bar** | Chats running, builds, Doctor when it found something, extensions, **Notices** | Copy project path: palette | Project, workspace, todos, branches, "ws" |
| **Settings page** | Name, one sentence, each row's label, control and one sentence | The rest of the help: one More per row. "Kept in … · Edit as TOML": the page's ⋯ | The page's name again as its first row; a warning repeated over its own row |

- **In a pane head, nothing can be covered.** State is on the icon at the start, and Answer is on the
  line below. The buttons stand at the end, so they only ever shorten the name.
- **Quiet, while it is on,** is always said: on the ✋, and as a line in Asks with End.
- **Side views have no ×:** the pressed icon puts the side away. A view shown **below** (#10902) keeps
  one, because nothing else visible closes it.

## The things that were hard to place

| Thing | First yes | Rest level |
| --- | --- | --- |
| "No sandbox" on a pane's foot | 0 | Always. The first draft of the card hid it: nothing waits |
| Stop on the pane in front; Stop everything | 0 | Always |
| Stop on another working pane, or on an ask | 3 | Hover or ⋯. The first version said "always" for one and not the other |
| The hand on a waiting chat's own row, though the ✋ says it | 1, the thing itself | Always |
| The same hand on its unfolded parent | 1 | Gone |
| Done, Idle, Waiting on a chat | 2 | Always, quiet |
| `ctx 33%`, harness, "from …" | 4 | One step: the card |
| A branch's "2 changed" | 2 | Always, as its row's one fact |
| "27 chats running" | 2 | Always, in words |
| Doctor | 2 | Only when it found something |
| Save, when nothing would be lost | 3 | Inside the saving control |
| Blue edge on a chat shown in another pane | 1 | Gone: that pane is in view |
| Dot on each workspace that waits | 1 | Gone: the ✋ counts them, Asks names them |
| The lock on Allow | 0 | Always: it marks consent |
| Quiet, on | 2 | Always |
| Quiet, off | 4 | One step |
| Unsaved dot on every project | 4 | One step |
| 130 words of help | 2 | One sentence, by G8 |
| "in storefront" under storefront | 1 | Gone |
| All chats | 4 | One step |

**Question 2 stays a judgement.** The gates are its guard: when a place is full, something leaves
before something enters.

## What it costs in presses

| | Today | After |
| --- | --- | --- |
| See which chats are done | 0 | 0 |
| Show only chats that need you | 1 | 2; the line at the list's edge is 1 |
| Split a pane that is not in front | 1 | Hover and 1 |
| Snooze an ask | 1 | 2 |
| Open Sessions or Vaults | 1 | 2, or 1 once pinned |
| Put a right-hand view away | 1, on × | 1, on its icon |

## How a person finds what is hidden

- **Keyboard.** Focus counts as hover. F6 goes from region to region, Shift+F10 opens what ⋯ opens.
  Buttons not drawn are not Tab stops until focus is in their pane.
- **Touch.** Where there is no hover, each row and pane head always draws its ⋯, and only that.
- **Screen reader.** Names still say the count and the exact state ("writer, needs you, 2 notices").
- **Palette.** Every moved action is a row, found by its old name too. **Neither I nor the second
  session found one for Mark all read, Dismiss all, Snooze all or Clear finished.** They get one before
  their buttons move.
- **First day.** The main action and ⋯ are always drawn. An empty view says its one next step.
- **After the change.** For one release, the first press in a changed view shows one line saying where
  things went, with Dismiss.

## Never hidden, whatever the limits say

1. An ask that stops a chat, at least at the ✋, and each chat's state.
2. That a chat runs without its sandbox, or with less than the project sets.
3. Stop everything, and "Stopped · Re-arm".
4. An error, until it is fixed or dismissed. That includes two Settings warnings that mean no chat can
   start, and an ended forge sign-in: today they show almost nowhere.
5. Work about to be lost: a failed save, a conflict.
6. Where the keyboard is, and which project, workspace and chat are in front.
7. Consent marks, and that Quiet is on.

If these alone break a limit, the limit gives way and the report says so.

## Strongest objections that remain

| Part | Objection | Answer | Would change my mind |
| --- | --- | --- | --- |
| Colour only for two meanings | Colour is the fastest way to see who works | Shapes keep it readable, and two colours that mean something beat eight | People slower to say which chats work, in the prototype |
| No marks on workspaces | "Which workspace waits" now takes a press | Asks names it; five lit dots told nobody where to go | People with one busy and many idle workspaces missing it |
| Persona's name leaves the row | Two personas can share initials | Colour and card tell them apart; the chat's name says more | People mixing up two personas |
| Vaults and Sessions under More | No record of use, and it saves one icon today | It stops the bar growing with each extension panel | Any figure of use |
| Totals are only reports | A report nobody must obey changes nothing | It becomes "no worse than" as each surface is rebuilt | The numbers creeping up anyway |
| The foot's line is often empty | It wastes a row per pane | A terminal that changes size is worse | The maintainer preferring the row |

## Earlier rulings this changes

| Ruling | Change | Why |
| --- | --- | --- |
| Eight states, one icon and colour each ([ADR 0121](../adr/0121-attention-what-waits-on-you-reaches-you-and-nothing-else-interrupts.md), decision 17) | One icon each stays. Five lose their own colour | G5 |
| Five actions on a waiting row ([2026-11-25](../adr/0121/2026-11-25-a-hibernated-chat-is-a-state-and-hibernate-is-a-row-action.md)) | Answers at rest, the others in ⋯ | The command is the fourth thing in the row |
| Counts on the three Asks scopes, and on the project in front ([2026-11-12](../adr/0121/2026-11-12-asks-scopes-chat-workspace-project.md)) | Gone; "29 more in this project ›" instead | Four numbers for one queue |
| The workspace chip shows a dot (`CONTEXT.md`, Needs you) | Gone | As above |
| Counts on Changes, Todos and Chats ([ADR 0038](../adr/0038/2026-10-10-02-each-side-has-an-activity-bar-and-shows-one-view.md)) | Gone | G4; Changes was ruled out by #7997 |
| A number on Updates ([ADR 0119](../adr/0119-the-inbox-is-the-persons-own-in-three-views-on-the-right-bar.md)) | A dot, only when something went wrong | Every ended turn makes an update |
| The foot always shows harness, workspace, `ctx`, cache ([ADR 0111](../adr/0111-a-chats-pane-has-a-head-and-a-foot.md)) | Only what is unusual | Three panes repeat the same words |
| The head's one state button (#4760) | Answer goes to the line below, Brief to ⋯ | Said twice |
| Edge on a chat in another pane (#4757); "All chats" in the header (#6013); "Kept in …" on each page (#2799) | Gone; under the field; in ⋯ | One place each |

**Kept:** answers in view on an ask's row, the 9+ cap, one view per side, the ✋ as the one thing that
moves. I did not search for a ruling on the persona's name in a row.

## The maintainer's to choose

1. **The pane's buttons.** You asked for them always drawn (#5318,
   [ADR 0111](../adr/0111/2026-11-05-the-head-s-controls-are-always-drawn.md)), so that nothing appears
   or moves. **Not reversed here.** I recommend always in the pane in front, and on hover or focus in
   the others: 8 fewer controls with three panes. That answers your reason only in part, since buttons
   still appear and the name shortens. Judge both side by side.
2. **Colour on working chats.** Losing it changes how the window feels more than anything else here.

## Handed on

- **#10900:** how the eight shapes, quiet and loud, are drawn on the icon; coloured initials and chosen
  icons; how ⋯ lies over a name's end.
- **#10912:** whether the ✋ or the Asks icon holds the total (I counted the ✋); whether a workspace
  needs a mark after all; which notices need an action; what counts as "went wrong" for Updates.
- **#10903:** how fast hover actions come and go; what is said when context passes 75%.

## What the prototypes have to show

1. Busy and calm beside today's, counted by the script.
2. Three panes with both kinds of buttons, one waiting, one 35 columns wide.
3. Chats at 201 px with all eight states, with and without colour on the quiet five, and "3 more wait
   below". Ask someone which chats are done.
4. Chats' field at rest and with focus.
5. One ask, then "29 more", by keyboard alone; Quiet on.
6. The strip with and without a mark on waiting workspaces.
7. The right bar with More, a view shown below with its ×, and "Your level" with folded help.

## What the objections changed

| | Objection | Answer |
| --- | --- | --- |
| 1 | Idle, done and waiting lost their marks | **Accepted.** All eight stay, each with its shape; Stuck? and Failed always coloured |
| 2 | Hover buttons cover state and Answer | **Accepted**, by order and not by overlay: neither is where the buttons are |
| 3 | Question 0 too wide | **Accepted**, in the words proposed |
| 4 | Notices, and closing a lower view | **Accepted**, both |
| 5 | Asks opens on 1 of 30; the cap | **Accepted:** "29 more", and 9+ stays |
| 6 | Wrong baseline | **Accepted.** Visible controls, both scenes, recounted for this version |
| 7 | Gates fail on "2 more" and allow dumping | **Accepted.** Words exempt; ⋯ menus grouped, and reported rather than gated, since I have no count of them to set a limit by |
| 8 | Depends on scrolling | **Accepted:** folded or not |
| 9 | Doubtful things | **Accepted**, each placed above |
| 10 | Too timid | **Accepted**, with one difference: a chat's grip is already just its icon at rest (`ui/grip`). Personas is pinned |

## What I could not check

- All "after" numbers and the character counts are worked out, not measured or drawn.
- How often anything is used: purlis has no such record.
- WebKit, Linux, a real touch screen, light and high contrast.
