# One place and one signal for what needs the person

For [#10912](https://github.com/purlis/purlis/issues/10912), part of
[#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29 against `e19e37b86`.
**A proposal: a second session argues against it next.** Nothing is built before the maintainer has seen
the prototype ([#10907](https://github.com/purlis/purlis/issues/10907)).

## The card

Ask in order. The first yes decides.

| | Question | Kind | Where | Signal |
| --- | --- | --- | --- | --- |
| 1 | **Did I just press for it?** | A result | Where I pressed | None |
| 2 | **Is something held, or about to be lost, until I act?** A chat, a command, a save, or a place where chats start. Not if purlis will try again by itself, or if the work went on without me | **Needs you** | Asks | The hand |
| 3 | **Would I do something differently today for knowing it?** | **Worth knowing** | Updates if it is over, Notices if it is still so, the pane's bell if it is one chat's | A red dot, only if it went wrong |
| 4 | None of these | **Only a record** | Activity, Doctor, changelog | None |

**The signal is the hand (✋) in the title bar.** It is an outline when nothing needs you, and filled,
coloured and numbered when something does. It hops once when something new needs you, at most once in
five minutes, and never blinks. A press opens Asks.

**The maintainer's question, answered.** Each Settings page draws its own warnings, and nothing carries
them out. The Notices button shows no number by design, and the window's own lines never reach its dot.
The hand does hop today, but only for asks, and on the right bar, which Settings covers. **What was missing
is what reaches the signal, more than how it moves.**

## 1. Every source, sorted

All 321 names in the audit's lists are placed one by one in
[the list of sources](world-class-ui-one-signal-sources.md), checked by a script. In short:

| Source | Kind | Where |
| --- | --- | --- |
| Permissions, questions, grants, secrets, browser asks, budget, loop, held merge (31 of the 39 asks) | Needs you | Asks |
| The 8 asks that stop nothing: a refused write or local resource, a refused vault, an unrecorded clone (2), a push already refused, old plugins, a cluster that is ready | Worth knowing | The pane's bell, or Notices |
| Finished turn or task | Worth knowing | Updates, one line per chat. None if it ended on a question: that is the ask |
| Failed chat or task; Stuck? | Worth knowing, went wrong | Updates, dot |
| Task that did not start: waits for a grant / was refused while you were away | Needs you / worth knowing, went wrong | Asks / Updates, dot |
| Failed save | Needs you, once purlis stops trying | Asks, and the saving control |
| Session host will not run; a project's runner is gone or changed | Needs you | Asks |
| Ended forge sign-in | Needs you if an open project uses that forge; else worth knowing | Asks; else Notices |
| Sandbox: a held connection, or a project's or persona's missing Allow / already refused, changed or offered | Needs you / worth knowing | Asks / the pane's bell, or Notices |
| Harness: failed MCP server, missing skill, ended for memory | Worth knowing, went wrong | The pane's bell |
| Settings: `project-not-held`, `pool-runner-elsewhere` | Needs you, if an open project runs there; else worth knowing | Asks; else Notices |
| Settings: `pools.read`, `pool-code-file-unreadable`, `dispatch-seals-unread`; `pool-limit-waits` | Worth knowing; the first three went wrong | Notices |
| Settings: `pool-newer-runner` | Only a record | Its own row |
| App update | Worth knowing | Title bar, once it is ready |
| Disk almost full | Needs you | Asks |
| Push refused: commits must be signed / anything else | Needs you / worth knowing | Asks / the pane's bell |
| A refused pin or any refused press; Tile all, a deleted memory, with their Undo | A result | Where you pressed |

**Why a failed chat is not "needs you".** It is over: no answer makes it go on. It gets the dot, its red
shape and a notification. Chats also stops counting failed tasks as "needs you", so one queue has one
number.

**Words.** No new term. **Blocking ask** widens from "stops a chat or a command" to "holds a chat, a
command, a save or a place where chats start, or is about to lose work, until the person acts". A
persona's Allow made this move on 2026-11-12, for the same reason.

## 2. The one signal

**Which, and where.** The ✋ in the title bar, not the Asks icon. Settings covers the side bars and leaves
the title bar. The Asks icon becomes plain: no number, no movement.

**What it counts.** The rows Asks lists for the project in front, and those of this machine, which belong
to no project. The same request from three chats is one row and counts one. 1 to 9, then 9+. Every other
number of the queue comes from this one function: another project's number on the rail, "29 more" in Asks,
and the Dock.

**When it moves.** Today's hop: three small hops of the icon, then still.

- **When something starts to need you**, unless you are looking at that chat, and never within five
  minutes of the last hop. More arrivals change only the number.
- **As a reminder**, after 5, 10, 20, 40 and then every 60 minutes, as today (Off, Gently, Often).
- **It stops** at zero. Opening Asks or answering starts the wait again from five minutes.

**Does blinking help?** Once, and then it harms. Movement at the edge of the eye is seen, so the hop stays.
But with 30 waiting, a blinking icon never stops: it soon means only "purlis is running", and it pulls at
the eye of someone reading a terminal. WCAG 2.2.2 also asks for a way to stop anything that blinks for more
than five seconds. This is judgement, not a study. **What blinking is wanted for is to miss
nothing.** Four things give that: everything that needs you reaches the hand; it looks different for as
long as that is true; it hops again if ignored; and outside the window a notification says it.

| | |
| --- | --- |
| **Quiet** | It fills and counts, and does not move. The hand shows that Quiet is on. If typing held a hop back, one hop comes when typing has stopped, if it still waits. After scheduled Quiet, the summary in Asks says it |
| **Reduced motion** | Fill and number change at once. Nothing else |
| **Screen reader** | Its name is "5 need you, open Asks", with the true number. A new one is said once, politely: "writer needs you: permission". Several within five seconds are one sentence |

## 3. Three views, each with its own way to end

With all that needs an action in Asks, the three lists **empty in different ways**:

| View | Holds | A row leaves when |
| --- | --- | --- |
| **Asks** | What is held until you act | You act |
| **Updates** | What happened | You dismiss it, or after a day |
| **Notices** | What is still so about your setup | It is mended, or you dismiss it |

**Why not one list?** ADR 0119 left it because what waits was found by reading past what did not. **Why not
Updates with Notices?** Updates gets a line from every busy chat and clears itself. "This clone is off its
branch" would sink there, and Dismiss all would sweep it away. **Would change this:** Notices holding fewer
than three rows on most days. Then it becomes a group in Updates.

- **A press on the hand** opens Asks in the right side. In Settings, it puts Settings away first.
- **Asks opens on the narrowest scope that has a row**, not always on Chat, so a press on "9+" never shows
  an empty list.
- **Notices keeps its two doors:** the icon, and the status bar's item, where result cards open. Neither
  has a number.
- **Nothing arriving opens a view**, refusals and Undo lines included.

| Waiting | What you see | What you do |
| --- | --- | --- |
| **1** | The hand fills, says 1 and hops. If its pane is on screen, one line opens there | Answer in the pane, or press the hand: one row. |
| **5** | The first one hopped, the others changed the number. At rest on the hand: "3 here, 2 in docs-site" | Press the hand. Answering moves you to the next. "3 more in this project ›" |
| **30** | "9+", and a hop at most every five minutes. One notification: "12 chats need you" | Same requests are one row with Allow for all. First what runs out, then what holds the most, then the longest wait. Snooze all for the rest |

## 4. In a pane: one floating line

**The peek.** When a chat on screen starts to need you, a small raised line opens under the right end of
the pane's head: a mark, what is asked in one line, and one button. It floats over the
terminal, so the terminal never changes size.

- **What opens it:** only "needs you". Everything else waits behind the bell.
- **What does not:** a prompt or question the terminal itself shows. The head's hand is
  enough. It opens once the chat has written more, since the question may have scrolled away.
- **Size:** as wide as its words, at most 320 px, 8 px from the edges, 32 px high: two terminal rows and
  up to 41 columns of them.
- **Answer** opens it in place, with the same row as in Asks. You pressed for it, so
  it may cover more, but not the cursor's line if there is other room.

**How it stays off your line.**

| You are | Then |
| --- | --- |
| Typing | The cursor is normally at the bottom, the peek at the top. If the cursor is in the peek's rows or the one below, as in a new chat, the peek opens at the bottom right |
| Reading further up | Scrolled back, text selected, or the pointer in the top four rows: it stays folded, and only the bell takes the hand's colour |
| Reading the top right corner, with none of these signs | It covers that corner until you press × or Esc. **purlis cannot know where you look** |

It never takes the keyboard, and its Allow waits to settle, as today.

**How it goes.** Answered anywhere, it is gone in the next frame. × folds it into the bell, which stays
coloured while the chat waits. Only a new ask opens it again.

| Case | Answer |
| --- | --- |
| **Two at once** | One line: the first by Asks' order, then "1 more". Answered, the next takes its place. |
| **35 columns wide** (273 px) | 257 px: a mark, about 25 letters, the button. All the words after Answer |
| **140 px high** (about five rows) | No peek under ten rows. The bell becomes **Answer** in the head. A press opens the box as a popover of the window, which may reach past the pane |
| **Pane not on screen** | No peek. Its tab, or its row, has the hand |
| **The rest** | Behind the bell, in the same popover. The bell shows only while it holds something, coloured only if that needs you or went wrong |

This replaces the band, its fold and setting, and the waiting strip. What a pane says about an ended or
hibernated chat stays.

## 5. A warning on a page of Settings

- **Outside:** by the card. Two reach the hand, through Asks. Four are one line each in Notices. One stays
  home. A button opens Settings **at the row it is about**.
- **On the page:** no banner on top. It is said once, on its row, with its fix. If the whole list could not be
  read, it stands in the list's place.
- **In Settings' own list:** the page's name has one mark while a row in it needs you or went wrong. No
  number.

## 6. Outside the window

| | When | Not when |
| --- | --- | --- |
| **Notification** | Something needs you: one per chat, replaced in place; three or more at once are one. A failure of your own chat or task. A turn of over five minutes that ended while you were away. A new app version, once ([#10935](https://github.com/purlis/purlis/issues/10935)) | You are looking at it; Quiet; snoozed. Never for anything else |
| **Dock** | The number that needs you, in all projects, this machine's once | Nothing else. The bounce for a `purlis` command's question goes: it has a notification |
| **Sound** | Only an ask about to run out, off by default | As now |

## 7. Never shown

- Good and usual ends: saved, resumed, moved, restarted. The thing itself shows it.
- A second line for one event: "turn finished" beside its question, a sign-in line in every chat that
  needed it, "another project has alerts".
- "New" pips on icons, and the Notices icon's amber dot. Colour means needs you or went wrong.
- First-time tips, and purlis's own bookkeeping.

## 8. Workspaces, and the dot

**A workspace that waits gets no mark.** The hand's tooltip names
the workspaces, Asks names one on each row that is not in front, and a press goes there. The switcher
may show numbers. **Would change this:** people pressing the hand only to learn which
workspace.

**The dot on Updates** means something of yours ended badly or looks stuck, and you have not seen its row:
a failed chat; a failed task, unless the chat that asked for it still runs and reads the report; a report
not delivered; a commit, smart close or question that failed; a merge whose end is unknown; a dispatch
refused while you were away; Stuck?. Never a finish. **The dot on Notices** stands until each error in it
is mended or dismissed.

## The life of two events

**One permission ask,** from a chat whose pane is not on screen:

| Moment | Today | After |
| --- | --- | --- |
| It asks | Up to 22 places, about 17 marks in the window. The Asks icon hops | **Four:** the hand (hops), the chat's row, its tab, its row in Asks. Outside: one notification, the Dock |
| You go to its pane | Band, bell, head word, "Answer below" | Still four: the pane (head and peek) takes the tab's place |
| A second ask, a minute later | Every number changes, another hop | The hand says 2. The peek says "1 more" |
| About 58 s: the harness asks in its own terminal | Band line, strip, "Answer below" | The peek goes, as the terminal asks. The other three stay |
| You answer, anywhere | They clear | They clear together. Activity keeps the record |

**One failed save** (an automatic save the forge refuses):

| Moment | Today | After |
| --- | --- | --- |
| purlis will try again by itself | The saving control says the work is unsaved | The same. Nothing else |
| The save is blocked, and automatic saving pauses | Red control, amber dot on the rail, the Saving view, for some causes a line in Notices. No hand, no notification | **Two:** the hand hops, with a row in Asks: "Save is blocked", the reason, one button; and the saving control. Outside: one notification, the Dock |
| You press Save again, and it fails | Words in the Saving view | The reason beside the button. No hop |
| It works | The control says Saved | The same, and everything else goes |

## Results and Undo

Their place is #10903's. This fits it: a result, with its Undo for eight seconds, stands where you pressed.
Where there is no such place, as with Tile all from the palette, it is today's **result card** above
Notices in the status bar, kept off the cursor's line. A failed one stays until retried or dismissed.

## Earlier rulings this changes

**ADR 0119 holds**: three views, the person's own, nothing arriving changes the view.

| Ruling | Now | Why |
| --- | --- | --- |
| A sandbox block is an ask whatever it stops; a decision or fault that stops no chat is a Notice (ADR 0121, 2) | By the card: 8 asks leave, faults that hold something come in | Loudness followed the source |
| Notices: red or amber dot; bell with a number; New pips (ADR 0121, 3 and 10; ADR 0119, 2) | Red dot only; no number; no pips | #10899 |
| The Asks icon hops, and each new ask restarts the reminders; counts slide (2026-11-12) | The title bar's hand; five minutes apart; counts just change | Settings covers the bar; 30 agents never let it rest |
| Asks always opens on Chat (2026-11-12, 4) | On the narrowest scope with a row | An empty list under a "9+" |
| A policy that waits adds nothing to the hand (ADR 0130; 2026-11-26) | It counts one, in its project. Its dialog stays; the rail's own dot goes | One signal |
| Nothing draws over the terminal; asks stay full cards; one setting for all panes (#4754, #5215) | The peek | The maintainer's words, and a terminal that keeps its size |
| The waiting strip always stands (#4563) | Only when the question may have scrolled away | Said already |
| Refusals and Undo open Notices (D-1695-3) | They stand where you pressed | A view should not open itself |

## Strongest objections I see

| Objection | Answer | Would change my mind |
| --- | --- | --- |
| "Asks" is the wrong name for a failed save | purlis asks you to fix it; sign-ins are there already | People looking in Notices |
| More kinds make the hand louder | 8 asks go out, and a fault is one row for all the chats it holds | The hand standing above zero all day because of faults |
| A popup over a terminal covers something | Yes: two rows, top right | The maintainer closing it more than using it: then only the bell |
| My failed chat does need me | It has a dot and a notification | People finding failures late |

## What the prototype has to show

1. One, five and thirty waiting; the hand hopping by this rule, beside one that blinks.
2. An ask arriving while you type; while you read scrolled back; in a new chat with the cursor at the top.
3. Two asks in one pane; a pane 35 columns wide; one 140 px high.
4. An ask for a pane that is not on screen.
5. A failed save and a runner that is gone, seen from Settings, and the way to the row.
6. Tile all from the palette, with its Undo.
7. Quiet on, and reduced motion.

## What I could not check

- Nothing was run or drawn: pane sizes are worked out from a 7.8 x 17 px cell.
- What a terminal shows while purlis holds a permission, and whether full-screen programs keep
  the cursor where a person types.
- How many rows Notices would hold, and how often a fault would light the hand.
- System notifications, and WebKit.
