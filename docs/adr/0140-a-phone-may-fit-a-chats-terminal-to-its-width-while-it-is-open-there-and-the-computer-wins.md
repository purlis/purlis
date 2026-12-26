# A phone may fit a chat's terminal to its width while it is open there, and the computer wins

Status: **accepted** (2026-12-26) by the operator, who ruled:

- **The design is accepted as recommended here**: *Fit to phone* is off by default, and one press
  turns it on. It changes the width only. The computer's pane says so, with *Use full size*. The
  first key there, the phone leaving, or a dead link (35 seconds at most) gives the width back. The
  newest phone holds the fit, and the computer always wins. The history limit is raised while the
  terminal is narrow.
- **The key bar may have a short Ctrl list**, without Ctrl+C and Ctrl+D. That is
  [ADR 0139, as amended the same day](0139/2026-12-26-the-key-bar-may-send-four-ctrl-keys.md).
  Typing itself still waits for its own ruling, as ADR 0139's status says.

**It replaces an earlier rule for this one case.** That *a phone never resizes* a terminal was
settled before (the daemon-topology record, R2). It still holds everywhere else:
opening or watching a screen changes no size, and nothing but a pressed *Fit to phone* lets a phone
change one.

**Nothing here is built, and the build waits.** The new width goes through the host, and where a
project's home runs is still being discussed. The build starts once that is decided.

