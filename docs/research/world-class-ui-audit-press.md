# Audit: what happens after a press

For [#10897](https://github.com/purlis/purlis/issues/10897), part of the map in
[#10887](https://github.com/purlis/purlis/issues/10887). Done on 2026-12-29 against `main` at `3db9b50c96`.
It changes no code and decides no design.

**How it was checked.** No browser could be installed in this chat, so nothing here was seen on a screen.
Each finding says which of these it rests on:

- **[Run]** The real component, run in jsdom on real timers. It shows when things come and go and what an
  event does. It shows no paint, layout, animation or scrolling.
- **[Read]** Read in the code.

**A second session then measured it in a browser.** Its times, and what they correct in the text above them, are
in [Measured](#measured). Everything before that section is as the reading half left it. File paths are under `app/src/` unless they start with `docs/`.

## The patterns

1. **"Working" does not reach dialogs and notices.** Since #10789 a button shows that it is working when its
   press returns a promise. A dialog's main button and a notice's fix both throw that promise away. They show
   nothing unless their owner sets a flag by hand, and an owner that forgets can also have its work run twice.
2. **Many presses throw their promise away themselves** (`() => void save()`). In 16 places, returning it is
   the whole fix.
3. **There are two families of tooltip.** The shared one closes on a press and on a scroll. Rows, table cells
   and pane links keep timers of their own and do neither.
4. **Buttons go grey instead of saying they work.** The one pressed looks the same as the ones beside it. In
   the Skill studio its tooltip then says "Another change is being made", about its own press.
5. **Refusals get lost** where the owner does not read the answer.

## Findings, worst first

| # | Finding | Basis | Place or pattern | Issue |
| --- | --- | --- | --- | --- |
| 1 | A dialog's main button drops the promise its press returns | Run | Pattern | #10789 is open |
| 2 | A notice's fix drops it too | Read | Pattern | #10789 is open |
| 3 | Opening a project shows nothing until it is open | Read | 5 places | none |
| 4 | Row, cell and pane-link tooltips stay after a press | Run | Pattern | #10927 |
| 5 | A tooltip is still there 0.3 s after the pointer has left | Run | Pattern | for the map |
| 6 | Three presses can start the same work twice | Read | 3 places | #10930 |
| 7 | Five presses drop the core's refusal, and one says it worked | Read | 5 places | #10931 |
| 8 | "Try now" and "Fetch again" look dead | Read | 2 places | for the map |
| 9 | Merge… and Discard read git before any question appears | Read | 4 buttons | for the map |
| 10 | The pressed button only goes grey | Read | 13 presses | for the map |
| 11 | A menu opened by key needs two Escapes | Run | Pattern | #10928 |
| 12 | The Go button in Chats shows no focus | Read | 1 place, maybe more | #10926 |
| 13 | A pane link's tooltip does not go on Escape | Run | 1 place | #10929 |
| 14 | Work that takes 160 ms flashes a mark for 10 ms | Run | Pattern | for the map |
| 15 | Some presses do more, or less, than they say | Read | 6 places | see below |

### 1. A dialog's main button drops the promise

`ui/dialog/Dialog.tsx:727` gives the main button no `onPress` when Return can also press it, and the form
calls `main.onPress?.()` at `:860` without keeping the answer.

Run with work of 500 ms:

| Main button | Shows the mark | Work started by two presses |
| --- | --- | --- |
| Primary, the usual one | **no** | **2** |
| `danger` | yes | 1 |

*Repeat:* give a `Dialog` a primary `main` whose `onPress` returns a promise, and press it twice.

### 2. A notice's fix drops it too

`FixWay` (`Notice.tsx:879`) calls `onPress()` and ignores the answer. It can mark the pressed button, but
only while its owner passes `busy`. `ProjectDispatchNotice.tsx:80` and `DispatchGrantNotice.tsx:396` keep a
`busy` flag that stops a second press and never hand it to the button, so that press is swallowed in silence.

*Repeat:* press **Accept** on a project's dispatch grants. Nothing changes until the core answers.

### 3. Opening a project shows nothing

- A recent project on Welcome (`Welcome.tsx:505`): nothing on the row or the page.
- **Open project** in the approval dialog (`App.tsx:4206`): the dialog stands unchanged. A second yes or a
  Cancel still goes through.
- The same question from the Inbox (`InboxAlerts.tsx`): the dialog closes, then nothing.
- **Locate…** (`GoneProjectNotice.tsx:133`): the notice goes, then nothing.
- **Open the outer project** (`InboxAlerts.tsx:476`): nothing.

The project rail does it right: its row says "Loading…" at once.

### 4 and 5. Tooltips

See [Tooltips](#tooltips).

### 8. "Try now" and "Fetch again" look dead

`RunnerLinkDownNotice.tsx:65` and `FreshRunnerKeptNotice.tsx:146`. The core answers at once and works
afterwards, for minutes in the case of Fetch again by its own comment. If the try fails the same way as
before, the notice does not change at all. Returning the promise does not help: the core has to say that it
is checking. **Fetch again** also cancels a half-given **Discard for good**.

### 9. Merge… and Discard

`DispatchesTab.tsx:415` and `:425`, `TaskChangesTab.tsx:176` and `:177`. All four have a promise and drop it.
A second press asks git again.

### 10. The pressed button only goes grey

Accept and Install in the Skill studio (`SkillStudioDrafts.tsx:264`, `SkillSources.tsx:1853`), Import again
and Remove profile (`settings/profiles.tsx:401`, `:464`), Discard anyway (`editor/PieceDiff.tsx:361`) and
**Stop every chat** (`KillSwitch.tsx:130`). `usePressed` (`ui/button/pressed.ts`) exists for this and four
places use it.

### 14. The flash

| Work takes | Mark is drawn for |
| --- | --- |
| 120 ms | not drawn |
| 160 ms | 10 ms |
| 200 ms | 48 ms |

This confirms by running what #10892 worked out from the code.

### 15. Presses that do more, or less, than they say

- **Show its diff** opens a new shell and types a command into it (`FirstTaskTab.tsx:356`).
- **Close** and **Cancel** on a pool sign-in, when it belongs to a chat's move, also cancel the move
  (`settings/PoolSignIn.tsx:650`, `:665`).
- **Yes, remove** on a pool profile puts the row back as if it had been cancelled, while the runner is still
  removing it (`settings/PoolProfiles.tsx:350`).
- **Restart now** in the middle of a turn does nothing and says nothing if the chat ended just before
  (`PlaneView.tsx:8208`).
- **Add source** closes its form before the core answers, so a refusal costs what was typed
  (`SkillSources.tsx:927`).
- A restart asked for by a failed MCP server or a changed sandbox says "What you allowed reaches this chat
  when it restarts", though the person allowed nothing (`ChatNotices.tsx:72`).

## Tooltips

**[Run]** Milliseconds from the event to the tooltip being in or out of the document, middle and worst of 5,
on a shared and busy Linux machine. The timer is the floor. What is above it is mostly this machine.

| Kind | Set to close after | Gone after leaving | Opens | On to a neighbour |
| --- | --- | --- | --- | --- |
| Shared (buttons, words) | 300 | 307 / 309 | 563 / 626 | at once |
| List row | 300 | 324 / 509 | 546 / 648 | 541 / 721 |
| Table cell | 300 | 305 / 319 | 543 / 637 | 519 / 622 |
| Pane link | 300 | 307 / 314 | 532 / 661 | 508 / 511 |
| Menu row, by pointer | 300 | 294 / 301 | 502 / 510 | not run |
| Chat card | 150 | 191 / 205 | 526 / 636 | at once |

**No tooltip fades out.** `ui/tooltip/tooltip.css` has no animation, on purpose. So the 300 ms the
maintainer finds too slow is all timer: for about 0.3 s after the pointer has gone, the tooltip is there
unchanged. The chat card, at 150 ms, goes in under two thirds of that time.

What takes a tooltip down while the pointer is still on its target:

| Kind | A press | A scroll | Typing elsewhere | Escape |
| --- | --- | --- | --- | --- |
| Shared | at once | at once | stays | at once |
| Chat card | at once | at once | stays | at once |
| List row | **stays** | **stays** | stays | at once |
| Table cell | **stays** | **stays** | stays | at once |
| Pane link | **stays** | **stays** | stays | **stays** |
| Menu row | at once | not run | not run | at once |

- After a press on a list row its tooltip was still up 2 s later.
- The scroll was only an event here. In a browser, a row that moves away from the pointer may end the hover.
- A tree row uses the list row's code (`ui/tree/Tree.tsx:794`). It was not run.
- **Tooltips that can cover the next target.** Every tooltip stands 10 px beside its target and takes the
  pointer when the pointer opened it. In a row of buttons or in a narrow table, that is where the next target
  is. Which ones really do needs a browser.

**One correction to `world-class-ui-feedback.md` (#10892).** It gives menu rows 600 ms. An ordinary
`MenuItem` uses the shared tooltip (`ui/menu/Menu.tsx:635`): 500 ms by pointer and at once by key. Only the
tab chip and the vault use the 600 ms timer.

## Buttons that start slow work

A script followed every press handler through the types to the core commands it can reach.

| | Count |
| --- | --- |
| Press handlers in the window's code | 1,549 |
| that only pass on a handler they were given | 375 |
| of the other 1,174: reach the core | 574 |
| of those, return a promise | 60 |
| have a `pending` or `busy` set by their owner (not checked further) | 185 |
| have neither | 329 |
| of those, can reach work on git, the network, a runner, a program or a disk | 164 |

Of the 164, 155 were read one by one. The other nine can reach too many commands to follow: the answers in
Asks (`AskDecision.tsx:149`, `:217`), `InboxUpdatesList.tsx:393`, `MergeHoldNotice.tsx:166`,
`DispatchGrantNotice.tsx:413`, `EndingChat.tsx:144` and `:174`, `Notice.tsx:802`, `App.tsx:3846`.

| Of the 155 | Count |
| --- | --- |
| Not slow after all, or the slow command is not reached | 40 |
| Shows it another way: words, a busy row, a dialog that moves on | 53 |
| Shows it weakly: only grey | 13 |
| **Shows nothing, and could by returning its promise** | **16** |
| **Shows nothing, and needs more** | **33** |

"Slow" is judged by what the command touches. No duration was measured.

### Could, by returning its promise (16)

| Press | Where | Slow part |
| --- | --- | --- |
| Open project, in the approval dialog | `App.tsx:4206` | disk |
| Open the outer project | `InboxAlerts.tsx:476` | disk |
| Merge… (two places) | `DispatchesTab.tsx:415`, `TaskChangesTab.tsx:176` | git |
| Discard (two places) | `DispatchesTab.tsx:425`, `TaskChangesTab.tsx:177` | git |
| Start grading | `RouterGrade.tsx:297` | starts chats that spend money |
| Start a chat here | `references.tsx:223` | program |
| An extension's row action | `Views.tsx:1361` | program |
| Install git | `GitMissing.tsx:43` | program |
| Refresh devices | `DevicesView.tsx:314` | Docker, network |
| Sign out of a forge | `settings/accounts.tsx:266` | keychain, network |
| Remove a granted path | `settings/GrantedList.tsx:231` | git |
| Trust an extension | `ApproveExtension.tsx:76` | disk |
| Add an extension… | `Extensions.tsx:224` | disk |
| Read extensions again | `Extensions.tsx:244` | disk |

**Start grading** has no guard in the window either. The core refuses a second grade while one runs. A call
that fails outright is not caught, so nothing is said.

### Needs more (33)

| Why returning is not enough | Presses |
| --- | --- |
| A notice's fix (finding 2) | Accept and Not on my machine (`DispatchGrantNotice.tsx:453`, `:454`; `ProjectDispatchNotice.tsx:97`, `:102`, `:105`, `:112`); Retry now on a chat that did not start (`StandingNotices.tsx:483`, `:484`); the project doctor's fixes and Review and allow (`InboxAlerts.tsx:482`, `:651`); Read again (`GitLabAccessTab.tsx:164`); Refresh (`DevicesView.tsx:299`); Locate… (`GoneProjectNotice.tsx:133`); Restart with the full desktop integration (`SessionBusNotice.tsx:69`) |
| A dialog's main button (finding 1) | Copy diagnostics (`About.tsx:152`); Restart to update (`Updates.tsx:364`); I've added it, and Use this email (`SigningSetupDialog.tsx:445`, `:460`) |
| The control goes away at once | Yes, remove (`settings/PoolProfiles.tsx:350`); Stop, in All chats (`AllChats.tsx:228`); Add source (`SkillSources.tsx:927`); Open as chat (`ChatNotices.tsx:159`); Clear finished, in the menu (`FinishedTasks.tsx:148`) |
| The handler's type drops the answer on the way | A project in a list (`ui/list/List.tsx:843`, `Welcome.tsx:505`); Show its diff (`FirstTaskTab.tsx:356`, `:363`); New chat here (`ExplorerHead.tsx:178`); Clear and Clear finished (`FinishedTasks.tsx:162`, `:415`) |
| The core answers first and works later | Fetch again (`FreshRunnerKeptNotice.tsx:146`); Try now (`RunnerLinkDownNotice.tsx:65`); Cancel cloning (`NotCloned.tsx:209`) |

**Approve and start** (`StartChat.tsx:926`) is counted as showing it, but has a silent gap of its own: until
the approval is written nothing shows, and a second press sends it again (`PlaneView.tsx:4700`).

## Focus

- **Go, in the Chats view. [Read]** The button draws its ring outside itself, and stands in a box one line
  high that cuts off what sticks out (`App.css:3573`). Filed as #10926.
- **Buttons that turn themselves off. [Read]** Up to 24 places use `isDisabled` while they work. A disabled
  button cannot keep the focus. The button family's own `pending` keeps it. Refresh in the repo picker
  (`RepoPicker.tsx:117`) is one. Retry in `YourRepos.tsx:165` goes away with its list. Where the focus lands
  was not seen.

## Motion and jumps

Only read, since nothing could be seen.

- The rail animates its width (`ui/rail/rail.css:311`), which lays out the window on every frame. #10891 has it.
- Tree and disclosure chevrons turn with no motion. #10892 has it.
- Popovers fade in and go at once. Tooltips do neither.

## Issues filed

All in M12 · Quality.

- #10926 Chats: the Go button's focus ring is cut away (WCAG 2.4.7)
- #10927 Row, cell and pane-link tooltips stay up after a press and a scroll
- #10928 A menu opened by key needs two Escapes when its first row has a tooltip
- #10929 A pane link's tooltip does not go on Escape (WCAG 1.4.13)
- #10930 Three presses can start the same work twice
- #10931 Five presses drop the core's refusal, and one says it worked

#10826 (a tooltip over an opened menu) may have the same cause as #10927.

The search was over the titles of the 1,762 open issues. Closed issues were not searched.

## Not checked

- Everything that has to be seen: the times, jumps, stutter, what a tooltip covers, where the focus lands.
- Dragging, and typing into a terminal.
- WebKit, and Linux and Windows as the app runs there.
- The 185 presses whose owner sets a flag: whether the flag is right.
- How long any core command really takes. The invented core cannot show it.

## Measured

Done on 2026-12-29 by a second session, in the busy window of #10888 (branch
`busy-window-and-audit-list-local-10888-crkxzm6k`), Chromium 159, headless, 1440 × 900 unless said.

**What the times are.** This window, Chromium, this Mac, which was shared and busy (load average 25 to 86).
The invented core answers at once, so nothing here includes a real core's time. Each time is the middle and
the worst, in ms, from `pointerdown` to the second frame after the change is there.

**The floor.** A press on an empty part of the window already took 177 to 222 (worst 320), in four batches of
ten. An idle frame took 54 to 97, not 16. So a time near 200 means "too small to see here", and **no
question about frames over 16 ms could be answered**. Compare rows of a table, not one time with a target.
Node and layout counts do not depend on load.

The build is older than #10918: in it, a press on a chat with sub-chats also folds it. The times below use
chats with no sub-chats.

### Times from press to paint

| # | Press | Runs | Middle / worst | Elements added + removed | Layouts |
| --- | --- | --- | --- | --- | --- |
| T1 | A chat, 3 rows in the list (`calm`) | 10 | 229 / 1063 | 337 + 182 | not counted |
| T1 | A chat, 34 rows (`busy`) | 10 | 268 / 314 | 177 + 189 | not counted |
| T1 | A chat, 231 rows (`busy`, **All**) | 10 | **508 / 600** | 177 + 189 | not counted |
| T2 | To a tab of one pane (`busy`) | 12 | 821 / 1516 | 825 + 877 | 93 |
| T2 | Back to the tab of three panes | 12 | **1641 / 2953** | 1497 + 948 | 154 |
| T3 | A workspace, few chats (`calm`), there and back | 12, 12 | 410 / 965, 485 / 1015 | 1441 + 1156, 1599 + 1051 | 9, 11 |
| T3 | A workspace, many chats (`busy`), to one pane | 12 | 619 / 2045 | 3255 + 3498 | 94 |
| T3 | The same, back to three panes | 12 | **1622 / 3250** | 4764 + 2921 | 159 |
| T4 | A project (`calm`), there and back | 12, 12 | 338 / 1494, 245 / 848 | 1737 + 1770, 1772 + 1735 | 4, 5 |
| T4 | A project (`busy`), there and back | 12, 12 | **688 / 2127, 746 / 1188** | 3056 + 5860, 5916 + 3107 | 4, 7 |
| T5 | Explorer | 10 | 437 / 676 | 56 + 0 | 3 |
| T5 | Search | 10 | 309 / 914 | 0 | 4 |
| T5 | Chats | 10 | 484 / 540 | 0 + 31 | 2 |
| T5 | Updates | 10 | 247 / 328 | 0 | 1 |
| T5 | Asks | 10 | 303 / 457 | 0 | 1 |
| T6 | Fold, 34 chats, then 231 | 12, 12 | 170 / 280, 209 / 713 | 3 + 285 | 1 |
| T6 | Unfold, 34 chats, then 231 | 12, 12 | 215 / 257, 265 / 610 | 285 + 3 | 1 |

Load average: T1 28 to 32, T2 63 to 86, T3 29 to 47, T4 34 to 56, T5 35 to 59, T6 63. Few and many were
run in turn in T1, T3, T4 and T6.

- **A chat switch costs more the longer the list is, though it redraws the same few elements.** 231 rows
  took about twice as long as 34. The time goes on rows that do not change. The list keeps every row in the
  page.
- **A tab of three panes is the slowest press.** It lays the page out about 155 times, against 93 for one
  pane, and the same happens on the way into a workspace whose front tab has three panes. A project switch
  lays out 4 to 7 times. This build does not have #10922.
- **A project switch is built from nothing each time**: with many chats some 9,000 elements are added or
  removed.
- **A panel and a fold are near the floor**, except Explorer and Chats on the left.
- The first opening of a chat was slower than a return: 474, 724 and 829 in the three T1 rows (4 runs each).

### Tooltips

| # | What | Result |
| --- | --- | --- |
| P1 | Last frame that shows it, after the pointer leaves | Title bar 295 / 336 and 314 / 350 (9 runs each); repo row 308 / 386 (10); chat card 181 / 226 (10) and 154 / 223 (9) |
| P2 | A press on a repo row | The tooltip was still there 2 s later. #10927 holds |
| P2 | A wheel turn over the repo rows | It moves with its row, or is left behind for a moment when the row leaves the panel. By 0.4 s it had changed to the row now under the pointer, or gone |
| P3 | 151 targets in `busy`; 129 showed a tooltip | **54 cover the middle of another button, tab or row**, 19 of them three or more. Most are in the title bar (12) and the tab strip (11). The chat card covers up to 12 |
| P4 | A chat row's ⋯, opened by pointer, 10 times | The menu was never covered once it had settled. **In 7 of 10 the chat card stayed up beside the open menu**, for as long as was watched (1.4 s). In an earlier ten, one card lay over the menu 0.1 s after the press |

- **Two tooltips at once.** Resting on a mark inside a row shows the mark's tooltip and the row's, one over
  the other. Seen on **stale** in Repos and on two marks in a chat's row. #10927 does not name it.
- The worst cover: a tab's tooltip hides up to 9 controls of the pane below it, and **Stop every chat**'s hides
  seven in the title bar.

### Focus

| # | What | Result |
| --- | --- | --- |
| F1 | **Go** in Chats, filtered and not, at 1440 and 1920 wide | **The button itself is never drawn.** Its holder is 0 px wide, so all of its 43 px are cut. It is a tab stop; only its tooltip shows |
| F2 | 84 tab stops in `busy` | 63 have a whole ring by their boxes. The others were judged by eye or by pictures, below |
| F3 | 13 menus, popovers and dialogs opened by key | **All 13 gave the focus back.** One Escape was enough each time |
| F4 | **Turn the sandbox on** | The button goes and the focus falls to the page's body. Filed as #10942 |

- Cut rings: a pane's **Move** grip loses its left and right sides, and **Tile all** its top.
- A pane's path has a tab stop that is cut away whole: nothing shows, and the picture does not change by one
  pixel. Filed as #10941.
- Resize handles, fields and the switches do show the focus, on another element than the one that has it.
- F3 did not reach openers that opened nothing here (Other scopes…, Quiet now, the pane's notices).

### Jumps and stutter

| # | What | Result |
| --- | --- | --- |
| J1 | `live`, 30 s | **Not answered.** No row moved, but the scene changed only one row on screen in 20 s |
| J2 | Hover down nine chat rows | Nothing changed place or size |
| J3 | Hide and show the projects rail, 10 times | The width goes in steps (52, 40, 6, 0) and the terminals take their new width once, at the end. 7 and 5 layouts. Smoothness could not be judged |
| J4 | Close and open each side panel and half of the bottom panel, 3 times | A terminal's text reflows once each time, never twice |
| J5 | Drag a pane's divider, 10 times | The terminals reflow at **every step**: 13 widths for 12 moves, 63 layouts |
| J5 | Drag a chat's row onto a pane | The place is shown before letting go. A pane too narrow is outlined in red and says why |
| J6 | Scroll the chats list from top to bottom, 34 and 231 chats | No blank rows, in ten runs each. Frames as when idle |

**The wheel does nothing while the pointer is on a chat's name.** It scrolls from the row's mark, its ⋯ or
the filter. In Chromium 24% of the chats list and 40% of Asks is dead to the wheel in this way, because of
`overscroll-behavior: none` on every element (`App.css:58`). WebKit was not tried. Filed as #10940.

### What this changes in the ranking

| Finding | Before | Now |
| --- | --- | --- |
| The Go button in Chats (#10926) | 12, its ring is cut | **Up, to about 3.** The way to a hidden chat that needs you cannot be seen or pressed at all |
| The wheel is dead on cut text (#10940) | not found | **New, about 4** where the app draws in Chromium. To be tried in WebKit |
| Tooltips that stay (#10927) | 4 | The press stays high. **The scroll goes down**: a browser ends it within about 0.4 s |
| Two tooltips at once | not found | New, beside #10927 |
| Tooltips that cover the next target | "needs a browser" | **New, about 6**: 54 of 129 |
| A tooltip that stays 0.3 s | 5 | Confirmed, no change |
| Coming back to three panes | known, #10922 | The slowest press here. Measure again once #10922 is in |
| A chat switch slows with the list | not found | New, below the ones above |
| Focus lost, or on nothing (#10941, #10942) | not seen | New, beside #10929 |
| Findings 1 to 3, 6 to 11, 13 to 15 | | Not touched by these measurements |

### Where the reading half was wrong

- **Go**: it said the focus ring is cut. The whole button is.
- **The chat card** "goes at once on a press": true of a press on the row by its own run, but not of a press on
  the row's ⋯.
- **A scroll leaves a row's tooltip up**: only for a moment, in a browser.
- **"Unfolded" is not the most rows.** `busy` and `unfolded` both show 34 chats. **All** in the Chats view
  shows 231.
- **Selectors.** `one` has two chats in one tab: use `calm`. A chat in `busy` with sub-chats folds when
  pressed in this build: use 5, 9 and 13. Repos is `[aria-label="Repos"] [role="row"]`. There is no table with
  a cut cell in the scenes or four Settings pages tried. `aria-current`, the chips, the rail and
  the panel tabs were right.

### Still not measured

- Anything in WebKit, which is what the Mac app uses. The wheel first.
- Frames over 16 ms (J3, J5, J6): this needs a quiet machine with a real screen.
- J1, until the `live` scene moves chats that are on screen.
- P1 and P2 on a cut table cell, and P2 on the rows of Changes.
- F2 outside `busy`, and F4 on other buttons that turn themselves off.
- How long the core really takes.
