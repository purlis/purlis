# Audit: everything that asks for attention

For [#10896](https://github.com/purlis/purlis/issues/10896), part of the map [#10887](https://github.com/purlis/purlis/issues/10887). Read at `3db9b50c96`, 2026-12-29. It changes nothing and decides nothing.

The pictures come from the prototype window, whose core is invented: dark, busy, 1440 x 900, Chromium. I also looked at light and calm. All project, chat and workspace names are made up. Paths are under `app/src/` unless they start with `S/` (`app/src-tauri/src/`), `C/` (`crates/purlis-core/src/`) or `U/` (`app/src/`).

## 1. The count

**The busy window shows 70 marks at once. 26 of them say that a chat waits for the person. 38 ask for nothing.**

A mark here is one drawn shape, number or coloured word that says something waits, moves, went wrong, is unsaved or is new.

![The busy window](world-class-ui-audit-attention/window-busy-dark.png)

| What the mark says | Marks | Where |
|---|---|---|
| A chat waits for the person | **26** | title bar 6, project rail 3, left bar 1, Chats 3, tabs 4, panes 2, Asks 6, Asks icon 1 |
| Something went wrong and stops nothing | **6** | failed ✕ and "stuck" ? in Chats, red bell count, red dot on Notices, ▲ on a workspace, "stale" in Repos |
| Nothing is asked | **38** | working rings 10, hourglasses 3, ticks 3, "working 20", unsaved or changed 12, new 5, a row's bell, a pane's grey bell count, Updates 15, Todos 18 |

The 26 marks stand for 35 waiting asks: 30 in the project in front, and 3 and 2 in two others. The window therefore does not show 26 things to do. It shows a few totals of one queue, over and over.

**One permission ask is said by about 17 marks at once**, and by 19 with its two "new" marks: the workspace's 5, the hand's 30, the rail's 9+, the Chats icon's 30, "needs you 7", the parent row's hand, the row's hand, the tab's badge, the pane's badge, the pane's "needs you", three scope counts in Asks, the shield, the hand, the words "Asks your permission" and the Asks icon's 9+.

### By hand and by script

| Area | By hand | By script | Why they differ |
|---|---|---|---|
| Title bar | 14 | 14 | |
| Project rail | 10 | 10 | |
| Left bar | 2 | 2 | |
| Chats | 13 | 12 | the bell on a row is grey, so the script does not take it |
| Tabs | 5 | 5 | |
| Panes | 8 | 7 | the "done" tick beside the word is grey |
| Asks | 7 | 6 | the blue bar of a new row is a border, not an element |
| Right bar | 7 | 7 | |
| Repos | 4 | 1 | three "2 changed" labels are grey |
| **Total** | **70** | **64** | six quiet marks |

My script picks marks by the named part that draws them. The prototype's own `noise.signals` says **76**. It counts elements in a strong colour, which is a different question: it counts a badge and the round inside it as two, and takes in coloured initials and the blue of a chosen icon. It leaves out grey counts (30, 22, 15, 18), ticks and the new bars.

The todo, branch, workspace and "27 chats running" numbers in the status line are not in the 70. They are totals and use no colour.

### What only the invented data causes

- All seven amber dots on the rail, and "2 changed" in the title bar: the prototype gives every project the same unsaved state.
- The amounts: 30 asks, 46 updates with 15 unread, 50 notices, 20 chats working. Asks sit on every eighth chat and failures on every thirteenth.
- "2 changed" and "stale" in Repos, and the failed MCP server.

**The rule behind each mark is the product's.** A person with one waiting chat and nothing else still gets nearly all of the 17 marks above. In the calm picture that is what happens: Asks draws the same 6 signals and 12 controls as in the busy one.

![The calm window](world-class-ui-audit-attention/window-calm-dark.png)

## 2. The patterns that explain most of it

1. **Every surface counts the queue for itself.** One ask is counted by chat, tab, pane, workspace, project, side icon, title bar and Dock. Nothing decides which one speaks when several are on screen.
2. **The same queue has different numbers.** 30, 9+ and "needs you 7" are on screen together, and one workspace says 5 in the title bar and 7 in Chats. Chats counts a chat whose task failed as "needs you" (`chatsList.ts:65`); Asks and the hand do not (`S/asking.rs:5216`).
3. **A colour does not have one meaning.** Red is both "needs you" and "went wrong". Amber is a workspace's waiting count, unsaved work, a warning and a waiting task. Blue is new, working, chosen and "open in another pane".
4. **The loudness follows the surface, not the event.** A new file change makes an amber dot. An ended forge sign-in or a session host that will not run makes no dot, no pip and no number, because the window's own lines never reach the Notices icon (`App.tsx:560`, `PlaneView.tsx:12919`).
5. **Things are filed by where they came from, not by whether they need the person.** Decisions are found in Asks, Updates, Notices, the pane's band and Settings. Asks also holds eight kinds that stop nothing.
6. **Good and usual states are marked.** 38 of 70 marks say work is running, finished, changed or new.
7. **Rows do not look like what they are.** At rest a row is loose text with a curved blue bar. It becomes a card only under the pointer. Pressing it opens nothing.

## 3. Findings, the most harmful first

| # | Finding | Evidence |
|---|---|---|
| 1 | **One ask is said about 17 times**, so the hand no longer means anything special. | Section 1 |
| 2 | **Serious lines of the window itself have no signal.** A session host that will not run, or an ended forge sign-in, is only a row inside the Notices list. The status line's Notices item draws no number, by design (`StatusLine.tsx:483`). | `App.tsx:560`, `PlaneView.tsx:12911-12919`, `:13034` |
| 3 | **Seven Settings warnings show nowhere else.** This is the maintainer's question. Two of them mean no chat can start there: `project-not-held` and `pool-runner-elsewhere`. The others: `pool-newer-runner`, `pool-limit-waits`, `pool-code-file-unreadable`, `dispatch-seals-unread`, `pools.read`. Six more have only a partial signal. | `settings/pools.tsx:1765`, `:1508`, `:1353`, `:1909`; `settings/PoolLimits.tsx:99`, `:247`; `settings/DispatchGrants.tsx:1383` |
| 4 | **Counts of one queue disagree**: 5 and 7 for one workspace, 30 and 9+ for one project. | `chatsList.ts:65`, `S/asking.rs:5216` |
| 5 | **The ask itself is the fourth thing in its row.** "Quiet now", three counts, "Snooze all", the chat's name twice and "Allow this action?" come before the command to be allowed. | [asks-dark.png](world-class-ui-audit-attention/asks-dark.png) |
| 6 | **Decisions sit outside Asks, without a dot.** "Allow from now on" is in Updates, whose rule is that nothing there needs an answer. `sandbox-offer`, `sandbox-team-off` and `clone-vouch` wait for an answer in Notices, but are toned as news. | [updates-dark.png](world-class-ui-audit-attention/updates-dark.png), `Notice.tsx:1196` |
| 7 | **Eight kinds of ask stop nothing**, and yet count, bounce and notify as a stopped chat does. | Appendix B |
| 8 | **Rows in Asks, Updates and Notices look like cards only on hover**, and a press on the row opens nothing. The maintainer's complaint is confirmed: 12 x 8 px of padding and a 10 px corner are always there, but the fill comes only with the pointer. | Section 5 |
| 9 | **The folded pane band also hides asks.** Folded is the default, one line is left ("N waiting"), and nothing opens the band. Two comments in the code still say asks stay as full cards. | `Notice.tsx:1968`, `:2103`; comments at `:238`, `:1872` |
| 10 | **The app-update notification ignores Quiet and focus, has no off switch, and comes back at every check** that finds the update: a minute after the start, then every six hours. | `S/updates.rs:149`, `:303` |
| 11 | **The marks of two workspaces run together.** The ring, blue pip and ▲ of one stand within about 35 px of the next one's name, so ▲ reads as its neighbour's. | [title-bar-right-dark.png](world-class-ui-audit-attention/title-bar-right-dark.png) |
| 12 | **Notices shows one row at a time.** Two headings, a search, seven filters and a group heading come first, and 33 of 50 lines are called "Other notices". | [notices-dark.png](world-class-ui-audit-attention/notices-dark.png) |
| 13 | **"Stuck" looks like a question**: an orange "?" in a circle, beside hands that do mean a question. | [rail-and-chats-dark.png](world-class-ui-audit-attention/rail-and-chats-dark.png) |
| 14 | **The bar for "new" is the bar for "open in another pane"** and nearly the bar for "chosen". | `ui/message/message.css:54-62`, `App.css:3481-3491` |
| 15 | **By keyboard the content is 35 to 74 stops away**, and rows in Notices cannot be reached as rows. | Section 5 |
| 16 | **An opened band pushes the chat's text down**, about 200 px in the busy window. In a short pane even the folded band leaves an empty framed strip. | [pane-notices-open-dark.png](world-class-ui-audit-attention/pane-notices-open-dark.png), [pane-empty-strip-dark.png](world-class-ui-audit-attention/pane-empty-strip-dark.png) |
| 17 | **A chat that ended its turn on a question is both an ask and an update.** Every ended turn makes an Updates line and adds to the bell's count. | `finishRows.ts:118` |
| 18 | **Two signals reach nobody.** The `repos-glance` event has no reader, and the "push ask lost" update is kept and then left out of the list. | `S/windows.rs:186`, `S/chatpush.rs:315` |

## 4. Five events, and every place each one shows at once

Read from the code. For the first event I also checked the picture. "If" gives the condition.

### A chat asks a permission: up to 22 places

| Group | Places |
|---|---|
| Outside the window | Dock number; system notification (if not Quiet and not already looking); a second one with a sound (if turned on); the phone's Inbox (if open) |
| Whole window | the hand with its number; a bounce of the Asks icon, again after 5, 10, 20, 40 and 60 minutes; a line for screen readers |
| Project and workspace | rail number; workspace number; the row in the workspace switcher |
| Side bars | the Chats icon's number; the Asks icon's number; its "new" pip |
| Chats | the row's hand; its parent's hand; "needs you N" |
| Tabs and panes | the tab's badge; "N more" with a hand (if hidden); the pane's badge and words; its "Answer below" notice (if on screen), or a notice in another pane (if not); the harness's own prompt |
| Asks | the row, with a countdown (if it can run out) |

### A chat asks a question

The same shared places, less the countdown and "Answer below", plus the strip with a hand under the pane (or a form, for a task's question), the text in the terminal, and **a "turn finished" line in Updates with its number**.

### A chat fails

The failed mark on its row, tab and pane; the band over its last screen; "chat failed" in Updates with the number and the pip; "Failed" in All chats; the phone, if open. **No hand, no ask, no Dock number, no notification.**

When it is a task, add: "task failed" in Updates; a finished row; a notification, if the person asked for that task; and its parent now counts under "needs you" in Chats, though the hand does not count it. I did not check whether the "chat failed" and "task failed" lines both stand for one task.

### A forge sign-in runs out

- One line in the Notices list, for an account signed in through the browser. A token pasted by hand gets no such line.
- One notice per forge in **each** chat that needed it, in its pane's band, or in Notices when it has no pane. It turns the pane's bell red, or the Notices icon's dot.
- The refusal in the terminal, and "signed out" in Settings › Accounts.
- **Not** in Asks, the hand, Updates, the Dock or a notification. Until a chat trips over it, nothing outside the Notices list says so.

### An update to the app is ready

A blue pill in the title bar, "X available", then "Restart to update"; it cannot be put away. A system notification at every check. A link in Settings beside a runner that is too new. **Not in Updates**, where its name would lead a person to look, nor in Notices.

## 5. The scores

`prototype/AUDIT.md`, dark, busy, 1440 x 900. Checks 1, 2, 4, 5, 7, 12, 13 and 14 come from the script. Where I was between two scores I took the lower.

| # | Check | Asks | Updates | Notices | Pane notices, opened |
|---|---|---|---|---|---|
| 1 | Signals | 2 (6) | 3 (3) | 3 (1) | 3 (1) |
| 2 | Controls at rest | 2 (12) | 2 (10) | 2 (10) | 3 (5) |
| 3 | Said twice | 1: chat name, its state, its age | 1: "Updates" twice, blocked twice | 1: "Notices" twice, 33 twice | 2: the number, 2 |
| 4 | Left edges | 0 (10) | 0 (11) | 0 (9) | 2 (4) |
| 5 | Spacing | 1 (6) | 1 (6) | 2 (5) | 3 (3) |
| 6 | Hierarchy | 0: red counts, shield and chat name beat "Run: …" | 3: the first row, though its title is cut | 2: the "All" filter is first | 3: the first row, though its title is cut |
| 7 | Text steps | 3 (3) | 1 (5) | 1 (5) | 2 (4) |
| 8 | Like its neighbours | 1: no search, tall rows | 1: no search, tall rows | 1: search not under the heading, tall rows | 0: heading, close, search, rows |
| 9 | Guessed presses | 1: × right; the row opens nothing; Stop did nothing here | 2: × and Go to chat right; the row opens nothing | 3 | 2: × and fold right; the row opens nothing |
| 10 | Answers a press | 2: row about 130 ms | 2: Go to chat about 110 ms | 3: 41 to 93 ms | 1: the row does not answer |
| 11 | Motion | 2: an 800 ms fade | 1: 280 ms, and a shadow | 3 | 2: an 800 ms fade |
| 12 | Cut words | 3 (0) | 2 (2) | 3 (0) | 3 (0 by script; I see two cut titles) |
| 13 | WCAG | 3 | 3 | 3 | 3 |
| 14 | Small targets | 1 (3) | 1 (4) | 2 (1) | 3 (0) |
| 15 | Keyboard | 2: 4 stops inside, 64 before | 1: 5 inside, 64 before | 0: 9 inside, 74 before, rows not stops | 3: 2 inside, 35 before |
| 16 | Copy | 1: "Workspace", "Quiet now" | 2: "Workspace" | 2: "Forge" | 1: "harness", a cut title |
| | **Total of 48** | **25** | **26** | **31** | **36** |
| | Lowest three | 4, 6, then 3, 5, 8, 9, 14, 16 at 1 | 4, then 3, 5, 7, 8, 11, 14, 15 at 1 | 4, 15, then 3, 7, 8 at 1 | 8, then 10, 16 at 1 |

The pane band scores best and still hides the most: folded, as it is by default, it has almost nothing to score.

How sure I am:

- **Speed varies here.** The Mac was at a load of about 50. The Asks row answered in 39, 121, 147 and 170 ms, and Go to chat in 40, 112 and 385 ms. I scored on the middle value.
- **Stop in Asks** changed only the row's fill, and no act was asked of the core. The code runs it only when the chat's own Stop is available (`PlaneView.tsx:12276`), so the invented core may be the reason. I do not list it as a fault.
- **The 800 ms fade** may belong to something that was already moving when I pressed.
- **The whole window**, by script: 76 signals, 132 controls, 84 left edges, 34 small targets, 27 cut texts, no endless motion. It scores 0 on checks 1, 2, 4, 5 and 14.

**Light and calm.** Light has the same faults and the same numbers, except that Asks counts 2 signals, not 6. In light the amber dots turn nearly black and the red counts dark, so they shout less but say less too. Axe finds no violation in either. Calm removes the volume but not the repeats.

![Light, with Notices open](world-class-ui-audit-attention/window-notices-light.png)

### The second reader

A sub-agent scored Asks and Notices without seeing my scores. The eight counted checks came out the same. Of the 16 judged scores, 10 are the same; five differ by one point and one by two. I kept mine as they were.

| Surface | Check | Mine | Second reader | Why |
|---|---|---|---|---|
| Asks | 6 Hierarchy | 0 | 2 | They saw the bold "Run: …" line second in the blurred picture. I saw the red counts, the shield and the chat's name first. They called second and third close. |
| Asks | 8 Neighbours | 1 | 0 | They also counted the chosen row's grey fill. I took no row as chosen. |
| Asks | 10 Answers | 2 | 3 | They measured 0 to 11 ms where I had 39 to 170 for the row. The load on the Mac explains this better than the product does. |
| Asks | 11 Motion | 2 | 3 | They saw nothing move, which makes my 800 ms fade doubtful. |
| Asks | 16 Copy | 1 | 0 | They took the numbers 1, 5 and 9+ as separate pieces that do not say what they count. |
| Notices | 8 Neighbours | 1 | 0 | They also counted the number beside a group's name, which is not at the right end. |
| **Total** | Asks | **25** | **27** | |
| **Total** | Notices | **31** | **30** | |

They found two of the same things unasked: Stop in Asks gave no sign of doing anything, and the blue bar of a new row looks like the mark of a chosen one. They also saw that pressing the first card in Notices changes nothing. I used a filter for that press, because no card was wholly on screen; with the card, Notices would lose three points.

## 6. How I know the list is complete

| Kind | Why nothing is missing | Number |
|---|---|---|
| Notices | Every standing line must be a `Notice`; `Notice.guard.test.ts` fails on one built by hand. A walk of the syntax tree found every use, and a script checked each is in the table. | 316 uses, 155 files, 277 causes |
| Other lines read aloud | The same guard lists each one by file with its exact count and its reason: errors beside a button just pressed, progress, read failures. | 395 in 178 files, not listed one by one here |
| Asks | The 39 cases of `AskSource` in the core, the same 39 in the window's types, and an exhaustive match for the notification's words. | 39 |
| Updates | The core's 19 kinds are the window's 19. | 19, and 3 project notices |
| System notifications, Dock, sound | A search of the app, the crates and the iPhone app for every such call. | 2 senders, 1 Dock number, 1 Dock bounce, 1 sound |
| Core events | A script listed every emit and matched it to its listener. | Appendix D |
| Badges, counts, chat marks, rail and title-bar marks | Each is one shared component, and lint refuses one drawn by hand. I listed every use. | Section 7 |
| Moving marks | Every `infinite` animation in the stylesheets. | 5 |
| Toasts | None. #6004 (ADR 0121) took away the last card that popped up, and a search finds only comments. | 0 |

**Not covered:** badges that only label a row on a page the person opened (Skill studio, pool setup, Settings) are named as groups, not one by one. The iPhone app's own screens are not listed. What extensions draw inside their own views cannot be known from this code.

## 7. The full list: marks, counts, dots and moving things

"Needs you" says whether the mark means that the person must act. None of these can be dismissed by itself unless the table says so: a mark goes when its cause goes.

| Mark | What triggers it | Where | Stays, and how it goes | Needs you | Also said by | File |
|---|---|---|---|---|---|---|
| Hand and number | asks of the project in front | title bar | until answered | yes | Asks icon, Chats icon, rail, workspaces | `NeedsYou.tsx:152` |
| Faint hand | a chat that cannot say it waits | title bar | until it can | maybe | `chat-quiet` in Asks | `NeedsYou.tsx:152` |
| Workspace number, amber | asks in that workspace | title bar, switcher | until answered | yes | hand, rail | `TitleBarSwitch.tsx:523` |
| Workspace ring | a chat works there | title bar | while it works | no | row, tab, pane | `ui/titlebar/TitleBarWorkspaces.tsx` |
| Workspace ●, ▲ or ✋ | a result, a stale repo, a dormant pin, a removal asked | title bar | until mended or dismissed | sometimes | Notices | `ChipNotices.tsx:490-524` |
| Workspace "new" pip | something there not seen | title bar | until seen | no | the icon's pip | `ui/titlebar/TitleBarWorkspaces.tsx` |
| Save state | unsaved, waiting, blocked, red checks, incoming commits | title bar | until saved | blocked: yes | rail's dot, Changes, Notices | `SavingView.tsx:793` |
| App update pill | an update offered, installing, ready, failed | title bar | until installed; cannot be put away | when it suits | system notification | `Updates.tsx:309` |
| Stopped · Re-arm | everything was stopped | title bar | until re-armed | yes | nothing | `KillSwitch.tsx:118` |
| Rail number, red | asks in that project | project rail | until answered | yes | hand | `ui/rail/Rail.tsx:114`, `ProjectRail.tsx:467` |
| Rail dot, amber | the project has unsaved work | project rail | until saved | no | save state | `ui/rail/Rail.tsx:114` |
| Rail dot, top left | a project's policy waits to be accepted | project rail | until accepted | yes | Notices, a dialog | `ui/rail/Rail.tsx:114` |
| Rail ring, rail ! | the project loads, or did not | project rail | until read | !: yes | the project's page | `ui/rail/Rail.tsx:114` |
| Rail "below" | asks in projects scrolled out of sight | foot of the rail | until answered | yes | rail numbers | `ui/rail/Rail.tsx:394` |
| Chats number, grey | chats in the queue, with failed tasks' parents | left bar | until answered | mostly | hand | `PlaneView.tsx:13005` |
| Changes number, grey | uncommitted files | left bar | until committed | no | Repos, save state | `PlaneView.tsx:12992` |
| Repos number, grey | commits behind or ahead | left bar | until updated | no | Notices, if stale | `PlaneView.tsx:12984` |
| Asks number, red | asks of the project | right bar | until answered | yes | hand | `PlaneView.tsx:13018` |
| Updates number, grey | unread updates of the person's chats | right bar | until read, or 24 hours | no | none | `PlaneView.tsx:13023` |
| Notices dot | red: a project notice says something is broken; amber: one asks a decision | right bar | until mended or dismissed | sometimes | the workspace's ▲ | `PlaneView.tsx:13034` |
| Todos number, grey | open todos | right bar | until done | no | status line | `PlaneView.tsx:13042` |
| "New" pips | unseen asks, updates, notices | right bar | one second in view | no | the row's bar and "new" | `PlaneView.tsx:12976`, `ActivityBar.tsx:225` |
| Asks icon bounce | an ask arrives, then reminders | right bar | three bounces; again after 5, 10, 20, 40, 60 minutes | yes | notification | `handBounce.ts:29` |
| Artifact number | a pinned page's own number | side bar | the page's data | unknown | none | `ArtifactBadge.tsx:25` |
| Chat state mark | needs you, stuck, failed, working, waiting, idle, ended, unknown | row, tab, pane, Asks, All chats | while true; knocks twice as it starts to need you | two of eight | words in the pane | `shownState.ts:151`, `ui/chat-mark/ChatMark.tsx:20` |
| "needs you N", "working N" | chats in each state | Chats | while true | the first | Chats number | `ChatsSection.tsx:161` |
| Row's hand, parent's hand | the chat, or one under it, waits | Chats | until answered | yes | state mark on the row | `ChatsSection.tsx:1811`, `:1848` |
| Row's bell | the chat has pane notices | Chats | until dismissed | sometimes | pane's bell | `ChatsSection.tsx:1825` |
| "N new blocked" | the sandbox blocked something | row, pane | until opened | no | Updates, band | `BlockedMarker.tsx:16` |
| Finished tasks number | tasks folded away | Chats | until cleared | no | Updates | `ChatsSection.tsx:2090` |
| Tab's hand, "N more" | a hidden chat waits | tab strip | until answered | yes | row, title bar | `TabChip.tsx:292`, `StripMarks.tsx:277` |
| Pane state and word | the state mark again, with a word | pane head | while true | two of eight | tab, row | `LayoutPanes.tsx:504` |
| Folded pane's hand | a chat in a folded pane waits | pane rail | until answered | yes | tab, row | `PaneRail.tsx:119` |
| Pane's bell and number | pane notices; red if one is trouble | pane head | until dismissed | sometimes | row's bell | `LayoutPanes.tsx:2154` |
| Policy and repo-lock marks | a policy differs, a lock has a gap or cannot be read | pane head | while true | sometimes | band, Notices | `LayoutPanes.tsx:587-593` |
| Smart-close mark, breathing | a chat writes its record | row, pane head | until written | no | Notices | `NeedsYou.tsx:24` |
| Waiting strip | the chat's turn ended on the person | under the pane | until answered | yes | Asks | `WaitingStrip.tsx:77` |
| New bar and "new" | an unseen row | Asks, Updates, Notices | one second in view | no | pip | `ui/message/message.css:54` |
| Asks scope numbers, red | asks by chat, workspace, project | Asks | until answered | yes | each other, hand | `Inbox.tsx` |
| "2 changed", "stale", numbers | a clone's state | Repos | until mended | no | Changes number, Notices | `Explorer.tsx` |
| Touch dot, breathing | a chat works on that file now | file tree | a few seconds | no | none | `Explorer.tsx:2431`, `App.css:3182` |
| Doctor's verdict | findings that are not in Notices | status line | until mended | sometimes | Notices | `Doctor.tsx:883` |
| Notices item: dot, pip, card | an action's result, with no workspace to show it | status line | until dismissed | no | Results | `StatusLine.tsx` |
| Builds number | builds waiting or running | status line | while true | no | none | `BuildSlots.tsx:244` |
| Extension badges and notes | what an extension reports | status line | the extension's | unknown | none | `StatusLine.tsx` |
| Settings numbers | something in that page waits | Settings' list | until mended | sometimes | often nothing | `ui/panel/ViewNav.tsx:103` |
| Label badges | "Waiting", "High risk", "Needs review" and the like | Skill studio, Settings, pool setup, vaults, work items | page's life | sometimes | a notice on that page | uses of `Badge` |
| Dialogs that open by themselves | quitting; the launch after an update; a policy to accept | over the window | until answered | yes | policy: Notices | `App.tsx:4265`, `:4294`; `StandingNotices.tsx:330` |
| Spinners, breathing marks, browser and meter bars | something loads or runs | anywhere | while it runs | no | words beside it | `App.css:6664`, `:6677`, `:10080`; `ui/meter/meter.css:88` |

At rest the busy window had no endless motion. The working rings stand still.

## 8. What I could not check

- The real app with real data. Everything seen is the prototype; lifetimes and conditions come from the code.
- WebKit, which the app uses on a Mac. All numbers are Chromium's.
- System notifications, the Dock, the sound and the phone: read, not seen.
- The four other events on screen: the prototype has no scene for an ended sign-in or an app update.
- Whether a failed task leaves one update or two.
- "Needs an action" in the notices table is a reading of each notice's words, not a fact in the code.

## Appendix A. Every notice (277 causes)

Read from the code by a sub-agent; I checked by script that every line number is right: 320 point at the notice itself and 15 at the place that names its cause.

- Paths are under `app/src/`. Line = the `<Notice` element.
- **Band** = the pane's notices band. While the chat is in no pane, its band notes are drawn in the Notices centre instead, with Go to chat (`StandingNotices.tsx:591`); its asks are not (they are in Asks).
- **Centre** = the Notices view. **Centre (window)** = the window's own lines, listed at the top of the Notices view, or on the opener's page with no project in front (`App.tsx:3917`).
- **Dismiss**: *kept* = in the layout file, per project, until the cause changes (`KEPT`); *window* = in this window's memory, gone at relaunch or remount; *core* = the core is told, so it lasts and holds in every window; *machine* = seen once on this machine; *none* = answer only.
- **Action**: *yes* = something is stopped until answered; *decide* = a decision or a repair, nothing here is held open for it; *no* = news.
- "Goes when mended" = no timer; it leaves when the state it names ends.
- Judged from code and its comments. The wording "yes / decide / no" is this inventory's reading, not a field in the code.

### Pane band: asks (never counted on the bell)

| family | trigger | where drawn | tone | stands / ends by itself | dismissed | action | file:line |
|---|---|---|---|---|---|---|---|
| `dispatch-grant` | chat wants to dispatch or hand off to a persona with no grant; policy-locked variant; result of an Allow | Band + Asks row | trouble; news once allowed | until answered in either place | none (row can be closed on this pane); locked: Dismiss = keep blocked; result: window | yes | DispatchGrantNotice.tsx:169, 337, 462 |
| `workspace-removal` | chat asks to remove a workspace | Band + Asks; ✋ dot on that workspace's chip | news; trouble if refused | until answered | none | yes | WorkspaceRemovalNotice.tsx:91 |
| `proposed-change` | chat proposes a change to a configuration file | Band + Asks | news; trouble if refused | until answered | none | yes | ProposedChangeNotice.tsx:90 |
| `browser` / `browser-needs-you` | first browser call; page needs the person (Take over) | Band + Asks | news; trouble if refused | until answered | none | yes | BrowserAskNotice.tsx:102 |
| `browser-sites` | browser held back a site new to the project | Band + Asks; also the browser view's own band | news; trouble if refused | until answered | none | yes | BrowserAskNotice.tsx:102, BrowserView.tsx:638 |
| `pool-login` / `pool-tool` | chat on a pool asks for a login or one tool run | Band + Asks | news; trouble if refused | until answered | none | yes | BrowserAskNotice.tsx:102 (via PoolAskNotice.tsx) |
| `browser-login` | chat suggests a login in its browser | Band + Asks | news; trouble if refused | until answered | none | yes | BrowserLoginNotice.tsx:49 |
| `secret-fill` | chat asks purlis to fill a vault value | Band + Asks | news; trouble if refused | until answered | none | yes | SecretFillNotice.tsx:131 |
| `secret` / `run-grant` | a run lacks a key, or runs an undeclared program | Band + Asks | news; trouble if refused | until answered | none | yes | SecretAskPaneNotice.tsx:67 |
| `paused` | chat paused at budget, or as looping | Band + Asks | news; trouble if refused | until answered | none | yes | PausedNotice.tsx:58 |
| `merge-hold` | a merge the chat ran is held | Band + Asks | news; trouble if refused | until answered | none | yes | MergeHoldNotice.tsx:181 |
| `terminal-prompt` | chat on screen stopped on its harness's prompt | Band + Asks | attention | until the prompt is answered | none | yes | TerminalPromptNotice.tsx:32 |
| `task-permission` | chat or task off screen waits on a permission prompt | Band of its pane + Asks | trouble | until answered | Dismiss hides for this run, in every window; the ask stays | yes | TaskPromptNotice.tsx:110, 122 |
| `task-question` | task question the window cannot draw; line left when an agent answered | Band; the cannot-draw one also in Asks | attention; news | cannot-draw: until answered; closing line: until dismissed | cannot-draw: closed on this pane; closing: window | yes; closing: no | QuizBand.tsx:319, QuizClosing.tsx:73, 141, 146 |
| `sandbox-blocked` | the sandbox blocked an operation; `:allowed` and `:read-back` follow-ups | Band + Asks while it is an ask | trouble; news after | until answered, or put away | with an answer: none; else window or core | yes for an ask; decide or no for the rest | SandboxBlockNotice.tsx:214, 226, 308, 746, 768, 797, 808, 829, 856, 895, 906, 1054 |
| `sandbox-blocked-tasks` | several tasks hit one block | Band of the asking chat + Asks | trouble | until answered | none | yes | TaskBlocksNotice.tsx:302 |
| `sandbox-blocked-tasks-allowed` | result of that answer | Band | news | until dismissed | window | no | TaskBlocksNotice.tsx:351 |
| `pass-on` | tasks of a chat with no sandbox wait to run the same way | Band + Asks | attention | after 10 min the tasks start sandboxed; the question stays | none | yes for 10 min, then decide | PassOnNotice.tsx:300 |
| `vault-refused` | chat's persona is not tagged for a vault; `:answered`, `:said` follow-ups | Band + Asks | trouble; news after | until answered | none; follow-ups window | yes | VaultRefusedNotice.tsx:134, 160, 291 |
| `persona-grants` | a resumed chat holds back its persona's hosts | Band | news | until Allow, Keep or Restart | Keep puts it away until the tab opens again | decide | PersonaGrantsNotice.tsx:62, 88, 104 |

### Pane band: notes (counted on the bell)

| family | trigger | where drawn | tone | stands / ends by itself | dismissed | action | file:line |
|---|---|---|---|---|---|---|---|
| `draft-ready` | chat drafted a skill | Band | news | until dismissed or handled | every window, until it drafts again | decide | DraftReadyNotice.tsx:37 |
| `signing-refused` | forge refused unsigned commits | Band + the lane's row in Dispatches | attention; trouble; news once sent | until signed and sent, then dismissed | core | decide | SigningRefusal.tsx:150, 157 |
| `tasks-share-a-folder` | two tasks work in one folder | Band | news | goes when one is left | window | no | TasksSharingNotice.tsx:34 |
| `by-hand` | harness started by hand in a shell | Band | news | until answered | window | decide | ChatNotices.tsx:155 |
| `start-found` | something found at the chat's start (AGENTS.md) | Band | news | until dismissed | window; none while asking | decide | ChatNotices.tsx:252, 278 |
| `try-again` | a fix landed; retry offered | Band | news | until pressed or dismissed | window | decide | TryAgainNotice.tsx:74 |
| `sandbox-policy` | policy now requires a sandbox | Band | news | goes on restart | window, for this policy | decide | SandboxChanged.tsx:245 |
| `mcp-failed` | MCP server failed twice | Band | trouble | until retried | core | decide | McpFailedNotice.tsx:50 |
| `input-refused` | what was typed was not sent | Band | trouble | until dismissed | every window | decide | InputRefusedNotice.tsx:23 |
| `skills-missing` | started without a named skill | Band; Skills chip on the pane | trouble | this run of the chat | core | decide | SkillsMissingNotice.tsx:40 |
| `skills-changed` | skills changed since start | Band | news | until restart | window, until they change again | decide | SkillsChangedNotice.tsx:67 |
| `chat-lost-with-the-host` | program ended with its session host | Band | trouble | until Resume or Dismiss | core | decide | HostLostNotice.tsx:71 |
| `chat-hibernated` | person hibernated the chat | Band | news | goes when it wakes | none (Resume) | decide | HibernatedNotice.tsx:69 |
| `chat-unsent` | typed text not read by the woken run | Band | news | until dismissed | window | decide | HibernatedNotice.tsx:182 |
| `chat-not-hibernated` | hibernate refused | Band | trouble | until dismissed | window | no | HibernatedNotice.tsx:252 |
| `chat-move` | move waits for the turn, or for a sign-in | Band | news; attention for a sign-in | goes when moved | every window; none while Cancel move is offered | sign-in: yes (the move waits); else no | MoveNotice.tsx:75, 98, 223 |
| `chat-moved` | moved by itself after a sign-in | Band | news | until dismissed | every window | no | MoveNotice.tsx:51 |
| `chat-move-failed` | move did not happen | Band | trouble | until dismissed | window + core | decide | MoveNotice.tsx:143 |
| `task-quiet` | task silent for a while | Band | news | goes when heard again | core | no | TaskQuietNotice.tsx:29 |
| `mode-differs` | harness reports a mode purlis did not set | Band | news | stands for the run | window, until another mode | no | ModeDiffersNotice.tsx:58 |
| `forge-sign-in-needed` | chat's forge sign-in missing or ended | Band | trouble | goes on sign-in | window, until that host's state changes | decide (the chat's forge calls fail meanwhile) | SignInNeededNotice.tsx:48 |
| `undeclared-program` | runner refused an undeclared program | Band | trouble; attention; news | until dismissed or allowed | window | decide | UndeclaredProgramNotice.tsx:98, 116, 134 |
| `memory-ended` | process ended for memory | Band | trouble | until dismissed | window, until the next report | no | MemoryEndedNotice.tsx:50 |
| `disk-full` | disk almost full | Band | trouble | goes when it recovers | window, for this fall | decide | DiskFull.tsx:56 |
| `forge-lock-open` | repo lock has a gap; once a day per repo | Band; mark on the pane head | attention | shown for the day until in sight 3 s; goes when locked | window; the core counts the day used | decide | LockOpenNotice.tsx:208, 221 |
| `forge-lock-accept-refused` | that Accept failed | Band | trouble | until dismissed | window | no | LockOpenNotice.tsx:179 |
| `view-offer` | extension offers its view | Band + Centre, both at once | news | until answered | window; clears both | no | ViewOpen.tsx:150 |
| `restart` | restart refused | Band | trouble | until answered | window | decide | ChatNotices.tsx:512 |
| `restart-not-yet` | restart cannot happen yet | Band | news | until answered | window | no | ChatNotices.tsx:524 |
| `restart-waits-for-the-turn` | restart queued | Band | news | goes at the turn's end | none | no | ChatNotices.tsx:544 |
| `restart-by-hand` | harness does not report its turn's end | Band | news | goes on restart | none | decide | ChatNotices.tsx:554 |
| `restart-running` | restart under way | Band | news | goes when started | window | no | ChatNotices.tsx:99 |
| `chip-explained` | first dispatch on this machine | Band | news | once | machine | no | ChipExplained.tsx:68 |
| `where-you-answer` | first task question | Band | news | once | machine setting | no | QuizBand.tsx:289 |
| `chat-ended` | program exited, chat or task ended | Under the band in the pane, outside its fold (`LayoutPanes.tsx`, `{ended}`) | news | until Resume or Clear pane | none | decide | EndedBand.tsx:91 |

### Notices centre: the project's lines

| family | trigger | where drawn | tone | stands / ends by itself | dismissed | action | file:line |
|---|---|---|---|---|---|---|---|
| `window-trouble` | a window action was refused | Centre; brings the view forward | trouble | until the next one or dismissed | window | no | StandingNotices.tsx:224 |
| `chat-resumed` | chat in front resumed at launch | Centre, only for the chat in front | news | the run | kept | no | StandingNotices.tsx:239 |
| `chat-untaken` | reattached, state not handed over | Centre, front chat only | news | the run | kept | no | StandingNotices.tsx:249 |
| `chat-guessed` | resume had to guess profile or folder | Centre, front chat only | news | the run | kept | no | StandingNotices.tsx:260 |
| `chat-fresh` | came back as a new chat | Centre, front chat only | news | the run | kept | no | StandingNotices.tsx:273 |
| `sandbox-offer` | old project never asked about the sandbox | Centre | news | until answered | none | decide | SandboxOffer.tsx:50 |
| `sandbox-changed` | sandbox changed under running chats | Centre | news | goes when they restart | kept | decide | SandboxChanged.tsx:178 |
| `sandbox-expects` | project expects what this machine cannot allow | Centre; while it can be allowed it is an ask in Asks only | news | until answered | none (Got it / Not now) | decide | ProjectExpectsNotice.tsx:162 |
| `sandbox-hosts` | persona's hosts or tools wait; or a teammate changed project hosts | persona: Centre + Asks; project: Updates › Project | news | persona: until answered; project: once | persona: none (Not now); project: core | decide | PersonaHostsNotice.tsx:121, ProjectHostsNotice.tsx:59 |
| `sandbox-answers-unread` | stored persona answers unreadable | Centre + Settings › Sandbox | attention | goes when answered again | none | decide | PersonaAnswersUnreadNotice.tsx:39 |
| `sandbox-team-off` | project committed the sandbox off | Centre | news | until answered | none; window where it cannot be answered | decide | TeamSandboxOffNotice.tsx:74, 83 |
| `policy-unreadable` | a policy value could not be read | Centre | news | goes when fixed | window | decide | ProjectPolicyNotice.tsx:193 |
| `nevers-new-key` | never-dispatch list sealed with another key | Centre | news | until kept | none; window where it cannot be answered | decide | ProjectPolicyNotice.tsx:252, 260 |
| `nevers-unvouched` | never-dispatch list not sealed | Centre | news | until sealed | none; window where it cannot be answered | decide | ProjectPolicyNotice.tsx:270, 278 |
| `policy-prerequisite` | project policy waits for acceptance | Centre + an alert dialog raised over the window | attention | until accepted | none | decide | PrerequisiteDialog.tsx:481 |
| `policy-accepted` | it was accepted | Centre | news | until dismissed | window | no | PrerequisiteDialog.tsx:568 |
| `policy-watch-announced` | upgrade note, once | Centre | news | once | machine | no | PolicyWatchAnnounced.tsx:42 |
| `doctor-finding` | doctor found something; one line for all | Centre; left out of the status count (`Notice.tsx:1179`) | trouble on a fail, else news | goes when mended | kept, each finding | decide | Doctor.tsx:699 |
| `runner-key-changed` | project's runner answers with another key | Centre; panes say Reconnecting | trouble | goes when reconnected | window | yes (its chats are cut off) | RunnerKeyChangedNotice.tsx:36 |
| `runner-gone` | runner removed outside purlis | Centre; panes | trouble | goes when made again | window | yes (its chats cannot start) | RunnerGoneNotice.tsx:77 |
| `runner-link-down` | link down over 30 s | Centre; panes say Reconnecting | trouble | goes when linked | window, until the reason changes | decide (purlis retries) | RunnerLinkDownNotice.tsx:47 |
| `fresh-runner-kept` | task's runner kept with unfetched work | Centre | attention | goes when the runner goes | window | decide | FreshRunnerKeptNotice.tsx:140 |
| `fresh-runner-gone` | that runner is gone | Centre | trouble | goes when forgotten | window | decide | FreshRunnerKeptNotice.tsx:120 |
| `queued-merge-unread` | merge queue cannot be read | Centre | attention | goes when the forge answers | window; returns if a chat is refused for it | decide | QueuedMergeUnreadNotice.tsx:82 |
| `browsers-at-quit` | browsers open at the last quit | Centre | news | once | core | no | BrowsersAtQuitNotice.tsx:47 |
| `stale-clone` | repo off its default branch, or moved remote | Centre + chip card and dot | news; trouble if the fix was refused | goes when mended | kept; clears both | decide | StaleCloneNotices.tsx:270, ChipNotices.tsx:524 |
| `stale-clone-unread` | that check could not run | Centre | trouble | next check | window | no | StaleCloneNotices.tsx:262 |
| `clone-vouch` | clone made outside purlis | Centre | news; trouble if refused | goes when trusted | kept | decide | CloneVouchNotice.tsx:57, 67 |
| `forge-sign-in-replaces` | old token lines the sign-in replaces | Centre | news | goes when removed | kept | no | ForgeReplacedNotice.tsx:49 |
| `session-saved` | smart close wrote its record | Centre | news | until dismissed | window | no | StandingNotices.tsx:372 |
| `smart-close-kept-open` | record saved, chat not ended | Centre | news | while its tab is there | window | decide | StandingNotices.tsx:396 |
| `pin-dormant` | pinned workspace is gone | Centre + dormant chip's card | news | goes when it returns | kept; clears both | decide | StandingNotices.tsx:416, ChipNotices.tsx:524 |
| `pin-forgotten` | pin forgotten, Undo | Centre; brings the view forward | news | the run | window | no | StandingNotices.tsx:456 |
| `memory-deleted` / `memory-moved` | memory deleted or moved, Undo | Centre; brings the view forward | news; trouble if Undo failed | timed, 8 s | timed only | no | MemoryEdits.tsx:280 |
| `layout-changed` | pane moved, Undo | Centre | news | timed, 8 s | window | no | paneDrag.tsx:797 |
| `chat-did-not-start` | chat did not start at launch | Centre | trouble | until retried or forgotten | window | decide | StandingNotices.tsx:474 |
| `away-summary` | back after a time away | Centre | news | until dismissed | window | no | AwaySummary.tsx:100 |
| `report-draft` | chat drafted a report | Centre | attention; trouble if refused | until sent or dismissed | core | decide | ReportDraftNotices.tsx:272 |
| `alert` | core alerts (front door, reinit, nested plane, plane root, charter), left messages, this machine's theme, layout, text, dismissed files | Centre; `alert:reinit` also on the workspace's chip card | trouble when severity is bad, else news | goes when mended | most: none; layout and plain machine rows: this launch; theme-folder offer: machine | decide | InboxAlerts.tsx:366, 491, 495, 575, 648, 712, 729, 739, 758, 762, 768; ChipNotices.tsx:518 |
| `arrived-files` | runnable files appeared in a chat's folders | Centre, listed first | as `alert` | until Put away | core (Put away) | decide | InboxAlerts.tsx:407 |
| `alerts-elsewhere` | another open project has alerts | Centre | trouble if any is bad, else news | goes when mended there | none (link) | no | InboxAlerts.tsx:90 |
| `alerts-unread` | alerts could not be read | Centre | trouble | next read | none (Read again) | no | InboxAlerts.tsx:215 |
| `alerts-stopped` | purlis stopped looking here | Centre | trouble | next read | none (Read again) | no | InboxAlerts.tsx:225 |
| `save-request-red` | a save's request failed its checks | Centre + Saving view, both at once | trouble | goes when merged | none | decide | SavingMerge.tsx:186 |
| `save-request-cannot-merge` | it cannot merge as it stands | Saving view (same component as above, so Centre if the core sends it) | trouble | until changed | none (link) | decide | SavingMerge.tsx:201 |
| `save-request-waits` | it waits with no known end | Saving view (same) | news | goes when merged | none | no | SavingMerge.tsx:208 |
| `save-request-sign-in` | no sign-in to look at it | Saving view (same) | news | goes on sign-in | none | decide | SavingMerge.tsx:217 |

### Notices centre: the window's own lines

None of these colours the Notices icon's dot, and none raises its New pip (finding 2).

| family | trigger | where drawn | tone | stands / ends by itself | dismissed | action | file:line |
|---|---|---|---|---|---|---|---|
| `slow-start` | launch over the limit | Centre (window) | trouble | until dismissed | window | no | App.tsx:3943 |
| `session-bus` | launched without the session bus | Centre (window) | trouble | the run; returns when the bus answers | window | decide | SessionBusNotice.tsx:64 |
| `engine-download` | browser engine downloading | Centre (window) | news | goes when done | none (Cancel) | no | EngineDownloadNotice.tsx:70 |
| `engine-sandbox` | browsers cannot start here | Centre (window) | trouble | until fixed | window | decide | EngineSandboxNotice.tsx:85 |
| `pool-mints-without-asking` | cluster pool stopped asking | Centre (window) | news | until dismissed | core | no | PoolMintingNotice.tsx:46 |
| `pool-sign-in-again` | profiles must sign in on a pool's new runner | Centre (window) | attention | goes when signed in | none (link) | yes (chats on that sign-in stop) | PoolSignInAgainNotice.tsx:63 |
| `phone-new-key` | paired phone's new key waits | Centre (window) | attention | goes when pressed, or its wait ends | none (link) | yes (that phone waits) | PhoneNewKeyNotice.tsx:58 |
| `pool-pin-changed` | pool's machine shows another identity | Centre (window) | trouble | goes when its pin holds, or the pool is removed | none | yes (no runner starts there) | PoolPinChangedNotice.tsx:80 |
| `pool-forgotten` | that pool was removed | Centre (window) | news | until dismissed | window | no | PoolPinChangedNotice.tsx:101 |
| `session-host-failing` | session host stopped three times in five minutes | Centre (window) | trouble | goes when it runs | none (Try again) | yes (no chat starts) | HostFailingNotice.tsx:62 |
| `session-host-not-in-the-background` | system will not start it at login | Centre (window) | news | the launch | window | decide | HostFailingNotice.tsx:132 |
| `session-host-another-build` | window and host versions differ | Centre (window) | news | goes when they match | window | no | HostFailingNotice.tsx:193 |
| `vaults-waiting` | vaults still to move | Centre (window) | news; trouble if it failed | goes when moved | window | decide | VaultsWaitingNotice.tsx:102 |
| `project-gone` | remembered project missing | Centre (window), or the opener | news; trouble if refused | goes when located or forgotten | kept, by path | decide | GoneProjectNotice.tsx:129 |
| `forge-sign-in-ended` | forge ended a sign-in | Centre (window); Settings › Accounts lists it signed out | trouble | goes on sign-in | window | decide (forge access stops) | ForgeSignInEnded.tsx:152 |
| `forge-sign-in-pin-changed` / `-renewal-failing` / `-everyday-holds-workflow` / `-scopes-unknown` / `-second-sign-in-refused` | sign-in is not renewing, or cannot be used by chats | Centre (window) | trouble | goes on sign-in | window; `everyday-holds-workflow` is read from the accounts too, so Dismiss may not hide it | decide | ForgeSignInEnded.tsx:165 |
| `crash-reports-asked-again` | crashed, reports off | Centre (window) | news | once | core | no | ReportCrashNotice.tsx:27 |
| `not-restored` | entry not taken back at launch | Centre (window) | news | until dismissed | window | no | App.tsx:4033 |
| `not-remembered` | recent entry dropped | Opener page | news | until dismissed | window | no | Welcome.tsx:538 |
| `no-machine-store` | machine cannot remember projects | Opener page | news | the run | window | no | Welcome.tsx:578 |

### Results, Asks and Updates

| family | trigger | where drawn | tone | stands / ends by itself | dismissed | action | file:line |
|---|---|---|---|---|---|---|---|
| `result` | what an action answered | Centre › Results + the workspace chip's or status bar's dot and card; Settings' head while Settings covers; the opener page with no project | trouble when refused, else news | kept in memory until dropped | window; clears card and Results | no | ActionResultNotice.tsx:171 (from App.tsx:3871, 4186; ChipNotices.tsx:490; ActionResultNotice.tsx:227) |
| `answer-said` | an answer has more to say | Asks | news | until dismissed | window | no | Inbox.tsx:930 |
| `held-act-ended` | a held forge act ended | Asks | trouble | until dismissed | window | no | HeldActAsks.tsx:303 |
| `ask-ignored` / `asks-snoozed` | Undo of Ignore or Snooze all | Asks | news | timed, 8 s | timed only | no | dismissHold.tsx:156 (Inbox.tsx:876, AsksSnooze.tsx:130) |
| `lines-dismissed` | Undo of a Dismiss | Notices and Updates | news | timed, 8 s | timed only | no | dismissHold.tsx:156 (Inbox.tsx:878) |
| `asks-snooze-trouble` | Snooze all failed | Asks | trouble | until dismissed | window | no | AsksSnooze.tsx:125 |
| `quiet-summary` | a Quiet ended | Asks, top | news | goes when all is seen | window | no | QuietSummary.tsx:96 |
| `chat-quiet` | chat cannot say it waits | Asks; faint hand; not in the status count | news | goes when it reports | none (link) | decide | InboxElsewhere.tsx:118 |
| `sandbox-browser-sites` | project's browser sites changed | Updates › Project | news | once | none; Got it tells the core | no | ProjectBrowserSitesNotice.tsx:48 |
| `sandbox-presets` | project's Internet access changed | Updates › Project | news | once | core | no | ProjectPresetsNotice.tsx:46 |
| `dispatch-grants` | teammate's dispatch grants arrived; the same family names a refusal in Settings | Updates › Project; Settings › Dispatch | news; trouble in Settings | until answered | window | decide | ProjectDispatchNotice.tsx:148, settings/DispatchGrants.tsx:1561 |
| `dispatch-grants-answered` | result of that | Updates › Project | news | until dismissed | window | no | ProjectDispatchNotice.tsx:171 |
| `dispatch-grants-gone` | project took grants away | Updates › Project | news | once | core | no | ProjectDispatchNotice.tsx:181 |
| `dispatch-grants-unread` | git history unreadable | Updates › Project | news | next read | none (link) | no | ProjectDispatchNotice.tsx:196 |

### Settings pages only

| family | trigger | where drawn | tone | stands / ends by itself | dismissed | action | file:line |
|---|---|---|---|---|---|---|---|
| `settings-workspace-gone` / `settings-no-workspace` | shown workspace removed, or none exists | Settings' head | news | until the level changes | window | no | App.tsx:4175 (causes at 2134, 2164) |
| `pools.read` | pools could not be read | Settings › Pools | trouble | next read | none | no | settings/pools.tsx:1909 |
| `project-not-held` | runner does not hold this project | Settings › Pools | trouble | asked again at the next start | window | yes (no chat starts there) | settings/pools.tsx:1765 |
| `pool-image-changed` | runner changed | Settings › Pools | news | until dismissed | window | no | settings/pools.tsx:855 |
| `pool-image-not-changed` | change refused | Settings › Pools | trouble | until dismissed | window | decide | settings/pools.tsx:874 |
| `pool-signed-out` | profiles signed out on a pool | Settings › Pools; count on the Profiles tab | attention | goes when signed in | none | decide (chats on them do not start) | settings/pools.tsx:951 |
| `pool-holds-work` | older runner holds work | Settings › Pools (same fact as `devices-kept-runner`) | attention | goes when released | none | decide | settings/pools.tsx:1079 |
| `pool-answer-not-kept` | answer not saved | Settings › Pools | trouble | until dismissed | window | no | settings/pools.tsx:1164 |
| `pool-newer-runner` | newer runner image | Settings › Pools | news; trouble if refused | goes when updated | none; window once refused | decide | settings/pools.tsx:1353 |
| `pool-key-changed` | pool's runner key changed | Settings › Pools; `runner-key-changed` in the Centre for a project using it | trouble | goes when removed | none | yes (no link) | settings/pools.tsx:1395 |
| `pool-unreachable` | Remove found no answer | Settings › Pools | trouble | until dismissed | window | decide | settings/pools.tsx:1434 |
| `pool-runner-removed` | runner removed outside | Settings › Pools; `runner-gone` in the Centre for a project using it | trouble | goes when made again | none | yes (no chat starts there) | settings/pools.tsx:1484 |
| `pool-runner-elsewhere` | no runner on this engine | Settings › Pools | trouble | goes when made again | none | yes (no chat starts there) | settings/pools.tsx:1508 |
| `pool-context-refused` | cluster change refused | Settings › Pools | trouble | until dismissed | window | no | settings/PoolKept.tsx:289 |
| `pool-connection-unread` | connection unreadable | Settings › Pools | trouble | next read | none | no | settings/PoolKept.tsx:382 |
| `pool-connection-refused` | connection change refused | Settings › Pools | trouble | until dismissed | window | no | settings/PoolKept.tsx:583 |
| `pool-limit-waits` | new limit waits for a new runner | Settings › Pools | attention | goes when replaced | none | decide | settings/PoolLimits.tsx:99 |
| `pool-replace-failed` | replacement failed | Settings › Pools | trouble | until dismissed | window | decide | settings/PoolLimits.tsx:113 |
| `pool-code-file-newer` | newer version wrote the code settings | Settings › Pools | news | until dismissed | window | no | settings/PoolLimits.tsx:239 |
| `pool-code-file-unreadable` | code settings unreadable; defaults used | Settings › Pools | trouble | until reset | none | decide | settings/PoolLimits.tsx:247 |
| `pool-code-reset-failed` | reset failed | Settings › Pools | trouble | until dismissed | window | no | settings/PoolLimits.tsx:261 |
| `pool-older-runner-not-removed` | older runner stayed | Settings › Pools | trouble | until dismissed | window | no | settings/OlderRunners.tsx:151 |
| `host-forge-not-revoked` | machine may still hold a forge token | Settings › Pools | trouble | until dismissed | window | decide | settings/HostForge.tsx:194 |
| `pool-forget-logins` | saying others sign in forgets logins | Settings › Pools, pool setup | attention | until answered | window (undoes the choice) | decide | poolsetup/WhoCanSignIn.tsx:118 |
| `pool-setup.read` / `pool-setup.where` / `pool-setup.pool` / `pool-setup.left` | pool setup: unreadable, step refused, pool not made, started over elsewhere | Settings › Pools, pool setup | trouble; `left` news | until dismissed or read again | window; `read` none | decide; `left` no | PoolSetup.tsx:577, 680; poolsetup/PoolStep.tsx:319, 711; poolsetup/SetupLeftNotice.tsx:31 |
| `dispatch-standing-unread` | standing grants unreadable | Settings › Dispatch | trouble | next read | none | no | settings/DispatchGrants.tsx:1331 |
| `dispatch-project-not-checked` | grants not yet checked | Settings › Dispatch | news | next dispatch | none | no | settings/DispatchGrants.tsx:1343 |
| `dispatch-project-unread` | git history unreadable; grants do not count | Settings › Dispatch (Updates › Project says `dispatch-grants-unread`) | trouble | next read | none | no | settings/DispatchGrants.tsx:1357 |
| `dispatch-nevers-unread` | never list unreadable | Settings › Dispatch (Centre says `nevers-new-key` or `nevers-unvouched` for some causes) | trouble | next read | none | no | settings/DispatchGrants.tsx:1371 |
| `dispatch-seals-unread` | seals unreadable | Settings › Dispatch | trouble | next read | none | no | settings/DispatchGrants.tsx:1383 |
| `dispatch-done` | a change was made | Settings › Dispatch | news | until dismissed | window | no | settings/DispatchGrants.tsx:1551 |
| `dispatch-limits` | a limit was refused | Settings › Dispatch | trouble | until dismissed | window | no | settings/dispatch.tsx:319 |
| `lock-press-refused` | repo lock press refused | Settings › Repo locks | trouble | until dismissed | window | no | settings/lockRows.tsx:312 |
| `allowed` | allowed-list change refused | Settings › Allowed list | trouble | until dismissed | window | no | settings/GrantedList.tsx:114 |
| `grantable-dropped` / `grantable-holds` | a grantable folder left the list, or holds loaded code | Settings › Allowed list | trouble | until dismissed | window | no | settings/GrantedList.tsx:329, 347 |
| `network` / `network-allowed` / `port-allowed` | network change refused, or saved | Settings › Allowed list; the chat's network tab | trouble; news for the last two | until dismissed | window | no | settings/NetworkLists.tsx:61, 220, 369 |

### Other view pages, tabs and side panels only

| family | trigger | where drawn | tone | stands / ends by itself | dismissed | action | file:line |
|---|---|---|---|---|---|---|---|
| `devices-not-read` | devices unreadable | Devices tab | trouble | next read | none | no | DevicesView.tsx:296 |
| `devices-pool-removed` | pool removal unfinished | Devices tab | trouble | until dismissed | window | decide | DevicesView.tsx:361 |
| `devices-held-runner` / `devices-held-runner-not-done` | runner holds conversations not carried over; or bringing them back failed | Devices tab | attention; trouble | goes when done; until dismissed | none; window | decide | HeldRunnerNotice.tsx:64, 89 |
| `devices-kept-runner` / `devices-kept-runner-not-gone` | older runner kept with work; or not let go | Devices tab | attention; trouble | goes when let go; until dismissed | none; window | decide | KeptRunnerNotice.tsx:67, 87 |
| `saving-update-left` | update from the remote left something undone | Saving view | news or trouble | until dismissed | window | decide | SavingUpdate.tsx:121, 129, 136, 142 |
| `saving-resolving` | save stopped on a conflict | Saving view | trouble | until settled | none | yes (saves stop) | SavingResolve.tsx:153, 178 |
| `saving-resolve-offered` | Resolve offered | Saving view | trouble | until settled | none | decide | SavingResolve.tsx:205 |
| `saving-remote-changed` / `saving-remote-not-saved` | remote changed, or never confirmed; automatic saves do not push | Saving view | trouble | until answered | none | yes (pushes stop) | RemoteQuestion.tsx:37, 55 |
| `saving-no-forge` | save mode has no forge | Saving view | news | until changed | none (link) | decide | SavingView.tsx:343 |
| `save-blocked-secret` | save held for a line that looks like a credential | Saving view | trouble | until saved | none | yes (the save is held) | SaveBlockedBySecret.tsx:64 |
| `workspace-read` / `repo-refused` / `branches-read` | files, a repo or branches unreadable | Explorer, Repos | trouble | next read | none | no | Explorer.tsx:2043 (from 1155, 1689, 1790, 1851) |
| `set-aside` | folder set aside by a removal | Explorer | attention | goes when the folder is deleted | window | decide | SetAsideLines.tsx:67 |
| `all-chats-trouble` | an action on All chats failed | All chats | trouble | until dismissed | window | no | AllChats.tsx:214 |
| `vaults-unread` | vaults unreadable | Vaults panel | trouble | next read | none | no | Vaults.tsx:59 |
| `vault-token-left` | old token not removed from the keychain | Vault tab | trouble | until removed | none (fixes) | decide | VaultVariables.tsx:247 |
| `activity-unread` / `question-trail-unread` | activity or questions unreadable | Activity tab | trouble | next read | none | no | ActivityTab.tsx:352, QuestionTrail.tsx:111 |
| `dispatches-unread` | dispatches unreadable | Dispatches tab | trouble | next read | none | no | DispatchesTab.tsx:221 |
| `dispatch-worktree-kept` / `dispatch-merged` | branch folder not discarded; merge result | Dispatches tab | trouble; news | until dismissed | window | no | DispatchesTab.tsx:495, 505 |
| `task-changes-unread` / `task-changes-told` | changes unreadable; merge result | Changes tab of a task | trouble; news | next read; until dismissed | none; window | no | TaskChangesTab.tsx:141, 181 |
| `first-task-unread` | first task page unreadable | First task tab | trouble | next read | none | no | FirstTaskTab.tsx:306 |
| `session-record-unread` | record unreadable | Session record tab | trouble | next read | none | no | SessionRecordTab.tsx:88 |
| `work-item-save-refused` | work item not saved | Work item pane | trouble | until dismissed | window | no | WorkItemPane.tsx:270 |
| `artifact-regenerate-failed` / `artifact-repin-refused` / `artifact-unpin-refused` | artifact action refused | Artifact tab | trouble | until dismissed | window | no | ArtifactRegenerate.tsx:121, ArtifactTab.tsx:400 |
| `agent-identity-one-login` / `agent-identity-removed` / `agent-identity-action` / `agent-identity-not-read` | old identity page: replaced, removed, failed, unreadable | Agent identity tab | news, news, trouble, trouble | page's life | none, window, window, none | no | AgentIdentityTab.tsx:201, 125, 134, 217, 228 |
| `gitlab-access-one-login` / `gitlab-access-removed` / `gitlab-access-action` / `gitlab-access-not-read` | the same for GitLab | GitLab access tab | news, news, trouble, trouble | page's life | none, window, window, none | no | GitLabAccessTab.tsx:129, 144, 150, 161 |
| `persona-mark` | icon or colour refused | Persona tab | trouble | until dismissed | window | no | PersonaMarkPicker.tsx:96 |
| `persona-profile-missing` / `persona-profile-made` | named profile missing here; made | Persona tab | news | goes when made; until dismissed | none; window | decide; no | PersonaProfileMissing.tsx:95, 71 |
| `browser-proof-refused` | proof not attached | Browser timeline | trouble | until dismissed | window | no | BrowserProof.tsx:100 |
| `check-reporter-fault` | extension's check failed to report | Piece diff tab | trouble | until dismissed | window | no | editor/CheckResults.tsx:149 |
| `discard-trouble` / `human-edit-untold` | discard failed; chat not told of an edit | Piece diff tab | trouble; attention | until dismissed | window | no | editor/PieceDiff.tsx:324, 333 |
| `phone-mark` / `phone-mark-late` | mark not made, or late | Phone page, not this window | trouble; news | until dismissed | window | no | phone/Inbox.tsx:186, 298 |
| `specimen-notice` | theme sample | Hidden theme specimen, never a real event | trouble | n/a | none | no | specimen/Specimen.tsx:277 |

#### Skill studio and Skills view

| family | trigger | where drawn | tone | stands / ends by itself | dismissed | action | file:line |
|---|---|---|---|---|---|---|---|
| `skill-change` | skill changed, with Undo; or refused | Skill studio, Skills view | news or trouble | until dismissed | window | no | SkillStudioTab.tsx:1361, SkillsView.tsx:538 |
| `skill-need` | item in Needs you | Skill studio | attention | until fixed | none | decide | SkillStudioNeedsYou.tsx:142 |
| `skill-review` | change waits for review | Skill page | attention | until reviewed | none | decide | SkillPage.tsx:834 |
| `skill-banner` | why a skill is not plainly on | Skill page | news or attention | while true | window, or none where it has a fix | decide | SkillPage.tsx:1046, 1050 |
| `draft-out-of-date` | project's copy changed since the draft | Draft page | attention | until redrafted | none | decide | SkillStudioDrafts.tsx:282 |
| `studio-chat` | chat is drafting or grading | Skill studio | news | goes when it ends | none (Open chat) | no | studioChats.tsx:329 |
| `skill-studio-switch-refused` | harness switch refused | Skill studio | trouble | until dismissed | window | no | SkillStudioHarnesses.tsx:386 |
| `persona-skill-add` | skill not added to a persona | Skill studio | trouble | until dismissed | window | no | personaSkills.tsx:98 |
| `skill-updates` | installed skills have newer versions | Sources | attention | until reviewed | none | decide | SkillSources.tsx:672 |
| `skill-source-unconfirmed` | source not confirmed on this machine | Sources | attention | until confirmed | none | decide | SkillSources.tsx:696, 1194 |
| `skill-policy-unread` / `skill-policy-applies` | source controls unreadable, or in force | Sources | attention; news | while true | none (link) | no | skillPolicy.tsx:173, 177 |
| `skill-publish-opened` | publish request opened | Publish page | news | until left | window | no | SkillPublish.tsx:98 |
| `skill-publish-cannot-push` / `-through-a-fork` / `-refused` / `-local` / `-stopped` | publish cannot go on as it stands | Publish page | trouble; fork attention | until reviewed again | none | decide | SkillPublish.tsx:171, 188, 203, 221, 286 |
| `skill-grade` / `router-grade` | grade refused | Grade pages | trouble | until dismissed | window | no | SkillGrade.tsx:489, SkillGrades.tsx:569, RouterGrade.tsx:321 |
| `skill-grade-plan-changed` / `router-grade-plan-changed` | plan changed while open | Grade plan | attention | until shown | none | decide (Start waits on it) | SkillGrade.tsx:817 (from SkillGrade.tsx:478, RouterGrade.tsx:310) |
| `skill-grade-running` / `router-grade-running` | a grade is running | Grade pages | news | goes when it ends | none | no | SkillGrade.tsx:499, SkillGrades.tsx:579, RouterGrade.tsx:337 |
| `skill-grade-stop` / `router-grade-stop` | Stop refused | Running grade | trouble | until dismissed | window | no | SkillGrade.tsx:1156 |
| `skill-grade-not-listening` / `router-grade-not-listening` | page cannot follow it | Running grade | trouble | next try | none | no | SkillGrade.tsx:1166 |
| `skill-grade-ended` / `router-grade-ended` | it ended | Running grade | by its end | page's life | none | no | SkillGrade.tsx:1187 |
| `skill-grade-end` / `router-grade-end` | how it ended | Scorecard | by its end | page's life | window, or none with a fix | no | GradeScorecard.tsx:329, 336; RouterGrade.tsx:593 |
| `skill-grade-resume` | Resume refused | Scorecard | trouble | until dismissed | window | no | GradeResume.tsx:129 |
| `skill-grades-running` / `skill-grades-start` / `skill-grades-stop` / `skill-grades-not-listening` / `skill-grades-stopped-short` | set of grades: running, refused, stop refused, not followed, stopped short | Skill studio, Grade a set | news, trouble, trouble, trouble, attention | page's life | none, window, window, none, none | no; the last decide | SkillLibraryGrade.tsx:256, 271, 566, 576, 605 |

## Appendix B. Every ask (39), and everything outside the window

Lines are in `S/asking.rs` unless named. "Stops nothing" asks: `sandbox-write`, `sandbox-local`, `old-harness-plugins`, `pool-setup`, `vault`, `let-chat-push`, `trust-clone`, `trust-clones`.

### Outside the window

| Surface | Trigger | Says | Held back when | Goes when | Click | Where |
|---|---|---|---|---|---|---|
| Notification: one chat asks | any ask kind, 150 ms after it settles | title: the chat's chain (max 60 chars); body "project: kind, and N more"; one fixed sentence per kind, never the ask's words | Quiet; looking at it; snoozed | removed once all that chat's asks are answered; updated in place | app forward, that chat's row in Asks | S/asknotify.rs:899, kinds :1138, removal :798 |
| Notification: several chats | 3 or more chats within 5 s | "3 chats need you" / "3 chats in 2 projects need you"; names up to 3 | same | replaces the single ones | first chat still waiting | :924, :393, :106 |
| Notification: after Quiet, chats wait | Quiet ends | "While you were quiet: 1 chat needs you, 2 finished, 1 failed" | not away from every window | as above | as above | :877, :1002 |
| Notification: after Quiet, finishes only | Quiet ends | finishes | same | never removed | Updates | :1029 |
| Notification: task failed | a task the PERSON asked for fails | "project: Failed: first line of report" | Quiet (told after); setting off | never removed or replaced | its Updates line | :597, :1071 |
| Notification: long finish | person's task worked over 5 min (setting) and person away | "project: Finished after N minutes" | Quiet; not away; setting off | never removed or replaced | its Updates line | :597, :267 |
| Sound: ask about to expire | last 15 s of an expiring ask, once per ask | the chat's notice shown again with the system sound | OFF by default; Quiet; looking | n/a | as its notice | :642, :273, :280 |
| Notification: app update | EVERY check that finds an offer: 60 s after start, every 6 h, each manual check or channel change | "purlis X is available" | nothing: not Quiet, not focus, no setting | never removed or replaced by purlis | app forward only | S/updates.rs:303 (called :149); C/updates.rs:360,368 |
| Dock bounce / taskbar flash | a `purlis` command's confirmation is asked | informational request on each visible window, beside its ask and notification | nothing | system | n/a | S/poolsignin_confirm.rs:327 |
| Dock badge | asks of every open project | a number, none at 0 | not by Quiet | asks answered | n/a | U/dockBadge.ts:24, U/App.tsx:3390 |
| Tray icon | always | static icon, no count; tooltip and menu text change when purlis runs in the background | n/a | n/a | menu | S/lifecycle.rs:500, :240 |
| Native dialog | quit with no tray | Stop purlis / Keep open | no | a press | n/a | S/lifecycle.rs:307 |
| Native dialog | an older app is running | error, then exit | no | a press | n/a | S/lib.rs:4473 |
| Phone | n/a | no push. While open, its Inbox lists asks, then stuck or failed chats, then unseen finished work | n/a | n/a | row | U/phone/Inbox.tsx, ios/web/Inbox.tsx |
| Banner inside a browsed page | none found | n/a | n/a | n/a | n/a | n/a |

- **Quiet** = quiet hours, Quiet now, or typing in a chat (30 s after the last key, :1233). **Looking** = window visible, focused, project in front, and the chat on screen or that project's Asks open (~:1930).
- An ask's notification cannot be turned off; the task-failed and long-finish ones can (`Sources` :229).
- A macOS build that is no bundle, and Windows, cannot replace or remove notifications (:978).
- In the window, the ✋ bounces on arrival, then reminds after 5, 10, 20, 40, 60 min and every 60 after (Often: every 5; can be off). Held in Quiet, with reduced motion, or with the window or project behind (U/handBounce.ts, U/useHandBounce.ts).

**Complete because**: `git grep -nE 'request_user_attention|requestUserAttention|set_badge|setBadge|set_overlay|TrayIcon|tauri_plugin_notification|\.notification\(\)|NSSound|play_sound|UNMutable|new Audio|AudioContext|osascript|notify-send|set_dock|setProgressBar|MessageDialog|rfd::'` and `apns|web.?push|push_?notif|UNUserNotification` over app/src-tauri, crates, app/src, ios. Only asknotify and updates send.

### Asks

Every kind notifies and counts on the ✋ and Dock, except snoozed ones, clone/push asks no chat waits on (moved to that chat's finish row, S/asking.rs:2759), and chats kept from the window. All leave when their source stops waiting. "None" = waits until answered. Lines are in S/asking.rs unless named.

| Kind | Trigger | What is stopped | Expires | Leaves by | Line |
|---|---|---|---|---|---|
| permission | harness permission hook | the tool call | ~58 s, shown; then the harness's own prompt, still answerable; held longer in Quiet | allow/deny in Asks, phone or pane | :1175 |
| terminal | prompt in the harness's own terminal | the turn | none | only in the pane | :2138 |
| question | turn ended on the person | the chat | none | reply, Ignore, chat ends | :2181 |
| task-question | a task's question reached the person (passed on, 100 s with no reply, asker gone) | the task | none | the form, or the task closes | :2212 |
| dispatch | dispatch to another persona, no grant | the task's start | none | allow at a level, keep blocked | :1633 |
| pass-on | tasks' sandbox question | tasks' start, 10 min, then they start sandboxed | question stays | an answer | :2467 |
| sandbox-host | sandbox refused a host | nothing, or a held connection | held one: 60 s, shown (15 min in Quiet), then stays as a plain ask | allow, keep blocked, chat ends | :1687 |
| sandbox-write | a refused write | nothing: already refused | none | allow, keep blocked | :1798 |
| sandbox-local | a refused local resource | nothing: already refused | none | allow, keep blocked | :1905, :1964, :2052 |
| sandbox-expects | a project states what its sandbox expects | see file | none | an answer | S/asking/consents.rs:126 |
| persona-allow | a persona's requested allowances, one per persona | see file | none | an answer, or Not now while the project is open | consents.rs:394 |
| workspace-removal | chat asks to remove a workspace | the chat | none | press | :2267 |
| proposed-change | chat proposes a change | the chat | none | press | :4140 |
| runner-write | write from a runner | the chat | none | press | :4387 |
| runner-dispatch | dispatch from a runner | the chat | none | approve at a level, refuse | :4282 |
| pool-move | move to a pool | the chat | none | press | :4282 (:4323) |
| sign-in | a profile or pool is signed out | chats on it cannot start | none | sign in, Dismiss | :4437, :4508 |
| sandbox-only | a profile can only start sandboxed | its start | none | press, Dismiss | :4601 |
| old-harness-plugins | old config keys found | nothing | none | Remove, Dismiss | :4660 |
| signing | forge refused unsigned commits; one ask for all | those pushes | none | set up, retry, Dismiss | :4704 |
| pool-setup | a cluster is ready | nothing | none | Open, Dismiss | :4826 |
| browser | chat's first browser call | the call | none | an answer | :2805 |
| browser-needs-you | the browser needs a person | the browsing | none | Take over then Done; browser ends | :2929 |
| browser-site | a new site | the visit | none | an answer | :3988 |
| browser-login | chat wants a vault login on a site | the login | 15 min, shown | an answer | :3104 |
| secret-fill | chat wants a secret filled | the fill | 15 min, shown | an answer | :3003 |
| secret | a command wants a secret | the command | 3/4 of the harness's timeout, shown (90 s; Codex 7.5 s), then still answerable | an answer | :3553; C/secrets/ask.rs |
| run-grant | a command wants a grant | the command | same | an answer | :3727 |
| vault | a command was refused a vault | nothing: already refused | none | an answer | :3465 |
| pool-login | pool login | the chat | none | an answer | :3241 |
| pool-tool | pool tool | the chat | none | an answer | :3335 |
| confirmation | a `purlis` command asks a yes | the command | 2 min, shown, then no | yes, no | consents.rs:137 |
| budget | chat reached its budget | the chat (paused) | none | Continue, Raise, Stop | S/asking/pauses.rs:73 |
| looping | chat repeats itself or a block | the chat (paused) | none | It's fine or Stop; for blocks: tell it to stop, let it try, Stop chat | pauses.rs:86 |
| merge-hold | a held merge | the merge | none | Merge, Don't merge, request done | :2341 |
| held-act | a held forge act | the act | 4 h, NOT shown | two presses, or Don't | :2420; heldact/holds.rs:28 |
| let-chat-push | push refused, branch has no record | nothing: already refused | 4 h, NOT shown | allow, keep blocked | :2574, :2628 |
| trust-clone | a clone not recorded | nothing: already refused | none | an answer | :2574, :2605 |
| trust-clones | one for all unrecorded clones | nothing | none | an answer | :2679 |

**Asks that stop nothing** (8): sandbox-write, sandbox-local, old-harness-plugins, pool-setup, vault, let-chat-push, trust-clone, trust-clones; also sandbox-host with no held connection. They ring, count and bounce like the ones that do.

**Complete because**: read from `enum AskSource` (S/asking.rs:772-893, 39 variants, same 39 in U/bindings.ts), the exhaustive match in `kind_said` (asknotify.rs:1138), and every `AskSource::` construction site. U/asksGroups.guard.test.ts fails on an ungrouped kind. Answer routes: `enum AnswerPath` (S/asking.rs:896, 34 variants).

## Appendix C. Every update (19)

Kept 24 h on this machine, at most 200 (C/inboxupdates.rs:37). All count under Mine on the bell while unread, except doctor. Leave by x, Dismiss all (Undo), or age. Live kinds also leave when their source ends. Lines are in U/inboxUpdates.ts unless named.

| Kind | Trigger | Tone | Needs action? | Live | OS notification | Line |
|---|---|---|---|---|---|---|
| task-done | a task finished | done | no | | only person's task, over 5 min, away | :188; S/waitends.rs:276 |
| task-failed | a task failed | failed | look | | only person's task | :188 |
| turn-finished | EVERY ended turn of a chat | done | no, unless it carries blocks or a clone/push answer | | no | U/finishRows.ts:118 |
| chat-failed | a chat's run failed | failed | look | | no | U/finishRows.ts:118 |
| report-sent | a report was sent | done | no (Undo for 10 s) | | no | :168 |
| resumed | a chat went on | report | no | | no | :215 |
| arrived | something arrived | report | look | | no | :241 |
| sandbox | a block that is no host ask | done | maybe | | no | :269 |
| refused-away | a dispatch refused while away | failed | yes, three answers | yes | no | :297 |
| browser-ask-ended | a browser ask ended | done | no | | no | :313 |
| smart-close | a smart close stopped | failed | Go, Dismiss | yes | no | :334 |
| report-undelivered | a report has nowhere to go | failed | maybe | yes | no | :359 |
| commit-refused | a commit was refused | failed | maybe | yes | no | :359 |
| root-update-refused | "Asks you to update the project" | done | yes | yes | no | :359 |
| stuck | a chat looks stuck | done | It's fine | yes | no | :579 |
| question-closed | a question closed with its task | done | no | | no | S/dispatched.rs:3200 |
| question-failed | a question could not be put | failed | look | | no | S/dispatched.rs:3183 |
| merge-to-check | a merge whose end is unknown | failed | check it | | no | S/mergeholds.rs:932 |
| doctor | "push ask lost" | n/a | n/a | | no | S/chatpush.rs:315: kept, never drawn (see D) |

- Under Project, never counted: 3 teammate Notices (hosts and browser sites changed; presets changed; a teammate's dispatch grant), each Review + Dismiss (U/FromTheProject.tsx). A baselined line is listed there too.
- `stuck` and `root-update-refused` ask for something but wear the plain "done" tone.
- U/Updates.tsx is NOT this list: it is the app updater's title-bar pill and the status line's pin item.

**Complete because**: `Kind` in C/inboxupdates.rs equals `UpdateKind` in S/inboxupdates.rs:31 and U/bindings.ts (19). Window-derived ones are gathered at U/PlaneView.tsx:11795-11808.

## Appendix D. Core events that lead to something drawn

| Event | Sent at | Read at |
|---|---|---|
| asks-changed | S/lib.rs:5524 | permissionAsks.ts:24, HeldActAsks.tsx:222, skillDraftAsks.ts:43 |
| asks-notified | asknotify.rs:1992 | askNotices.ts:81 |
| quiet-changed | asknotify.rs:1828 | quiet.ts:63 |
| dispatch-grant-needed | lib.rs:5369 | asks.ts:73, dispatchesHeld.ts:60 |
| dispatch-arrival | lib.rs:5383 | dispatchArrival.ts:146, settings/DispatchGrants.tsx:343 |
| dispatch-away-changed | lib.rs:5396 | dispatchAway.ts:43 |
| chat-sandbox-blocked | lib.rs:5594 | asks.ts:74, sandboxBlocks.ts:318 |
| chat-sandbox-refused-more | lib.rs:5633 | refusedMore.ts:37 |
| chat-vault-refused | lib.rs:5647 | asks.ts:76, vaultRefusals.ts:93 |
| pool-sign-in-confirm | poolsignin_confirm.rs:330,334 | asks.ts:230 |
| pool-setup-ready | poolsetuptab.rs:1204,1259 | asks.ts:232 |
| run-grants-moved | lib.rs:5660 | sandboxAsked.ts:68 |
| plane-changed | lib.rs:5914 | asks.ts:239, planeChanged.ts:411 |
| chat-events | lib.rs:5445 | chatEvents.ts:31 |
| inbox-update-kept | dispatched.rs:3239 | inboxUpdates.ts:505 |
| browser-ask-ended | lib.rs:5673 | PlaneView.tsx:7947 |
| handoff-arrived | lib.rs:5511 | PlaneView.tsx:2369 |
| smart-close | lib.rs:5822 | smartClose.ts:86, PlaneView.tsx:12058 |
| chat-stop | lib.rs:5835 | stopping.ts:59 |
| task-quiet | lib.rs:5875 | reads.ts:280 |
| chat-mcp-failed | lib.rs:5724 | reads.ts:268 |
| chat-input-refused | lib.rs:5737 | inputRefused.ts:50 |
| chat-hibernation-changed | hibernation.rs:1077, lib.rs:5750 | HibernatedNotice.tsx:149, chatState.ts:843 |
| chat-lost-with-the-host | lib.rs:5763 | PlaneView.tsx:1249 |
| chat-move | lib.rs:5616 | chatMoves.ts:154 |
| chat-project-settings-changed | lib.rs:5622 | PlaneView.tsx:7921 |
| chat-restored | lib.rs:5419 | PlaneView.tsx:8718 |
| chats-reconnecting | lib.rs:5776 | reconnecting.ts:34 |
| fresh-runners-kept | lib.rs:5796 | FreshRunnerKeptNotice.tsx:62 |
| queued-merges-unread | lib.rs:5863 | QueuedMergeUnreadNotice.tsx:42 |
| harness-by-hand | lib.rs:5533 | PlaneView.tsx:4411 |
| forge-sign-in-ended | forgeaccounts.rs:218 | ForgeSignInEnded.tsx:108 |
| forge-sign-in-trouble | forgeaccounts.rs:222, onelogin.rs:151 | ForgeSignInEnded.tsx:109, settings/accounts.tsx:124 |
| session-host-failing | lib.rs:5008 | HostFailingNotice.tsx:40 |
| session-host-not-in-the-background | lib.rs:5015 | HostFailingNotice.tsx:121 |
| session-host-another-build | lib.rs:5022 | HostFailingNotice.tsx:180 |
| engine-download | lib.rs:5091 | EngineDownloadNotice.tsx:46 |
| engine-sandbox-needed | lib.rs:5098 | EngineSandboxNotice.tsx:52 |
| pool-mints-without-asking | lib.rs:5105 | PoolMintingNotice.tsx:29 |
| pool-pin-changed | lib.rs:5113 | PoolPinChangedNotice.tsx:51, poolsetup/ConnectStep.tsx:108 |
| pool-sign-ins-wanted | lib.rs:5121 | PoolSignInAgainNotice.tsx:51 |
| phones-changed | lib.rs:5128 | PhoneNewKeyNotice.tsx:42 |
| pool-tried, pool-setup-started | lib.rs:5137; poolsetuptab.rs:1752 | pools.ts:211,213 |
| cluster-pool-added, tls-pool-added | clusterpools.rs:651,732; poolsetuptab.rs:1499,1814 | reads.ts:235,236 |
| sandbox-policy-changed | sandboxing.rs:4558 | reads.ts:234 |
| prerequisites-changed | prerequisites.rs:64 | PrerequisiteDialog.tsx:278, ProjectPolicyNotice.tsx:182, prerequisiteWaits.ts:72 |
| project-ready | lib.rs:5809 | App.tsx:2513, PlaneView.tsx:8693 |
| projects-not-held | lib.rs:6034 | notheld.ts:31 |
| restarts-owed | poolprofiles.rs:2707 | PlaneView.tsx:8709 |
| report-drafts-changed | reportdrafts.rs:30 (const) | ReportDraftNotices.tsx:120 |
| session-bus://answers | portal.rs:652 | SessionBusNotice.tsx:45 |
| vaults-to-move | vaultswaiting.rs:159 | VaultsWaitingNotice.tsx:46 |
| update://checked, installed, failed | updates.rs:151; :385; :154,388 | Updates.tsx:124, :137, :143 |
| kill-switch | killswitch.rs:592,608,624, lib.rs:4634 | KillSwitch.tsx:73 |
| artifact-approvals-changed | artifacts.rs:1551, artifacts/calls.rs:265 | ArtifactTab.tsx:295 |
| artifact-offers | artifacts/offers.rs:154,194 | ArtifactOffers.tsx:153 |
| artifact-pins-moved | artifacts.rs:1317, pinproposals.rs:441 | ArtifactGroup.tsx:302 |
| extension-heard | heard.rs:110 | extensionFacts.ts:57, PlaneView.tsx:5944 |
| typing-not-timed | typingtimed.rs:71 | typingTimes.ts:107 |
| quit-asked | lifecycle.rs:442 | App.tsx:2599 |
| skill-grade-after-edit | S/skillgrade/after_edit.rs:47 (const) | SkillGrades.tsx:407 |
| repos-model-changed | windows.rs:163 | reposViewFollow.ts:205 |

**Consumed by nothing**
- `repos-glance` (windows.rs:186), documented as feeding the Repos icon's dot and the workspace chip: app/src holds only its generated constant (uiRpc.ts:2990, bindings.ts:6984).
- The doctor-kind update "push ask lost" (chatpush.rs:315): the event arrives, but `listed()` (inboxUpdates.ts ~:395) drops every doctor line and no other reader was found.

Not attention (no alert): activity-line, artifact-key, artifact-link, branch-changed, browser-timeline-moved, chat-browsers-ended/-listed, chat-prompt-routing, editor-tab-opened, files-*, layout-changed, open-plane, projects-arrived, plane-closed, repo-skills-moved, router-grade, settings-asked(-here), skill-grade(s), theme-*, windows-changed.

**Complete because**: a script listed every `.emit(`, `.emit_to(`, `.emit_filter(` and `emit_for_plane(` in non-test Rust, resolved constants to names, and matched them to TS string literals and `listen(CONST)`. Unresolved sites were only pass-through helpers (sandboxing.rs:4589, tabwindows.rs:299, windows.rs:108,112). `tauri::Emitter::emit(&app, ...)` was searched separately.