It adds to
[ADR 0139](0139-a-conversation-is-one-channel-any-client-draws-and-a-phone-sees-a-chats-terminal-as-masked-text.md)
(a chat's screen on a phone) and leans on
[ADR 0134](0134-a-project-has-one-home-and-every-client-attaches-to-it.md) (one home),
[ADR 0135](0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) (the client protocol)
and [ADR 0136](0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md)
(a phone's keys). Typing from the phone is #10569, and this record does not allow it.

Amendments are files of their own, in `docs/adr/0140/`.

## The question

A chat's terminal is as wide as its pane on the computer, often 120 columns or more. On a phone 390
points wide, at the terminal's 13 pixel text, about 46 columns fit. So the Screen tab slides
sideways, and lines look cut off. Drawing 120 columns across the phone would make letters about 3
pixels wide.

Other remote terminals make the real terminal as narrow as the phone while the phone looks at it.
Should purlis?

## The decision

**Yes, when the person asks for it. The Screen tab has a *Fit to phone* button. While it is on, the
chat's real terminal is as many columns wide as the phone shows. Its rows do not change. The
computer says so in the pane, and takes the full width back at the first key typed there, or at
one press. It also goes back by itself when the phone leaves or its link dies.**

**The default is off.** Opening the Screen tab never changes the computer's terminal.

## How it works today

- **The window's pane decides the size.** The pane's terminal is fitted to the pane, and each new
  size goes to the host (`resize_session`), which sets the emulator's grid and then the real
  terminal's size. The system then tells the program with its window-size signal.
- **The host keeps one size for each program**, the last it was given. A chat whose pane is not
  shown keeps the size it was left at.
- **A phone's watch changes nothing.** The window reads the chat's terminal into an emulator of its
  own, masks it, and sends text. When the size changes it opens a new view, so a screen drawn for
  one width is never read at another.

## What other tools do

| Tool | Who decides the size | What purlis takes from it |
|---|---|---|
| tmux | `window-size`: the `largest` or the `smallest` attached session, the client with the `latest` activity, or `manual`. A client with the flag `ignore-size` "does not affect the size of other clients", and a read-only attach (`-r`) sets that flag | A client that only reads does not count. That is the Screen tab as it opens |
| tmux, `aggressive-resize` | Only sessions that have the window as their current one count. The manual calls it "good for full-screen programs which support SIGWINCH and poor for interactive programs such as shells" | Only a phone with the screen open counts, and a resize has a cost |
| GNU Screen | Nobody, where a window is shown more than once: "screen doesn't adapt the window size automatically". A person runs `fit` | The resize is a person's own act |
| SSH | The client sends `window-change` with its columns and rows. The server sends no answer (RFC 4254 §6.7) | The size is a small message of its own, never part of what is typed |

tmux's `smallest` lets a forgotten client keep everyone small. Its `latest` moves the size each time
somebody else is active. purlis takes neither: one phone holds the fit at most, and the computer
always wins.

## The options

| | A. Never resize | B. Always resize while a phone looks | **C. Fit to phone, when asked** | D. A reflowed text view on the phone |
|---|---|---|---|---|
| The phone | Slides sideways | Fits at once | Slides until the person presses once, then fits | Fits, but often badly |
| The computer | Nothing changes | The pane narrows whenever a phone looks | The pane narrows when the person asked, and says why | Nothing changes |
| The harness | Nothing | Draws again on each look and each leave | Draws again when fitted and when put back | Nothing |
| History | Safe | At risk on each look (below) | At risk only when asked, and to be kept (below) | Safe |
| A full-screen program (`vim`, `less`) | Cut off | Draws itself for the phone | Draws itself for the phone | Broken: its rows are places, not sentences |
| The phone's link dies | Nothing to put back | The terminal stays small until noticed | The same, for 35 seconds at most | Nothing to put back |
| Several phones | No conflict | They fight | One holds it, the newest press | No conflict |
| Typing at the computer | Never disturbed | Disturbed by a look | The first key puts it back | Never disturbed |
| Security | As now | A resize nobody asked for | One new message, with bounds | As now |
| Protocol | None | One message | One message and what the home says of it | None |
| Cost | None | Medium | Medium, a little more than B for the button and the refusals | Small to build, and much time on cases it can never get right |

**Why not D.** A harness breaks its own lines at the terminal's width. It draws boxes, tables and
two-column diffs in fixed places. Text that is already broken at 120 columns cannot be joined again
without guessing, and purlis does not parse a harness's output (ADR 0076). The words of a chat
already have a view that fits a phone: the Conversation tab.

**Why not A alone.** It stays as the default. But a menu or a prompt that slides sideways is hard to
use, and typing (#10569) would need a person to see the whole line they answer.

**Why not B.** It is C without the person's choice. Everything in *Against it* below is worse when a
look alone causes it.

## The rules

### The width

1. **Columns only.** The phone sends how many columns it can show. The terminal keeps the computer's
   rows, and the phone scrolls up and down, which is natural there. So the phone's keyboard coming
   and going never resizes anything.
2. **Bounds, held by the home.** Never fewer than 40 columns and never more than the computer's own.
   A phone with large text that shows fewer than 40 gets 40, and slides a little.
3. **The home works the width out. It never saves one and puts it back.** The host keeps the
   computer's size as today, and beside it, in memory, the fit: which phone, how many columns. The
   terminal's size is the computer's with the fit's columns. When the fit goes, the computer's size
   *as it is then* is what is left, even if the pane was resized or closed meanwhile.
4. **One change a second at most, and 20 a minute** for a phone. The last one asked for wins.
   Turning the phone on its side is one change.

### Who holds it, and when it ends

5. **A fit belongs to a watch** (ADR 0139 §2): one phone, one chat, one run, one link. It is refused
   without one. When the watch ends, for any reason, the fit ends with it, at once.
6. **The computer wins.** Any key the person presses in that chat's terminal on the computer ends the
   fit. The key itself goes to the program as always. So does *Use full size*. purlis's own typed
   lines, scrolling and the mouse end nothing.
7. **It is refused while the person types at the computer**: for 30 seconds after their last key in
   that terminal. The phone says so and offers it again after.
8. **One phone holds it.** A second phone's press takes it over. The first is told, and shows the
   screen at the width it has now.
9. **A phone that leaves gives it back at once.** Leaving the Screen tab, or the app, ends the watch
   (ADR 0139 §2), and so the fit. A look at another tab and back is therefore two redraws (rule 12).
   Keeping the width for a few seconds would save them, but no phone would be holding it.
10. **A dead link gives it back within 35 seconds**, the time the home may need to see that the watch
    is over. The home already asks each phone for a sign of life every 10 seconds, and takes one not
    heard for 25 seconds as gone. The fit uses that, and looks every 10 seconds at least.
11. **A host that hands its programs to a new one ends every fit first.** After a crash there is no
    fit, and the window tells the host each chat's own size when it connects again.
12. **The phone remembers the choice for a chat until the app is closed**, so *Follow it again* or
    coming back to the tab fits it again. The choice is forgotten when the computer took the width
    back. It is kept in the page's memory only.

### What the computer shows

13. **A line at the top of the pane, for as long as the fit lasts**: *Sized for Sam's iPhone*, with
    **Use full size**. It takes the place and form of the waiting strip. It never takes the
    keyboard, and a screen reader is told once.
14. **The pane draws the terminal at its real width**, at the left, with plain ground beside it, as
    tmux does. The letters keep their size. Every pane or window that shows the chat has the line.
15. **A chat whose pane is not shown** has the line when it is next opened.

### History is to be kept

A terminal keeps 5000 lines of history. When it narrows, long lines wrap, so there are more of them,
and the oldest over 5000 are thrown away for good.

Measured on 2026-12-26 with the window's own terminal (xterm.js 6, 40 rows, lines of 106 letters),
from 120 columns to 47 and back:

| History | While fitted | After, as things are | After, with the limit raised while fitted |
|---|---|---|---|
| 1000 lines | 3001 rows | all there | all there |
| 4900 lines | 14,701 rows needed, 5040 kept | **1681 rows left: two thirds lost** | all there |

The host's emulator does the same: it cuts its rows to the limit when columns shrink.

16. **So the limit is raised while a fit lasts**, by as many times as the terminal is narrower,
    rounded up, in the host's emulator and in the pane's. It goes down only after the width is back.
    More rows of fewer columns hold about as many cells, so memory should grow little. None of this
    is built. The build must show that no line is lost, in both emulators, and measures the memory
    against the spec's limits.

## Security

- **Nothing new reaches the phone.** It gets the same masked text, by the same path. Which chats may
  be watched does not change.
- **A phone sends one number, for a chat it is watching now.** The home checks the link, the watch,
  the run and the bounds. A shell tab, another pane and a chat on a runner cannot be watched, so
  they cannot be fitted.
- **It needs no Face ID.** It writes no words, starts nothing and is undone by one press. ADR 0136
  already lets a Deny and a Stop through without a signature.
- **A narrow screen breaks a secret over more rows**, and the masks' search has limits counted in
  rows. The terminal's own wraps are joined before the first search. A harness's own line breaks are
  joined only for the second, which looks across a set number of rows. **So every
  screen-mask test must also pass at 40 columns before this ships.** The 50 rows read above the
  screen, where a private key may begin, are counted at the computer's width, so more are read while
  fitted. More rows may be hidden than at full width. None may be shown that was hidden.
- **The host's event log says it**: when a watch was fitted, by which phone, and how it ended. Never
  what was on the screen.
- **A stolen phone** could make one terminal narrow until a key is pressed on the computer, or the
  phone is removed. Once the masks pass at 40 columns, it gains nothing to read.

## Against it

The operator asked for the strongest case against resizing the real terminal. Here it is, with an
answer to each.

1. **"The laptop's window jumps."** *True.* The text wraps again, and wraps back later. *Answer:* it
   happens only when the person pressed a button, and the pane says why. Rows do not change, so it
   narrows but does not also grow shorter.
2. **"History is damaged."** *True today, and the strongest point:* two thirds of a long history can
   be lost, measured above. *Answer:* rule 16 is to keep it, and the build must show it. If it cannot
   show that no line is lost, this must not ship.
3. **"The harness draws again and leaves a mess."** *Partly true.* A program that keeps its lines in
   the history may draw them twice, once at each width. A full-screen program draws a clean screen,
   but may lose the place it was scrolled to. *Answer:* dragging a pane's edge does the same today.
   One press causes two redraws, and leaving a fitted screen and coming back causes two more. A look
   at a screen that is not fitted causes none. **This is not measured yet.** The build
   first tries each harness we ship at 40, 46 and 120 columns. One that redraws badly gets no
   button.
4. **"The phone dies in a tunnel and the laptop stays small."** *True of a simple design that saves
   the old size and waits for the phone to put it back.* *Answer:* here the phone puts nothing back.
   The fit is something the home holds only while it hears the phone, 35 seconds at most. A key on
   the computer ends it at once.
5. **"Two clients fight over the size."** *Answer:* there is an order. The computer is over any
   phone. Among phones, the newest press holds it. Nothing changes the size by being active, so
   nothing swings back and forth.
6. **"A look at the phone shrinks the terminal under someone who types."** *Answer:* a look changes
   nothing. A press is refused for 30 seconds after a key on the computer. After that, the first key
   puts it back. *What is left:* that first key lands while the text wraps back, so for a moment the
   screen moves under the person's eyes. The key is not lost.
7. **"46 columns is too narrow for wide diffs and tables."** *True.* A two-column diff or a wide
   table is worse at 46 columns than cut off at 120. *Answer:* that is why it is a button and not a
   rule. **Full width** is one press away on the phone. Changes shows a diff made for a phone, and
   Conversation shows the words. Fit is for prompts, menus and following along.
8. **"The size tells the harness something."** *True.* The program sees 46 columns, and may guess
   that a phone is there, or pass the number on to its maker. *Answer:* it is a number, not a name, a
   place or a phone. A narrow pane on the computer gives the same number. A person who minds does
   not press the button.
9. **"It is a lot of rules for one button."** *True.* The real cost is in rules 6 to 11 and in the
   history. *Answer:* the first two steps below stand alone. If step one shows that harnesses redraw
   badly, we stop there and keep option A.

**What still stands against it:** the redraw itself. No rule removes it. We accept it because a
person chose it, saw it said, and can undo it with any key.

## What crosses the wire

No version is claimed here. The numbers are given out when it is built.

```text
FromClient::Fit   { id, columns }        # id is the watch's. Again, to change the width
FromClient::Unfit { id }
FromHome::Screen  { …, width }           # said with each screen, and at once when it changes
width = Computers | ThisPhones | AnotherPhones
      | TakenBack { by: Typing | FullSize }     # it was this phone's, and the computer took it
      | Refused  { why: Typing | TooSoon | NotOffered }
```

- `Fit` is part of a watch, not an action of ADR 0135 §4: never kept, never sent again, no outcome
  to read later. What the home says of the width is the only truth, and the phone draws that.
- A home that does not know it is never sent it, and the phone shows no button. An older phone sees
  the new width in the screen's own `columns`, as it does when a pane is resized.
- Between the host and the window: the host says that a program is fitted, for whom and how wide,
  **in the same stream as its output**, so a pane never draws output for one width at another. The
  window has one new command, *use the computer's size*. A phone's link and a chat's cannot send it.

## What is kept

**Nothing new on disk.** The fit is in the host's memory, and the phone's choice in the page's. So
`docs/plane-format.md` gets no new store and no tier. The event log is an existing store (Machine,
device-bound) and gets two more kinds of line, which the build adds to its row there.

## Typing from the phone

This record allows no typing. Step two of ADR 0139 is #10569, and it waits for its own ruling. If it
is built, under ADR 0139's safeguards, the two meet in three places:

- **One rule for the computer.** ADR 0139 §3.10 says a key pressed on the computer ends the phone's
  typing. The same key ends the fit. The prototype also keeps typing closed for the same 30
  seconds. ADR 0139 does not say that. It is a proposal for #10569, to be settled with step two's
  ruling.
- **Typing does not need a fit, and a fit gives no right to type.**
- **Ctrl.** ADR 0139 §3 left Ctrl out, because some Ctrl keys quit a harness. The operator has
  ruled that the key bar may have a short list, without Ctrl+C and Ctrl+D.
  [ADR 0139's amendment](0139/2026-12-26-the-key-bar-may-send-four-ctrl-keys.md) names the keys and
  when each is refused. They wait for step two's ruling, as all typing does.

## The order of building

None of it starts before it is decided where a project's home runs (see the status).

1. **Measure**: each shipped harness, `vim` and `less`, narrowed and put back. The masks at 40
   columns. It decides whether to go on, and for which harnesses.
2. **The host and the window**: the fit, the history limit, the line in the pane, *Use full size*.
3. **The protocol and the phone's button.**

## Tests that prove it

Each is seen to fail first.

- `opening_the_screen_changes_no_size`, `a_fit_changes_columns_and_never_rows`,
  `a_fit_is_never_under_forty_columns_nor_wider_than_the_computers`,
  `a_fit_without_a_watch_is_refused`, `a_shell_tab_cannot_be_fitted`.
- `a_key_on_the_computer_gives_the_width_back_and_reaches_the_program`,
  `a_line_purlis_types_ends_no_fit`, `a_fit_is_refused_while_the_person_types`,
  `the_newest_phone_holds_the_fit`.
- `leaving_the_screen_gives_the_width_back_at_once`, `a_phone_not_heard_gives_the_width_back`,
  `a_pane_resized_while_fitted_comes_back_at_its_new_size`, `a_host_handing_on_ends_every_fit`.
- `no_line_of_a_full_history_is_lost_by_a_fit`, `every_masked_screen_is_masked_at_forty_columns`,
  `output_after_a_fit_is_drawn_at_the_new_width`.
- In the window: the line is there while fitted, *Use full size* works by keyboard, and typing goes
  on when the line comes and goes.

## What was agreed

The operator settled these on 2026-12-26, from the prototype:

1. **Off, with one press**, is the default.
2. The screen is right as the prototype drew it.
3. The key bar may have **Ctrl** with a short list, and no Ctrl+C or Ctrl+D.

## Sources

- tmux: the `window-size`, `aggressive-resize` and `attach-session -f` entries of
  [tmux(1)](https://man7.org/linux/man-pages/man1/tmux.1.html), also read as installed with tmux
  3.7c.
- GNU Screen: `fit`, in screen(1) as installed with macOS, and the
  [manual](https://www.gnu.org/software/screen/manual/screen.html).
- SSH: [RFC 4254 §6.7](https://www.rfc-editor.org/rfc/rfc4254#section-6.7).
