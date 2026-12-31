# A conversation is one channel any client draws, and a phone sees a chat's terminal as masked text

Status: **accepted** (2026-12-23) by the operator, who ruled:

- **Step one is built now**: a chat's screen on the phone, masked and read only (client protocol
  1.6).
- **Step two, typing (1.7), is not to be built yet.** It waits until step one has been used on a
  real iPhone, and then needs a new ruling.
- **Step two's safeguards are agreed exactly as written here** (§3), for when it is built.

Tickets #9918 (follow a chat's screen), #9917 and #10104 (the conversation), #9919 (how it feels on
an iPhone). It leans on
[ADR 0138](0138-a-phones-conversation-is-built-from-what-purlis-hears-never-from-a-transcript.md)
(the turn record), [ADR 0135](0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md)
(the client protocol),
[ADR 0136](0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md)
(a phone's keys), [ADR 0073](0073-a-harness-is-declared-as-data-and-a-chat-runs-it-at-one-of-three-levels.md)
(three levels) and [ADR 0076](0076-a-run-moves-only-by-a-named-cause-and-a-chats-state-is-read-from-its-runs.md)
(nothing parses harness output). Nothing here changes code.

Amendments are files of their own, in [`0139/`](0139/).

## What was ruled

The operator ruled on 2026-12-22, before this record was written:

1. **The conversation is a generic message channel.** Today the computer shows a harness's own
   terminal. Later purlis may draw its own conversation there, always with a switch to the
   terminal. The phone does the same. Entries and reads must not depend on a harness's terminal or
   transcript, and any client draws the same channel its own way.
2. **The phone gets the terminal in two steps**: first a masked, read-only screen of a chat's own
   terminal, then typing into it, with safeguards.

This record says how each is done. The operator accepted it on 2026-12-23, with step two held back
as the status says.

## 1. The channel

**A chat has one conversation: ADR 0138's turn record. A client reads its entries and draws them.
The terminal is a second view of the same chat, never the source of the first.**

- **An entry says what happened, not how it looked.** It holds no row, column, colour, key or
  harness's name for a thing. Its id and order are the record's own.
- **Neither view is built from the other.** Nothing reads the screen to make an entry, and no entry
  is drawn into the terminal.
- **The terminal is always one switch away** on both clients, where the chat has one. A level-1
  chat has little but its terminal. A level-3 chat has no harness terminal, so it has the
  conversation alone.

**What it changes in ADR 0138 and in the 1.5 read (#10104): nothing in the record's entries, its
sources or the read's shape.** They already come from hooks, the level-3 protocol and purlis's own
acts. Two points are fixed now, so that a second client needs no new version:

- **`Asked` means "the person prompted the chat"**, wherever they did. ADR 0138's note says *typed
  at the computer*, which is only where it happens today.
- **A client that does not know a `Sent` entry's `by` still draws the message**, as it already
  skips an entry kind it does not know.

**One thing is left for the computer's own conversation view.** The record keeps each entry masked
for a phone and cut to 8 KiB, and `forphone::may_read` decides which chats a phone reads. Those are
a phone's limits, not the channel's. The window needs neither the read rule nor the cut, so before
it draws a conversation, a record of its own decides what the window keeps for itself. The entries
stay the same.

## 2. Step one: the screen, masked and read only

**The phone's Screen tab shows lines of text: the screen as the home's terminal emulator holds it,
masked as a whole, each time it is sent. Raw bytes and differences are never sent. Where purlis
cannot vouch for a screen, none of it is sent.**

### Which screens

Those `forphone::may_read` allows, as for a report: a chat this window started, as a new
conversation, in a sandbox that holds its whole program and keeps every vault out, in the run the
phone saw. Only that chat's own terminal: never a shell tab, another pane, a browser or a chat on a
runner. The window does the masking, since only it knows the values, so with no window open the
phone is told to open the screen on the computer.

### How it is masked

1. **Take the cells, not the bytes.** The emulator has already applied colours, cursor moves,
   overwrites and redraws. The home takes the whole grid at one moment, under the emulator's lock.
   It takes it when output has paused for 100 ms, or after 500 ms of steady output. An update the
   program marked as unfinished is not in the grid yet.
2. **Make text.** Rows the terminal wrapped are joined into one line. A cell the program drew as
   hidden is sent as a blank, and is still searched. Characters that draw nothing are taken out,
   as `forphone` does.
3. **Mask whole values and credential shapes** over all of it at once, with `masked_for_a_phone`.
4. **Look for what a mask of lines would miss.** The search runs again on the text with line ends,
   indents, box-drawing and combining characters taken out. It also looks for **pieces** of a
   value: when a value of 8 bytes or more is remembered, purlis also keeps a keyed digest of each
   8-byte run of it, in memory only.
5. **Anything step 4 finds that step 3 did not mask means nothing is sent.** Only then is the text
   cut into rows and pages.

This needs one addition to today's code: `secrets::seen` keeps digests of whole values only, so it
cannot yet recognise part of one.

| What could hide a secret | What happens |
|---|---|
| Colour or style changes, cursor moves inside a value | The grid holds only the characters, so it is masked |
| The terminal wrapped it | The rows are joined, so it is masked |
| The harness wrapped it itself, in a box or a column | Step 4 finds it across rows: nothing is shown |
| It is drawn in parts over several redraws, or cut by an edge or by scrolling | A part of 8 bytes or more is found: nothing is shown |
| Combining, zero-width or wide characters in it | Taken out, or read as the one character they are, before the search |
| The alternate screen (a full-screen program) | The grid in use is masked the same way. It has no history, and the other grid is never sent |
| purlis read a value it could not remember, or cannot read the grid | Nothing is shown |

**Nothing shown replaces what was shown.** The phone clears the last screen and says *This screen
can't be shown here. Open it on your computer.* When purlis learns a new value while a screen is
followed, it masks and sends the screen again.

### Size and pages

- One screen is at most 200 rows, 500 columns and 64 KiB of text. A larger one is *too large*, never
  cut.
- History is asked for: pages of 50 rows, at most the newest 200. The history and the screen are
  masked together, then cut into pages.
- Text only: no colours, links, pictures or titles. The cursor's place is sent, except on a row
  with a mask, where it would tell the value's length.

### How it stays live

- **The phone watches one screen at a time** (client protocol 1.6, after 1.5's conversation):

  ```text
  FromClient::Watch   { id, chat, run }        # a second watch replaces the first
  FromClient::Unwatch { id }
  FromHome::Screen    { id, n, at, screen }    # n goes up by one with each
  screen = Shown { rows, columns, cursor? } | OpenOnYourComputer | TooLarge | Gone
  ```

- **Every frame is a whole screen**, sent only when the masked text moved, at most twice a second.
  If the link is slow, the home keeps only the newest unsent one. History is a read, not a watch.
- **It ends** when the person leaves the tab, the app goes to the background, the link drops, the
  run ends or the phone is removed. It never resumes by itself.
- **The phone keeps no screen**: nothing is written, and the app covers the screen before iOS takes
  its app-switcher picture.
- The home records that a phone watched a chat, and when, never what it saw.

### What the masks cannot promise

- **A chat that sets out to leak** can encode a secret, or show it a few characters at a time. The
  masks are for accidents. The rule on which chats are readable is what limits the rest.
- **A secret purlis never handled and whose shape it does not know**, such as one the person typed
  or one in a file. A known shape cut by an edge can also lose the part that gives it away. A
  screen shows more of these than a report does.
- **Some screens will be withheld for no good reason**, where an ordinary word is also part of a
  vault value. The first use on a real iPhone counts how often.

## 3. Step two: typing into a chat's own terminal

*Not to be built until step one has been used on a real iPhone and the operator has ruled again. The
safeguards below are agreed.*

**A phone may type into the terminal of a chat whose screen it is being shown, in a typing session
the person opened with Face ID on that phone, while the computer allows it.**

### What is typed

- **Text and named keys, never bytes.** Text is at most 2 KiB at a time, with control characters
  refused. The keys are Enter, Escape, Tab, Backspace and the arrows, and the home makes each one's
  bytes. Pasted lines go in as a paste, so a line end is not an Enter. Shift+Tab and Ctrl keys are
  left out: in some harnesses they change the permission mode or quit.
- **Enter is always its own press**, so the person sees the text on the screen first.
- **The message box stays the usual way to talk to a chat.** Typing is for what a message cannot
  do: a menu, a picker, a slash command, Escape.

### The safeguards

1. **Off until turned on, on the computer.** Each paired phone has a *May type into chats* switch,
   off at first, and each chat has *No typing from phones*. Only the window changes them
   (`local-ui`). Either one ends typing at once.
2. **Face ID opens a session.** The phone signs the opening with a **typing key**: a new key in the
   Secure Enclave that works only for the face or finger enrolled when it was made, never the
   passcode, and stops working if that enrolment changes. It is made when the switch is turned on.
   The home checks the signature, which covers the chat, the run and this link.
3. **A session is one chat, one run, one link.** It ends after 2 minutes with nothing typed, after
   15 minutes at most, and whenever the watch of the screen ends. Opening another needs Face ID.
4. **Only a phone linked now.** Nothing typed is queued, kept or sent again. If the link drops, the
   phone says the last input may not have arrived.
5. **Only on a screen just shown.** Each input names the newest screen the phone has. It is refused
   if that screen was withheld, or if a newer one was sent more than 3 seconds ago.
6. **Never into an ask.** While an ask of the chat is open, or its Chat state is *needs you*, typing
   is refused and the phone offers the ask itself. So typing is no way around an Allow's signature
   and its one-time choices. It opens again 1 second after the ask closes.
7. **Never at a secret prompt.** Typing is refused while the terminal reads whole lines or hides
   what is typed, while the program reading it is not the chat's harness, before the harness has
   reported its start, and where the system cannot say. This reads the terminal's own state, never
   its words.
8. **A rate limit**: 10 inputs a second and 4 KiB a minute for a phone. Past it, input is refused,
   not held back.
9. **A log on the computer**, written before the input reaches the terminal: the phone, chat, run,
   time and what was typed, masked, or *withheld* with its length where it cannot be. No log, no
   typing. It is kept 30 days, shown in the window, and denied to every sandboxed chat. It is a new
   store in the **Machine** tier, device-bound and not rebuildable (ADR 0069). The event log says
   only that a session opened and ended, and why.
10. **The window shows it**: *Sam's iPhone is typing here*, with **Stop**. A key pressed in that
    pane on the computer ends the phone's session. The kill switch refuses typing.

The home holds every one of these. The phone only draws them. Typing is client protocol 1.7, and an
older home refuses it.

### A stolen phone, unlocked and paired

The thief can already read what the phone may read, masked, until the phone is removed on the
computer. Typing would add acting as the person inside a chat.

| Safeguard | What it buys against them | What it does not |
|---|---|---|
| Off by default, per phone | A phone never allowed to type cannot | — |
| Face ID, never the passcode | Knowing the passcode, or adding their own face, opens no session | A phone taken in the middle of a session, or a person made to look at it |
| One chat, 2 and 15 minutes | A session taken open is one chat, and short | What is typed in those minutes |
| Asks are never typed into | They cannot approve what a chat waits on by typing | An approval a harness draws without telling purlis |
| No secret prompt | They cannot fill or test a password there | A prompt a harness draws as ordinary text |
| Linked phones only | Nothing is left behind to run later; removal is immediate | — |
| Rate limit | No large script pasted at once | A short, harmful line |
| Log and window line | The person sees what was done, and can stop it | It undoes nothing |
| The chat's sandbox and guards | A typed line reaches only what that chat already could: no vault, no shell on the computer | Harm inside the chat's own branch and allowed network |

**The honest limit:** purlis does not parse what is typed, so within an open session a line can do
what the chat's harness lets its person do, such as run a command in the chat's sandbox or change
the harness's own mode for that chat.

### What stays refused

A shell tab, another pane or a chat on a runner; a chat whose screen may not be shown; a vault value
or an answer to a secret ask; an Allow, or a rule that lasts, by any route but the ask's own; a
purlis setting; raw bytes and escape sequences; the clipboard; typing in the background, from a
notification or a shortcut.

## Alternatives

| Question | Weighed | Why not |
|---|---|---|
| What the phone is sent | The terminal's bytes, masked as they pass | A value split by a colour or a cursor move is never whole in the stream |
| | Only what changed | Each part can look harmless, and the phone joins them into the secret. It saves little at two a second |
| | A picture | Cannot be masked, searched, enlarged or read aloud |
| | **Whole masked text, each time** | *Chosen* |
| When in doubt | Mask the line and show the rest | The rest of the value may stand on the next line |
| | **Show nothing** | *Chosen.* Some harmless screens are lost |
| What may be typed | Nothing, ever | Safest, but a menu or a picker leaves the person stuck |
| | Every keystroke, live | Needs raw keys, and each is sent before it can be seen |
| | **Text and a few named keys** | *Chosen* |
| Which key opens typing | The signing key an Allow uses | It accepts the passcode, which a thief may have watched. It would save one key |
| | Face ID for each input | Safer, but not usable. The operator ruled once per session |
| | **A key for the enrolled face or finger alone** | *Chosen* |
| The conversation | A second store shaped for the computer | Two truths of one chat |
| | **One record, read by each client** | *Chosen* |

## The order of building

The channel stands as it is, and step one is built now, after 1.5. Step two is a separate protocol
version, so stopping after step one costs nothing. The count of withheld screens from step one's use
on a real iPhone goes to the operator with the question of step two.

## What it costs

- A keyed digest per byte of each long value remembered, in memory, and a mask of a whole screen up
  to twice a second, only while a phone watches.
- One more key on each phone that types. A phone with no Face ID or Touch ID cannot type.
- One more store on the computer, holding what the person typed.
- **Typing widens what a phone is.** Until now no action of a phone reached a terminal, and that
  was true by construction. After step two it is true by the rules above.

## What was agreed

The operator settled these on 2026-12-23. All but the third and fourth apply
once step two is built.

1. Typing is **off** for each phone until the person turns it on at the computer.
2. Face ID or Touch ID **only**, with a new key of its own and no passcode.
3. A doubtful screen is withheld **whole**, even if ordinary words cause it.
4. Only watching a screen needs no Face ID, as no read does today (ADR 0136 §1), though a screen
   shows more than a report.
5. A typing session is for one chat, and ends after 2 minutes idle and 15 minutes at most.
6. Typing is refused while an ask is open and at a secret prompt.
7. Every input is logged before it is typed, and the log is kept **30 days**.

## What changes with each step

Each in the change that builds it. An amendment is a file in its record's folder. The step two
column waits for its ruling.

| Where | Step one | Step two |
|---|---|---|
| ADR 0138 | `Asked` and an unknown `by`, as in §1; the screen may show what was typed at the computer | — |
| ADR 0135 | §2 and §6: a watched screen | §4: typing, an action outside at-most-once retry, since it is never sent again |
| ADR 0136 | §6: a watch is recorded | §1, §6 and §8: the typing key, the switch, the refusals above |
| `docs/phone-inbox.md`, `docs/phone-app-design.md` | the Screen tab | *never types into a terminal* becomes these rules |
| `docs/plane-format.md` | — | the typing log and the switches, with their tiers |
| #9917, #10104 | — | their *The phone never types into a terminal* still holds for the conversation and its message box |

## Tests that prove it

Each is seen to fail first.

- **Screen:** `a_value_recoloured_or_drawn_out_of_order_is_masked`,
  `a_value_the_terminal_wrapped_is_masked`, `a_value_wrapped_inside_a_box_shows_nothing`,
  `a_piece_of_a_value_at_an_edge_shows_nothing`, `half_a_value_between_two_redraws_shows_nothing`,
  `a_withheld_screen_clears_the_one_before`, `a_value_learned_while_watched_is_masked_at_once`,
  `the_alternate_screen_never_shows_the_other_grid`, `history_is_masked_before_it_is_paged`,
  `a_shell_tab_cannot_be_watched`, `a_watch_ends_with_its_link`.
- **Typing:** `typing_is_refused_until_the_window_allows_that_phone`,
  `a_typing_session_opens_only_with_the_typing_keys_signature`,
  `typing_is_refused_while_an_ask_is_open`, `typing_is_refused_while_the_terminal_hides_input`,
  `typing_is_refused_on_a_withheld_or_old_screen`, `text_with_a_control_character_is_refused`,
  `nothing_is_typed_that_was_not_logged_first`, `a_new_link_carries_no_typing_session`,
  `removing_a_phone_or_switching_it_off_ends_its_typing_at_once`.
- **On a real iPhone:** the passcode opens no typing session, and changing the enrolled face ends
  the typing key.
