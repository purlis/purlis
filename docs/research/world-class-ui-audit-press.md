# Audit: what happens after a press

For [#10897](https://github.com/purlis/purlis/issues/10897), part of the map in
[#10887](https://github.com/purlis/purlis/issues/10887). Done on 2026-12-29 against `main` at `3db9b50c96`.
It changes no code and decides no design.

**How it was checked.** No browser could be installed in this chat, so nothing here was seen on a screen.
Each finding says which of these it rests on:

- **[Run]** The real component, run in jsdom on real timers. It shows when things come and go and what an
  event does. It shows no paint, layout, animation or scrolling.
- **[Read]** Read in the code.

**There are no press-to-paint times here.** They are in [Still to measure](#still-to-measure), with the
steps to get them. File paths are under `app/src/` unless they start with `docs/`.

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

## Still to measure

For a session with a browser. It needs `app/prototype` from the branch
`busy-window-and-audit-list-local-10888-crkxzm6k`, and `openWindow` and `show` from its `shoot.mjs`. **The
selectors were read from the code and never tried.** Repeat each time 10 times, and give the middle and the
worst.

**Times from press to paint.** Take `performance.now()` in a capturing `pointerdown` listener. Stop at the
second `requestAnimationFrame` after the awaited change is in the document. Use scene `one` for few rows,
`busy` for many and `unfolded` for the most.

| # | Switch | Scene | Press | Done when |
| --- | --- | --- | --- | --- |
| T1 | Chat | `one`, `busy`, `unfolded` | `[role="region"][aria-label="Navigation"] [role="row"][data-session]`, one that is not in front | that row has `aria-current="true"` and its pane is drawn. `one` has a single chat, so use `calm` if there is nothing to switch to |
| T2 | Chat in the three-pane tab, and back | `busy` | as T1 | all three terminals have text. Known to be slow: #10922 |
| T3 | Workspace | `busy`, `calm` | a chip in `header.title-bar` | the chats of that workspace are in front |
| T4 | Project | `busy`, `calm` | `nav[aria-label="Projects"] [data-scope="rail"][data-part="button"][data-variant="project"]` | the Chats tree shows the other project's rows |
| T5 | Panel | `busy` | the tabs of the activity bar: Chats, Explorer, Search, Asks, Updates | the view's first row is drawn |
| T6 | Fold and unfold | `unfolded` | the chevron of a chat with sub-chats | the rows are gone, or back |

**Tooltips.** Rest the pointer for 700 ms, then act.

| # | Scene | Target | Look for |
| --- | --- | --- | --- |
| P1 | `busy` | an icon button in `header.title-bar`; a row in `panel-repos`; a cut cell in `[data-scope="table"] [data-part="words"]`; a chat row | time from leaving to the last frame that shows `[role="tooltip"]`. Expect about 300 ms, and 150 for the chat card |
| P2 | `panel-repos`, `panel-changes` | a row with a tooltip: press it, then scroll the list with the wheel | does the tooltip stay (#10927), and does it move with its row |
| P3 | `busy`, `right-asks`, `panel-repos` | every `[data-tooltip-target]` and button on screen | does the tooltip's box cover the middle of another button or row. List which |
| P4 | `busy` | a chat row's ⋯ (`.chat-more button`), opened by pointer | is a tooltip or the chat card over the menu (#10826) |

**Focus.** `npm run -s window:count -- --scene busy --surface chats --keys 40`, and the same for `asks`,
`tabs` and `title-bar`.

| # | Scene | Do | Look for |
| --- | --- | --- | --- |
| F1 | `busy` | type in `[aria-label="Filter chats by name, persona, workspace or state"]` so that a chat that needs you is hidden, then Tab to `.chats-hidden-go` | is any of the ring seen (#10926) |
| F2 | all | at each stop, compare the ring's box with every ancestor that has `overflow: hidden` | other rings that are cut |
| F3 | `busy` | open and close each menu, popover and dialog with the keyboard | is the focus back on what opened it, or on `body` |
| F4 | `--settings you.accounts`, `--settings project.sandbox` | press a button that turns itself off | where `document.activeElement` is afterwards |

**Jumps and stutter.** Record with `PerformanceObserver` for `layout-shift` and `long-animation-frame`
(Chromium only).

| # | Scene | Do | Look for |
| --- | --- | --- | --- |
| J1 | `live` | nothing, for 30 s | rows that move while nobody touches them; the shift score |
| J2 | `busy` | hover down the chats list, slowly | does a row change size or move its words as its ⋯ appears |
| J3 | `busy` | hide and show the projects rail | frames over 16 ms while its width animates |
| J4 | `busy` | open and close each side panel and the bottom panel | does the terminal's text reflow more than once |
| J5 | `busy` | drag a chat's row onto a pane, and a pane's divider | frames over 16 ms; is the drop place shown before letting go |
| J6 | `unfolded` | scroll the chats list from top to bottom | blank rows; frames over 16 ms |
