# One place and one signal for what needs the person

For [#10912](https://github.com/purlis/purlis/issues/10912), part of
[#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29 against `e19e37b86`.
**Second version**, after a separate session argued against the first. Nothing is built before the
maintainer has seen the prototype ([#10907](https://github.com/purlis/purlis/issues/10907)).

## The card

Ask in order. The first yes decides.

| | Question | Kind | Where | Signal |
| --- | --- | --- | --- | --- |
| 1 | **Did I just press for it?** | A result | Where I pressed | None |
| 2 | **Is something of mine stopped before it finished, or about to be lost, until I act?** A chat, a command, a save, or a place where chats start. Not if purlis tries again by itself, or the work went on without me | **Needs you** | Asks | The hand |
| 3 | **Would I do something differently today for knowing it?** | **Worth knowing** | Updates if it is about my chats' work, Notices if about my setup, the pane's bell if about one chat | A red dot, only if it went wrong |
| 4 | None of these | **Only a record** | Activity, Doctor, changelog | None |

**The signal is the hand (✋) in the title bar.** An outline when nothing needs you; filled, coloured and
numbered when something does. It hops when something new needs you, at most once for each thing, and it
never blinks. A press opens Asks.

**The maintainer's question, answered.** Each Settings page draws its own warnings, and nothing carries
them out. The Notices button shows no number by design. A hand does hop today, but only for asks, and on
the right bar, which Settings covers. **What was missing is what reaches the signal, more than how it
moves.**

## 1. Every source, sorted

All 321 names in the audit are placed in [the list of sources](world-class-ui-one-signal-sources.md),
checked by a script. In short:

| Source | Kind | Where |
| --- | --- | --- |
| Permissions, questions, grants, secrets, browser asks, budget, loop, held merge (31 of the 39 asks) | Needs you | Asks |
| **A chat of yours that stopped unfinished:** failed, did not start, lost with its session host, ended for memory | Needs you | Asks: Go on, or Dismiss |
| A refused write, local resource, vault, push or unrecorded clone | Needs you if the turn ended on it; else worth knowing, went wrong | Asks; else the pane's bell |
| Old plugins found; a cluster that is ready | Worth knowing | Notices |
| Finished turn or task | Worth knowing | Updates, one line per chat; none if it ended on a question |
| Failed task | Worth knowing while the chat that asked runs and reads the report; else needs you | Updates; else Asks |
| Stuck? | Worth knowing, went wrong: purlis only guesses | Updates, dot |
| Task that did not start: waits for a grant / refused while you were away | Needs you / worth knowing, went wrong | Asks / Updates, dot |
| Failed save | Needs you, once purlis stops trying | Asks, and the saving control |
| Session host will not run; a project's runner is gone or changed; disk almost full | Needs you | Asks |
| Ended forge sign-in | Needs you if an open project uses that forge | Asks; else Notices |
| Sandbox: a held connection, a project's or persona's missing Allow / changed or offered | Needs you / worth knowing | Asks / the pane's bell, or Notices |
| Harness: failed MCP server, missing skill | Worth knowing, went wrong | The pane's bell |
| Settings: `project-not-held`, `pool-runner-elsewhere` | Needs you if an open project runs there | Asks; else Notices |
| Settings: `pools.read`, `pool-code-file-unreadable`, `dispatch-seals-unread`; `pool-limit-waits` | Worth knowing; the first three went wrong | Notices |
| Settings: `pool-newer-runner` | Only a record | Its own row |
| App update | Worth knowing | Title bar, once ready |
| A refused pin or press; Tile all or a deleted memory, with Undo | A result | Where you pressed |

**Stopped is not finished.** A turn that ended normally, and a chat you stopped yourself, never fill the
hand. Many chats stopped by one cause are one row: "12 chats stopped with the session host. Go on with
all".

**A refusal** counts as "ended on it" when the refused call was the turn's last. If the chat worked on,
its bell is coloured, and off screen its row says "2 new blocked".

**Words.** No new term. **Blocking ask** widens from "stops a chat or a command" to the card's question 2.

## 2. The one signal

**Where.** The title bar, because Settings covers the side bars. The Asks icon becomes plain: no number, no
movement.

**What it counts.** The rows of Asks for the project in front, and those of this machine. The same request
from three chats is one row. Every other number of the queue comes from the same function: the rail's, for
other projects, and the Dock's. Small marks stop at 9+. The true number is in the hand's name and tooltip
and at the head of Asks.

**When it moves.** Today's three small hops, then still.

| What arrived | It hops |
| --- | --- |
| Something lost when its time runs out: a held connection, a confirmation, a secret, a grant, a login | At once, at most once a minute, also while you type |
| Anything else, a permission included: its prompt goes on waiting in the terminal | At once, if the last hop was over five minutes ago |
| You are looking at that chat | Not |
| Nothing new, and it still waits | After 5, 10, 20, 40, then every 60 minutes (Off, Gently, Often, as today) |

Only the window in front hops. With none in front, the notification says it.

**Does blinking help?** Once, then it harms (judgement, not a study). With 30 waiting, a blinking icon never
stops: it soon means only "purlis is running", and pulls at the eye of someone reading. WCAG 2.2.2 also asks
for a way to stop it after five seconds. What blinking is wanted for is to miss nothing. So everything that
needs you reaches the hand, it looks different for as long as that is true, and it hops again if ignored.

- **Quiet:** it fills and counts, shows that Quiet is on, and does not move. A hop held back by typing comes
  when typing stops, if it still waits.
- **Reduced motion:** fill and number just change.
- **Screen reader:** "5 need you, open Asks". Each new one is said once; several within five seconds are one
  sentence.

## 3. Three views

| View | Holds | A row leaves when |
| --- | --- | --- |
| **Asks** | What is stopped until you act | You act |
| **Updates** | What your chats did | You dismiss it, or after a day |
| **Notices** | What is so about your setup | It is mended, or you dismiss it |

**Why not one list?** ADR 0119 left it because what waits got lost among the rest. **Why not two, with the
setup as a group in Updates?** A fair rival. I keep three because Updates gets a line from every busy chat
and clears itself, and "This clone is off its branch" does neither. **The prototype draws both.** Two wins
if Notices mostly holds fewer than three rows.

- **A press on the hand, or ⌘⇧I,** opens Asks on the narrowest scope that has a row, so "9+" never shows an
  empty list. From Settings, it puts Settings away first.
- **The scope then stays** until you change it, for the chat it was opened on. When it empties, the keyboard
  lands on "3 more in this project ›".
- **Nothing waits here, but elsewhere it does:** the hand is an outline. Its tooltip and the rail say where.

| Waiting | What you see | What you do |
| --- | --- | --- |
| **1** | The hand fills, says 1 and hops | Answer in the pane, or press the hand: one row |
| **5** | The number. At rest on the hand: "3 here, 2 in docs-site" | Answering moves you to the next |
| **30** | "9+", and "30" at the head of Asks. One notification: "12 chats need you" | Same requests are one row with Allow for all. First what runs out, then what holds the most, then the longest wait |

## 4. In a pane: one floating line

**The peek.** A small raised line under the right end of the pane's head: a mark, what is asked, one button.
It floats, so the terminal never changes size. **Answer** opens it in place, with the same row as in Asks.

| Ask | Peek |
| --- | --- |
| What only purlis shows: a grant, dispatch, held connection, secret, login, browser, budget, loop, held merge, removal or change; an ask of a task under this chat | **Opens** |
| A permission, or any prompt of the harness: it stands in the terminal from the start, beside purlis's own ask (ADR 0121, 2026-11-10) | No. The head's hand, and Allow behind the bell |
| A question the turn ended on | No; it opens once the chat has written more |
| A chat that stopped | No: the pane itself says it, with its button |

So the commonest ask opens nothing over the terminal that already shows it.

**Whether it opens** is decided once, as the ask arrives. It stays folded, with the bell in the hand's
colour, if you have scrolled back, have text selected, or point at the top four rows. A full-screen program
has no scrollback, so there only the last two count. **Once open, it goes** by an answer anywhere, by ×, or
by Esc with the keyboard in it. Never because the pointer moved. Esc in the terminal stays the harness's. It
never takes the keyboard, and only a new ask opens it again.

| Case | Answer |
| --- | --- |
| **Typing** | The cursor is normally at the bottom, the peek at the top. If the cursor is in its rows or the next, as in a new chat, it opens at the bottom right |
| **Size** | At most 320 x 32 px: two rows of about 39 columns |
| **Two at once** | One line, then "1 more" |
| **35 columns wide** | Nearly the full width: a mark, about 25 letters, the button |
| **140 px high** (3 to 4 rows) | No peek under ten rows. The bell becomes **Answer**, and opens a popover that may reach past the pane |
| **Not on screen** | No peek. Its tab or row has the hand |
| **The rest** | Behind the bell, shown only while it holds something |

**It does cover something:** the top right of a diff or an editor. purlis cannot know where you look.

This replaces the band, its fold and setting, and the waiting strip.

## 5. A warning on a page of Settings

- **Outside:** two reach the hand, through Asks. Four are a line each in Notices. One stays home. A button
  opens Settings **at the row it is about**.
- **On the page:** no banner on top. It is said once, on its row, with its fix; if the list could not be
  read, in the list's place. The page's name in Settings' list has one mark.

## 6. Outside the window

| | When | Not when |
| --- | --- | --- |
| **Notification** | Something needs you: one per chat, replaced in place; three or more at once are one. A failed task you asked for. A turn of over five minutes that ended while you were away. A new app version, once ([#10935](https://github.com/purlis/purlis/issues/10935)) | You are looking at it; Quiet; snoozed; anything else |
| **Dock** | The number for all projects, the machine's rows once | Nothing else; its bounce for a command goes |
| **Sound** | An ask about to run out; off by default | As now |
| **Phone** | The same asks. The new kinds say "Answer it on the computer" | The session host is down: the phone says the computer cannot be reached |

## 7. Never shown

- Good and usual ends: saved, resumed, moved, restarted.
- A second line for one event: "turn finished" beside its question, a sign-in line in every chat.
- "New" pips on icons, and the Notices icon's amber dot.
- First-time tips and purlis's own bookkeeping.

## 8. Workspaces, and the dot

**A workspace that waits gets no mark.** The hand's tooltip and each row in Asks name it, and a press goes
there. **Would change this:** people pressing the hand only to learn which.

**The dot on Updates:** something went wrong, no chat of yours stopped for it, and you have not seen its
row: a report not delivered; a commit, smart close or question that failed; a merge whose end is unknown; a
dispatch refused while you were away; Stuck?. Never a finish, and not a failed task whose report a running
chat reads. **The dot on Notices** stands until each error is mended or dismissed.

## The life of two events

**One permission ask,** from a chat not on screen:

| Moment | Today | After |
| --- | --- | --- |
| It asks | About 17 marks in the window. The Asks icon hops | **Four:** the hand (hops), the chat's row, its tab, its row in Asks. Outside: a notification, the Dock |
| You go to its pane | Band, bell, head word, "Answer below", the harness's prompt | Still four: the pane's head takes the tab's place, over the harness's prompt |
| About 58 s: purlis can no longer answer for you | Two rows in Asks: timed out, and waiting in its terminal | One row, now with Go to prompt first |
| You answer | They clear | All clear |

**One failed save** (automatic, refused by the forge):

| Moment | Today | After |
| --- | --- | --- |
| purlis will try again | The control says unsaved | The same |
| It is blocked, and automatic saving pauses | Red control, the rail's dot, the Saving view. No hand, no notification | **Two:** the hand hops, with a row in Asks: "Save is blocked", why, one button; and the saving control. Outside: a notification, the Dock |
| You press Save again: it fails, or works | Words in the Saving view; "Saved" | The reason beside the button, no hop; or both clear |

## 9. The result line, and Undo

[#10903](https://github.com/purlis/purlis/issues/10903): a result, with its Undo for eight seconds, stands
where you pressed. With no such place, as for Tile all from the palette, it is **one line on the foot of the
pane in front**: what was done, Undo, ×. The foot is always there and never typed on, so no terminal row is
covered, and the peek is elsewhere.

- **"No sandbox" is never covered.** It keeps its place at the foot's start, in a narrow pane as its icon with
  its name. The line takes the room after it. If its words do not fit, they are cut; Undo never is.
- **A pane with no foot,** such as a shell: the last row, or the top left if the cursor is in the last two.
- **Time:** it waits while the pointer or keyboard is on it. A failed one stays until retried or dismissed. A
  newer one takes its place; the older keeps its Undo in Notices, under Results.
- It takes no focus, and is said once. It names ⌘Z where that key takes the act back. Quiet does not hold it.

It replaces the card above the status bar's Notices item, which stays and opens Notices.

## Earlier rulings this changes

**ADR 0119 holds**: three views, the person's own, nothing arriving changes the view.

| Ruling | Now | Why |
| --- | --- | --- |
| Any sandbox block is an ask; a failure or fault is an Update or a Notice (ADR 0121, 2 and 3) | By the card | Loudness followed the source |
| Notices' amber dot; the bell's number; New pips (ADR 0121, 3 and 10; ADR 0119, 2) | Gone | #10899 |
| The Asks icon hops for each ask; counts slide (2026-11-12) | The title bar's hand, by the table; counts just change | Settings covers the bar; 30 agents never let it rest |
| Asks and ⌘⇧I open on Chat (2026-11-12, 4 and 8) | On the narrowest scope with a row. An empty scope still never switches by itself | An empty list under "9+" |
| A waiting policy is never in Asks nor on the hand (ADR 0130, 8; ADR 0121, 2026-11-26) | One row, which opens its dialog. **Accept stays the window's alone**; still no notification | Its first reason, that it stops no running chat, misses the ones it keeps from starting. Its second, that only the window can answer, is kept |
| Nothing draws over the terminal; one setting for all panes (#4754, #5215) | The peek | The maintainer's words |
| The waiting strip always stands (#4563) | A peek, once the question may have scrolled away | Said already |
| Refusals and Undo open Notices (D-1695-3); the result card (kept by #10902) | Where you pressed, or the result line | Seen without opening a view |

## Strongest objections left

| Objection | Answer | Would change my mind |
| --- | --- | --- |
| The hand holds more kinds now, and may never reach zero | Every row ends by one press, and one cause is one row | It stands above zero all day because of faults |
| "Asks" is an odd name for a failed save or a dead chat | purlis asks you what to do; sign-ins are there already | People look in Notices first |
| The maintainer asked for a line in the pane, and a permission gets none | The prompt is already there. The prototype shows it both ways | They miss a permission on screen |

## What I could not check

Nothing was run or drawn by me; the second session drew the peek in Chromium. Not known: whether a refused
call was a turn's last on every harness, where full-screen programs keep the cursor, WebKit, and system
notifications. What the prototype has to show is in the resolution on #10912.
