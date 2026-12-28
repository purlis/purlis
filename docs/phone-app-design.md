# The phone app's design

The design of the full iPhone app (#9915, milestone M83 · Phone: a full app). It is a proposal:
nothing in it is built until the operator approves it and the prototype that goes with it. The
phone inbox it grows from is [`phone-inbox.md`](phone-inbox.md); the window it shares its
families and themes with is described in [`building-ui.md`](building-ui.md),
[`design-system.md`](design-system.md) and [`ui-copy.md`](ui-copy.md).

The operator's choices of 2026-12-20, which this design follows:

1. **Two tabs.** **Inbox**: what waits for you. **Chats**: every chat, grouped by workspace in
   groups that fold, each task under the chat that started it, with search and a project filter.
2. **Design first**, before more screens are built.
3. **iPhone patterns** (a tab bar, large titles, swipe back), drawn with purlis's themes and the
   window's own component families (ADR 0104).

**Second round, 2026-12-20.** The operator clicked through the first prototype and said: some
status icons break onto a new line, the composer is ugly, and overall it is good but should be as
professional and ready for the future as it can be. This round fixes what they found and polishes
every screen. The changes are in the sections below; [Round two](#round-two-what-changed) lists
them in one place, and [How the layout grows](#how-the-layout-grows) says where later features go.

**Third round, 2026-12-21.** The operator decided one thing more: **the phone works with several
computers, all together**, not one at a time. One Inbox for all of them, Chats grouped by computer,
each computer's reach said on its own, and Settings listing them. Round two's look does not change:
with one computer paired, every screen is as round two drew it, to the pixel. What changes is in
[Several computers](#several-computers), and [What the home would send](#what-the-home-would-send)
and [What several computers ask of the protocol and the link](#what-several-computers-ask-of-the-protocol-and-the-link)
say what it needs that is not built.

## The screens

| Screen | Reached from | What it holds |
|---|---|---|
| **Inbox** (tab) | the tab bar | Asks waiting for you, chats that are stuck or failed, finished work you have not seen, from every paired computer in one list. Each row opens something; no row answers. With two or more computers, each row says which computer under its line |
| **Chats** (tab) | the tab bar | Search, a computer filter (with two or more) and a project filter, then each computer, each project and its workspaces as groups that fold. In a group: chats by how much they need you, each task one step in under its chat, done chats folded into one line |
| **A chat** | a row, a task, an ask, a notification | Its name in the bar, with its state and where it is (project › workspace; computer › workspace with two or more) under it. Three tabs: **Conversation**, **Changes**, **Screen**. Who runs it, where it is in full, and the chat that started it at the top of the conversation. The composer at the bottom, with **Stop** on the line over it while the chat runs |
| **A file's change** | Changes | The diff of one file, read only |
| **An ask** | Inbox, a chat's conversation, a notification | Who asks (the path to the chat, its computer first with two or more), what would happen, the whole command, its risk, how long it lasts. **Deny** and **Allow once** at the bottom, **Reply instead…** under them |
| **Settings** | the computer button at the top of both tabs | Each paired computer and whether it is reached, with **Remove pairing…** for each, then **Add a computer**; notifications, quiet on this phone, theme, the version |
| **Add a computer** | Settings | The same three steps as Pairing, pushed over Settings, with Back. The computer it pairs joins the same lists |
| **New chat** (not in the prototype; approved, and built in #10436) | the button at the end of the Chats bar, only where the computer says a project takes a start | **Project**, only where two or more take one, a line saying the computer picks the persona and harness, and the composer at the bottom. The chat takes the screen's place once the computer lists it, so Back goes to Chats. See [New chat](#new-chat-what-was-decided) |
| **Pairing** | first start, or after the last pairing is removed | Three steps, Scan the code, the number to type on the computer, then Paired. **Try it with sample data** shows the app before pairing (#9773) |

### New chat: what was decided

The operator approved the New chat screen (#9914) as pictured in its pull request, and it merged in
#10436 on 2026-12-25. With it they decided:

- **Each phone may start twenty chats an hour.**
- **A chat started from a phone always runs in the sandbox**, and so do the tasks it hands out.

[The decision on starting a chat from a phone](adr/0135/2026-12-24-a-phone-starts-a-chat-on-its-first-message.md)
has the rest of its rules.

Two states hold on every screen:

- **Empty**: each list says what is true ("Nothing waits for you", "No chats on your computer
  yet") and, where it helps, what will make something show.
- **Out of reach**: a `Notice` under the title says the computer cannot be reached and how old
  what you see is, with **Try again**. Everything stays readable. Allow, Send and Stop are not
  offered; a deny or a reply is kept and sent when the computer is back (#9765). A chat, a task
  and a file's change say it in a `Notice` under their bar; an ask says it over its answers.
  With several computers it is said **per computer**, and only the ones out of reach lose Allow,
  Send and Stop (see [Several computers](#several-computers)).

## Navigation

- **A tab bar at the bottom** with two tabs, Inbox and Chats. Inbox shows how many asks wait,
  as a count on its icon. Each tab keeps its own stack of screens, so going to the other tab and
  back returns you where you were. Tapping the tab you are on goes back to its first screen.
- **The tab bar shows only on a tab's first screen.** A pushed screen (a chat, an ask, a file,
  Settings) takes the whole height, as Messages and Mail do. Why: the bottom of a pushed screen
  belongs to what you do there (the composer, Deny and Allow once), in reach of a thumb, and the
  tab bar over a composer cost 83 points of a conversation. Back and the edge swipe return to the
  tab, and with two tabs nothing is more than one step away. The count of waiting asks is seen
  again as soon as you go back.
- **Settings is not a tab.** It is a button with the computer's icon at the top end of both
  tabs' first screens, because it is visited rarely and the operator asked for two tabs. With
  several computers it stays one button ("Computers and settings"); it never becomes a picker,
  since every computer is shown at once.
- **Several computers add no tab and no screen to switch between.** The tabs stay two, and both
  show every computer. Add a computer is pushed from Settings.
- **A tab's first screen has a large title** (Inbox, Chats). When the list scrolls, the large
  title goes and the bar shows the small title. Other screens show only the small title.
- **Back is at the top start**, with the name of the screen it goes to ("‹ Chats", "‹ Inbox").
  When that name is longer than 12 characters (a chat's name), it says "‹ Back", as iOS does, so
  the title stays centred. **Swiping from the left edge goes back**, on every screen that has Back.
- **A pushed screen's title is in the bar, once.** A chat's bar has its name on one line and, under
  it, its state mark, its state and where it is ("Working · shop › checkout"). There is no second,
  large copy of the name in the page.
- **The tab bar** is 49 points over the 34-point safe area: an icon drawn 25 points across over
  10-point words, the count on the icon 20 points high. The room under the words is the home
  indicator's safe area, which iOS keeps clear: no tab fills it. The chosen tab and a pressed one are told by a
  capsule about the icon and words, 64 × 42 points, never by the whole of the tab (seen on an
  iPhone, 2026-12-23).
- **The bars do not grow past a point.** The navigation bar, with one line in it or two, and
  a chat's tabs are 44 points at every text size. The navigation bar's words stop at 19 points, the
  line under them at 15 and the tab bar's at 10, whatever the text size, as iOS's own bars do (iOS
  offers its large content viewer for them). The content takes the room the larger text needs.
- **A screen opened from somewhere else is pushed on the tab you are on**: an ask opened from a
  chat's conversation goes back to that chat. A notification opens its ask on the Inbox tab.
- **The keyboard and a screen reader**: opening a screen puts focus on its title; going back
  puts it on the row that opened it (as `app/src/phone/Phone.tsx` does today).
- **Where there is room** (an iPad, a phone turned sideways at large widths) the list and what
  it opened stand side by side, as `phone.css` already does at 45rem.

## Lists, rows and grouping

- **A row is the list family's `touch` row** (`List`, `ListRow`, at least 44 points), drawn as
  **one grid, the same on every list**: three columns, the mark, the name, the end.
  - The **mark** sits in a column as wide as the mark, centred on the name's first line.
  - The **name** takes the room left and ends in "…" when it is too long. It never wraps at the
    default size.
  - The **end** is the time alone. It never wraps and never shrinks; the name gives way to it.
  - **Badges go at the start of the line under the name** (Task waits, High risk), never beside
    the name, so a badge never cuts a name short.
  - The **line under the name** sits in the name's column, so every name and every line starts at
    the same x down the list. One or two lines, then "…". An ask's row has what it asks (two lines)
    and then where it is (one quiet line).
  - Nothing in a row can push another part onto a new line. The first round drew the row as a
    wrapping flex line, where a long name took a line of its own and left the mark alone above it
    and the time alone below; the grid makes that impossible.
- **Rows run edge to edge with hairline separators**, as iOS's plain lists do, by one rule: a
  separator over each chat but the first in its group, from the chats' names to the screen's
  edge. A chat and the tasks under it are one block, with no separator inside it. A list inside a page (who started a task, the chat that asks, a task
  in a conversation) is a rounded group on the raised ground instead.
- **No hover on a phone.** A row, a fold's line and a ghost button are washed only while pressed.
  The first round kept the desktop's hover fill, so a row stayed filled after a tap.
- **Margins are 16 points and do not grow with text size**; the gap between the mark and the name
  is 12. Marks, text and the room a line needs grow with it.
- **The mark is the chat mark family's** (`ChatMark`), the same eight Chat states, glyphs and
  colours as the window (ADR 0121). A state has a shape as well as a colour.
- **The name is the chat's own name**, as the window shows it (#9913). "Chat 134" is never a name.
- **The line under the name** is the last thing the chat did, in one or two lines; in search
  results it is where the chat is (project › workspace).
- **Grouping in Chats**: Project, then Workspace, then Chat, then Task; with two or more
  computers, **Computer** comes first (see [Several computers](#several-computers)).
  - With more than one project and no filter, each project is a section with its name over it.
  - **Each workspace is a group that folds** (`ListFoldSection`): its name, how many chats it
    holds, and the waiting colour when anything in it waits for you. What is folded is kept.
  - Chats that are in no workspace (at the project's root) are a group called "Not in a
    workspace".
  - **In a group, chats are in Chat state order** (waiting on you, stuck, failed, working,
    waiting on a chat, idle), then by when something last happened. Groups with something that
    waits for you come first (#9916).
  - **A task is under the chat that started it**, one column in: its mark stands exactly under
    its chat's name, and a thin guide runs down from the chat's mark and turns into each task's
    mark, as a tree's lines do. Every task lines up the same way on every row. The first round's
    corner arrow floated between lines at a different place on each row; it is gone. A chat whose
    task waits for you says "Task waits" at the start of its line, so a folded or long list still
    shows it.
  - **Tasks of tasks** are under the task that started them, folded into one line until it is
    pressed ([The whole tree](#the-whole-tree)).
  - **A workspace's line** has its twist in the marks' column and its name where the chats' names
    start, its count at the end, and stays at the top while its chats scroll under it.
  - **Done chats fold into one line** at the end of their group ("3 done", `ListRun`), its words
    where the names start, which opens them in place.
- **Search** looks in chat names, their last line, workspace and project names. Results are one
  flat list, waiting first, with where each chat is under its name. The project filter applies
  to search too.
- **Search** is the whole width; **the project filter** is a `Select` under it: All projects, or
  one. With two or more computers, **the computer filter** stands before it on the same line, and
  they stack when the text is too large for both.

## Several computers

The operator's decision of 2026-12-21: the phone works with several computers **all together**.
Nothing is chosen first; every list holds every paired computer. **With one computer paired there
is no computer level, no computer label and no computer filter**, and every screen is round two's.
Everything below holds only from two computers up.

- **One Inbox.** Asks, stuck or failed chats and finished work from every computer, in one list
  and in the same order as before (an ask ending soonest first). No section per computer: what
  waits matters more than where. **Each row names its computer** in the quiet line under it,
  first in the path: "Work laptop › api › auth". The tab bar's count is every computer's asks.
- **Chats: computer › project › workspace.** Each computer is a section headed by its name, in the
  heading role with the computer's icon, so it reads over a project's label. Under it, its
  projects as before (each named when the computer has more than one), each project's workspaces
  as groups that fold, what is folded kept per computer. Computers stay in the order they were
  paired, so the eye learns where each is; a computer with nothing yet says "No chats on it yet".
  The heading draws no line: the rows' separator stays the one rule.
- **The same repo on two computers is two projects**, one under each computer, since its chats
  run on one or the other. Where the project filter lists two projects of one name, each says its
  computer: "website (Work laptop)".
- **The computer filter** is a `Select` beside the project filter: All computers, or one. With
  one picked, the list is that computer's as if it were the only one (no computer heading), and
  the project filter lists only its projects. Search looks in computer names too, and its results
  say each chat's computer first in the line under its name.
- **Where a chat is** starts with its computer everywhere a path is said: a row in search and in
  the Inbox, the row at the top of an ask. **A chat's bar** has less room, so it says the computer
  and the workspace ("Studio Mac › checkout", or the project at the project's root) after the
  state mark, and the state's word is left to the mark (heard by a screen reader) and to the line
  over the composer; the full path ("Studio Mac › shop › checkout") is the second line at the top
  of the conversation. A task's bar is the same.
- **Out of reach, per computer.** The others keep working.
  - Under the tab's title, the standing line says which: "**Work laptop out of reach** · Studio
    Mac up to date", the one out of reach first and strong. It is not a `Notice` while any
    computer is reached, because most of the screen still works. When none is reached it is the
    trouble `Notice` as with one computer: "Can't reach your computers. You see what they showed
    12 min ago", with **Try again**.
  - In Chats, a quiet line under the computer's name: "Out of reach. You see what it showed 12
    min ago." Its chats stay, as it last showed them.
  - In the Inbox, a row from it starts its quiet line with "Out of reach · ". When none is reached
    the rows do not say it again; the `Notice` says it once.
  - A chat, a task or a file's change from it says it in the `Notice` under the bar, naming the
    computer ("Can't reach Studio Mac. This is the chat as it was 12 min ago."); the composer says
    "You can send a message when Studio Mac is back in reach".
  - **Answers and messages go only to a reached computer.** An ask from a computer out of reach
    offers Deny and Reply instead…, kept and sent when it is back, and no Allow once, as with one
    computer (#9765); an ask from a reached computer is answered at once. Stop and Send are the
    same.
- **Settings lists the computers.** One rounded group: each computer's name (strong), how it
  stands ("Reached · heard just now", "Out of reach · heard 12 min ago"), and **Remove pairing…**
  under it, the computers divided by the switches' hairline. Under the group, **Add a computer**.
  With one computer the group is headed "Your computer" and the note under it says another can be
  paired; with more, "Computers".
- **Remove pairing** names the computer ("Remove the pairing with Work laptop?") and says the
  others stay paired. A computer out of reach is forgotten here at once and removes the phone
  once it is back in reach (the link already handles a computer it cannot reach: `ios/README.md`,
  The live link). Removing the last pairing goes to Pairing, as before.
- **Add a computer** is the Pairing screen's three steps pushed over Settings (Back says "Back":
  the title is long), saying "On that computer" where first start says "On your computer". Paired,
  it says the new computer's chats join the same lists under its name.
- **Notifications** name the computer in their text only when two or more are paired, and open
  their screen as before.
- **Not drawn**, and decided here so it is not drawn twice: a picker of "the current computer"
  (the first round's idea in [How the layout grows](#how-the-layout-grows)); a section per
  computer in the Inbox; a computer's colour (it would compete with the workspace tint and the
  state colours); a computer level when one is paired.

## A chat

- **The top of a chat is small.** The bar (title, and the state line under it), then the three
  tabs, which stay while the chosen panel scrolls under them: about 100 points before the first
  message, where the first round took about 40% of the screen.
- **A conversation opens at its latest turn**, as every messaging app does, and follows what you
  send. Scrolling up reaches its start, where one small centred line says what the chat is ("Chat ·
  steward · Claude Code · started 2 tasks") and, for a task, one row says **Started by** and its
  chat's name, with a chevron: it opens that chat. The first round drew this as a large centred
  link in two lines.
- **Conversation** reads top to bottom: what you said, what the chat answered, the tasks it
  started (as rows that open them), asks (as cards with **Answer**), and its report. Where the
  words come from, per harness, is #9917's written decision; purlis does not parse a harness's
  output to decide anything, and a secret purlis handed out is masked by the home.
- **A message you send** shows at once. To a running chat it is marked "Sent · waits for the
  chat", and the line over the composer counts what waits ("Working · 2 queued");
  an idle chat takes it at once.
- **Changes**: how many files, lines added and taken away, against which branch, then one row per
  file. A file opens its diff. A file too large or binary says to open it on the computer.
- **Screen**: the chat's terminal as text, read only, following while the screen is open and
  never in the background (#9918, ADR 0139). Where the home could not mask it, the last screen is
  cleared and it says "This screen can't be shown here. Open it on your computer.", with "Try
  again". Where purlis may not know every secret the chat has shown, it says so in place of that, and
  to press **Show on phones** in Settings › You › This machine › Phones › Older chats on the
  computer. There is no "Try again" then: the screen comes by itself once that is pressed. The
  changes of such a chat say the same, with "Try again" to read them after it (#10585). When the link
  goes, or the app leaves the front, it stops, and starts again only when the person presses
  "Follow it again". "Show earlier lines" reads what scrolled off, up to 200 lines. The phone
  types nothing into a terminal today. **Type here**, drawn under
  [Fit to phone](#fit-to-phone), is step two of ADR 0139 (#10569), which is not built and waits for
  its own ruling.
- **The composer** stays at the bottom, over the home indicator's safe area, and rides on the
  keyboard when it is up.
  - **One line at rest, growing to five, then it scrolls.** A rounded box on the raised ground, in
    the interface font at the body size, "Message" in the quiet tier, no resize handle.
  - **Send is round, inside the box's end**, on its last line. The box's one line is as tall as
    Send is drawn (about 39 points with its edge, near what Messages' box is), so the words and the
    arrow share a centre. Each takes a press over 44 points, the rest of them in the room under the
    box. With nothing to send it stays where it is, drawn off (the sunken ground, the faint tier),
    so nothing moves when you start typing.
    Send and Stop keep the keyboard up; only leaving the composer lowers it.
  - Send needs Face ID or Touch ID.
  - A chat that has ended, or one out of reach, says so in place of the box.
- **The status line over the composer**, only while the chat runs, on one line: its mark, what it
  is doing and how many of your messages wait for it ("Working · 1 queued"), cut with "…" if it
  must be, and **Stop** at its end, a button with its words and a
  square. The line is 32 points tall, and Stop's 44 reach past it, above and below. Stop asks first, in an alert dialog whose Cancel holds the keyboard. The first round put
  Stop in the bar as an empty square with no words.

### Fit to phone

*Accepted by the operator on 2026-12-26, and not built. The decision and the case against it are
[ADR 0140](adr/0140-a-phone-may-fit-a-chats-terminal-to-its-width-while-it-is-open-there-and-the-computer-wins.md).
It replaces the earlier rule that a phone never resizes a terminal, for this case only. The build
waits: the new width goes through the host, and where a project's home runs is still being
discussed. Typing (**Type here**, the key bar and **Insert** below) is the phone's second step,
#10569. It is drawn here as the prototype had it, under the safeguards of ADR 0139 §3, and waits for
a ruling of its own.*

- **The Screen tab opens at the computer's width**, as now, and changes nothing there.
- **One line over the terminal** says whose width it has, with one button: "As wide as on Studio
  Mac" with **Fit to phone**, or "Fitted to this phone" with **Full width**.
- **Fitted, the terminal is as many columns as the phone shows** at the terminal's own text size,
  about 46 on a phone 390 points wide, and never fewer than 40. It scrolls up and down, not
  sideways. The rows stay the computer's, so the phone's keyboard never resizes it.
- **The computer's pane says so** in a line at its top: "Sized for Sam's iPhone", with **Use full
  size**.
- **While someone types at the computer** the phone has no fit, and its typing has ended. The line
  says "You're typing on Studio Mac", the key bar is gone, and **Fit to phone** and **Type here**
  are drawn as off. **Fit to phone** comes back 30 seconds after the last key there. The prototype
  held **Type here** back as long. ADR 0139 does not say that, so it is a proposal for #10569, to be
  settled with typing's ruling.
- **Type here** opens typing with Face ID, and **Done** ends it. It is off while the chat waits on
  an ask, which is answered on its own screen.
- **The key bar** is under the terminal while typing is open: Esc, Tab, Ctrl, the four arrows and
  Enter, each 44 points tall. Ctrl opens a short list: Ctrl+O, Ctrl+R, Ctrl+U and Ctrl+L, and never
  Ctrl+C or Ctrl+D. The four are drawn as off while the chat's prompt is not known to be empty, so
  none clears words typed at the computer, and a key that fails its test in a harness is not offered
  there ([ADR 0139, as amended](adr/0139/2026-12-26-the-key-bar-may-send-four-ctrl-keys.md)).
- **A line is written in a box first, then put in the terminal** with **Insert**. Enter is a press of
  its own, so the person sees the words on the screen before they are sent. Delete in an empty box
  is Backspace in the terminal.
- **The message box is not on this tab.** It stays on Conversation, and is the usual way to talk to
  a chat.

## A message that waits

*Accepted by the operator on 2026-12-27, and not built. The decision is
[ADR 0142](adr/0142-a-phones-message-waits-in-its-home-until-the-chat-can-take-it.md). Until it is
built, a message to a chat at work is refused.*

**A message sent to a chat at work waits, and the phone shows it between the status line and the box.**
It is not in the conversation until the chat has it, so the conversation keeps its true order.

- **One raised card holds what waits**, oldest first: a message's words on one line, *Waiting to send*
  with a clock under them, and **Cancel** at its end, 44 points tall. The box under it is empty and
  ready for the next message. The status line counts them, as today: "Working · 2 queued".
- **A message that was not sent** stays in the card with its words, why, and **Use again** and
  **Dismiss**. Where the chat has ended there is no box, so **Copy** stands in place of Use again.
- **Use again and Cancel put the words in the box**, on the phone that wrote them. Words already there
  are never written over: the others go after them.
- **Another phone's message** has its masked words, or *A message from another phone*, and Cancel. There
  Cancel only takes the message away. The phone that wrote it keeps the words, and is notified.
- **The why is the home's own sentence**, the one a message sent now is refused with.
- **The phone that sent it gets a notification when a message is not sent**, or when another device
  cancelled it, without its words. A press opens the chat, where the card says why.
- **At the largest text sizes** the card scrolls inside itself, and the box stays in view.
- **It is drawn with what is there**: Card, Button, and the status line's words. The list of waiting
  messages is the one new part.

| State | In the card | Under the box |
|---|---|---|
| **Queued** | Waiting to send · **Cancel** | Goes to the chat when it waits for you, within 4 hours. |
| Being sent | Sending, with no Cancel | |
| Several queued | the same, for each | They go together, in this order, when the chat waits for you. |
| Behind a question | the same | Answer the chat's question first. A message never answers it. |
| Held at the computer | the same | This chat has words not sent on your computer. Send or delete them there. |
| Out of reach | Waiting to send, with no Cancel | Your computer sends it when the chat waits for you, also while this phone is away. To cancel it, get back in reach first. |
| **Sent** | gone: it is in the conversation, "You · just now" | Sent. |
| **Not sent** | Not sent · the words · why · **Use again** · **Dismiss** | |
| Not known | Not known if it was sent · Your computer stopped while sending it. Look at the chat before you send it again. · **Copy** · **Dismiss** | |
| **Cancelled** | gone: the words are in the box | Cancelled. Nothing was sent. |
| Cancelled on another device | Cancelled on Studio Mac · the words · **Use again** · **Dismiss** | |
| Cancelled while being sent | Sending | Too late to cancel: it is being sent. |
| Cancelled too late | gone: it is in the conversation | Too late to cancel: the chat already has it. |

**Why a message was not sent**, where the gate has no sentence for it:

- *This chat ended before it could take the message.*
- *This chat was hibernated before it could take the message.*
- *This chat was started again before it could take the message.*
- *You stopped this chat before it could take the message.*
- *The chat didn't wait for you within 4 hours.*
- *The chat didn't take the message after three tries.*
- *This phone's key changed after you sent it.*
- *Your computer couldn't read the messages that waited.*

**Why one is refused at once**, with the words left in the box: *5 messages already wait for this chat.
Cancel one, or send this later.* Or: *50 messages already wait on this computer. Cancel one, or send
this later.*

**Stop** asks as today. With messages waiting it says: *The chat ends its run now, and your queued
messages are not sent. You can start it again on your computer.*

## The whole tree

**Built as drawn, waiting for the operator's look (2026-12-26).** The operator tried the app and asked
for two things: the full tree of chats, with everything past two levels folded, and, in an open
chat, a good view of the tasks under it at any depth, with a way to switch to one. The prototype and
its pictures are in #10539. "Task" stays the word for a chat another chat started to get a report
(`CONTEXT.md`).

**The home sends the whole tree**: `parent`, on every chat since protocol 1.4, at any depth, and the
page builds the tree from it (`treesOf`, `app/src/phone/grouped.ts`).

**A closed chat in the middle breaks the link.** The home lists open chats, so the tasks of a chat that
was closed have no `parent` and stand at the top. The window does the same, and says "asked by … (closed)".

### Chats: two levels open, the rest folded

- **Levels 1 and 2 are always drawn**: a chat, and the tasks it started.
- **A task with tasks of its own has a fold line under it**, a row of its own, 44 points tall: a twist,
  "5 tasks", and at its end how they stand. It counts everything inside, at every depth.
- **How they stand** is up to four counts, each with its Chat state's glyph: waiting on you, stuck,
  failed, working. The state's colour is on the glyph and not on the number, as every state is drawn
  in the window. Waiting on you is the filled pill, and a chat that waits is counted as that alone. A count of none is not drawn, and chats
  that wait, rest or are done are only in the total. A screen reader hears "5 tasks under Payment
  tests, 1 waiting on you, 1 failed, 2 working".
- **A press on the line unfolds one level**, in place. A task there with tasks of its own has its own
  fold line. A press on a chat's row opens the chat, as today.
- **Nothing unfolds by itself.** An ask deep inside changes the count on the line, "Task waits" on the
  chat at the top, and the workspace's colour. What is unfolded is kept while the app is open.
- **Order:** at every level, what waits on you or holds something that does comes first, then Chat
  state, then what moved last.
- **Each level is one step in**, with the guides there are now. **Four steps are drawn at most**, as in
  the window's tree, and two at the accessibility text sizes. Past that a row keeps the last step and
  its line starts with its level: "Level 6 · …". At the accessibility sizes the counts take a second line.
- **A task is listed under its chat whatever workspace it works in**, as in the window. Where that is
  another workspace, its line starts with "in receipts · ". It is listed once, and counts for the
  workspace it is drawn in.
- **Only a task is nested.** A handoff moved the work, so its chat stands at the top, as in the window.
- **Search** still gives one flat list, at any depth.

### An open chat: its tasks, and switching

- **The task line** stands between the bar and the tabs, 44 points, only on a chat that has tasks or
  is one. On a chat: "9 tasks" and the same counts. On a task: "In Order page · 1 task below", with
  the counts of what is below it.
- **It opens a sheet with the whole tree**, from the chat at the top, whichever chat you are in. So
  going up, down and across is the same act. The chat you are in is marked "You are here" and is in
  view. The rows are the Chats tab's, with one line under each name.
- **The sheet opens with these unfolded:** the way to where you are, that chat's own tasks, and the way
  to every chat that waits on you.
- **A press switches to that chat**: the sheet goes and the chat takes this one's place, on its
  Conversation. **Back still goes where it went before**, so five switches are not five steps back.
  Switching to the very chat this one was opened from goes back to it, so Back never shows one twice.
  A task opened from a conversation's own row is pushed, as today.
- **Words not sent are kept** for each chat while the app is open, so a switch loses nothing.
- **Out of reach**, the line and the sheet work on what was last read, under the same `Notice`.
- **On a wide screen** the sheet is the dialog family's own, over the chat.

### What it asks of the protocol

**Neither screen needs a new field, and none was added.** `parent`, `kind`, `chat_state`, `last` and
`line` are in 1.4, and `ask_chat` ties an ask to its chat. Two additions would make it better. Neither has a version number:
that is given by the order they merge in.

| Addition | On | Why |
|---|---|---|
| `chats_left_out`: how many chats the home did not send | `Snapshot`, and a change of its own | Saying "12 more chats on your computer" once the bound below cuts |
| `parent_name`: the name of the chat that started it, masked, where that chat is closed | `ChatShown`, and `ChatAbout` between window and host | Saying "Started by Order page (closed)" on a task that stands at the top |

### Bounds

| What | The bound |
|---|---|
| Depth | A dispatch goes at most 8 below the chat the person started (`dispatchlimits.rs`, `DEEPEST`), so 9 levels. The page walks any depth, lists each chat once and cuts a loop |
| Chats sent | 500 (`most_shown`, `crates/host/src/hosting/of_phones.rs`). First each chat that waits, may be stuck or failed, then what moved last, each only with every chat above it. An ask is always sent, whether or not its chat is |
| Text of a chat | A line is cut at 512 bytes; its name, its project's, workspace, persona, harness and branch at 256 |
| A snapshot | One frame, at most 4 MiB, on both ends. A larger one cannot be sent. 500 chats at their longest are about 1.4 MB, or 2.8 MB with every character escaped |
| Rows drawn | Only what is unfolded. The tree is worked out once for each snapshot |

### The reading rule

**Nothing unmasked reaches the phone, and this adds no way around that.** A task is a chat like any
other: its name and line are masked by the window before they are sent, and its conversation, changes
and screen are read through the same check. The counts come from Chat states, which are eight fixed
words. A task whose line cannot be masked is listed and counted with no line. `parent_name` would be
masked and cut as a chat's name is.

## Approvals use Face ID or Touch ID only

*Accepted by the operator on 2026-12-27, in
[ADR 0136's amendment of 2026-12-26](adr/0136/2026-12-26-approvals-use-face-id-only.md). Drawn by
`app/src/phone/Approvals.tsx`, with its stories.*

- **Allow once, Reply, Send, New chat and Remove pairing ask for Face ID, or for Touch ID on a phone
  that has that**, and never for the passcode in its place. The words name the one the phone has.
- **While it can't be used the phone is reading only.** Everything stays readable, and Deny, Stop and
  marks still work. The button that would sign is off, and one line says why and what to do: unlock
  the iPhone again, open Settings, pair again, or answer on your computer. Words already typed stay
  in the box.
- **A phone paired before this is offered one step**, "Approve with Face ID only", on the Inbox and
  in Settings, with the day after which it is reading only. Then it says that it waits for one press
  at the computer, in the window's list of phones.
- **An iPhone with neither set up** pairs as reading only, and says so before the code is scanned.
- **Where they stand.** On the Inbox and in Settings the step is a card. The line that says why the
  phone is reading only stands under the Inbox's title, beside the answers of an ask, under a chat's
  composer and under a new chat's. Its button is one of two: Open Settings, or Pair again.
- These states are drawn with the card, the line and the buttons the phone has already. None needs a
  new piece.

## Type sizes, and larger text

- **The phone uses the window's text roles** (`ui-text-title`, `-heading`, `-body`,
  `-secondary`, `-meta`, `-label`, `-code`), never sizes of its own. Every size in the window is
  in rem, so the phone sets one number: the root font size.
- **The root size follows the iPhone's text size (Dynamic Type).** The root is set so that the
  body role is the iPhone's body size: body 17 points at the default size, so the root is
  17 × 14 / 13 ≈ 18.3 px. The roles then land near iOS's own steps:

  | Role | Window (14 px root) | Phone, default text size | iOS's nearest style |
  |---|---|---|---|
  | large title (new, below) | — | 34 | Large Title |
  | title (`font-size.xl`, a chat's name) | 20 | 26 | Title 1 |
  | title | 16 | 21 | Title 3 |
  | heading | 14 | 18 | Headline |
  | body | 13 | 17 | Body |
  | secondary | 12 | 16 | Subheadline |
  | meta, label | 11 | 14 | Footnote |

  **As built (2026-12-26)**, it stops at body 28 points, the first accessibility size and the
  largest the stories hold the screens to; the larger ones are #9919's. The page itself never
  zooms, so this is how a person reads larger words.

- **One new role, the large title** (34 points at the default size, strong): the title of a
  tab's first screen. It is `font-size.xl` × 1.3, so it scales with the rest.
- **At larger text sizes a row has two layouts, chosen, never wrapped into:**
  - **Up to the larger sizes** (body 21 points in the prototype): the same grid; the name may take
    two lines before "…", and the end stays beside its first line.
  - **As built (2026-12-23), the accessibility sizes draw the first layout too**: the name takes
    two lines, and the mark and the time stay beside its first. What follows is the design's, not
    built.
  - **At the accessibility sizes** (body 28 points): the second layout. The mark and the whole
    name, in as many lines as it needs, on top; then the end (time, badges) on its own line; then
    the line under the name; all in the name's column. iOS switches at the same point (an
    accessibility text size), and the app keys on that, not on a width.
  - Buttons in a row wrap onto a second line. Rows grow taller; a touch target never gets
    smaller. #9919's test is the largest accessibility size.
- **Fonts**: the interface font is the iPhone's system font, which Dynamic Type and the
  system's own controls use; code and the terminal use the theme's monospace font.

## Touch targets and gestures

- **A press is shown, a hover is not** (see Lists).
- **Every target is at least 44 × 44 points**: the `touch` size of the button and list
  families, and the same for the tab bar, the navigation bar's buttons, a switch's row and a
  fold's line. The window's 24 px floor (WCAG 2.5.8) is the desktop's, not the phone's.
- **Answers sit at the bottom**, in reach of a thumb, and share the width (Deny and Allow once
  side by side, Allow once never drawn bigger or as primary: it keeps the `grants` look and its
  lock, ADR 0097 §6).
- **Gestures**, each with a button that does the same, as the list family already requires of a
  drag:
  - swipe from the left edge: Back;
  - pull down on a list: read again from the computer;
  - on an Inbox row, swipe left: **Mark seen**; on an ask, swipe right: **Snooze** (#9757). The
    row's long press opens the same actions as a menu. A snoozed ask can be snoozed for another
    time. **Until tomorrow** is 09:00 the next day or, chosen before 05:00, 09:00 the same day;
  - long press on a chat row: a menu with Open, Mark seen, and Stop chat….
- **No gesture answers an ask.** Allow is only ever on the ask's own screen, under its whole
  words, after Face ID or Touch ID.
- **Haptics** (#9919): a light tap when a fold opens or a swipe passes its point, a success tap
  when an answer is taken, a warning tap when it was not. Never on scrolling.

## Colour, themes and motion

- **Every colour is a theme token**, drawn by the families; the phone writes none. Light and dark
  follow the iPhone's setting unless Settings names a theme. Purlis and Purlis Classic, light,
  dark and more contrast, all hold, since they are the window's own themes.
- **Workspace colours** (the window's workspace tint) may mark a group's name later; the design
  does not depend on them.
- **Motion** uses the window's duration tokens: a pushed screen slides in, a sheet rises. Reduced
  motion turns them off, as the theme layer already does.

## Which families are used

| Where | Family or piece |
|---|---|
| every list, row and group | list (`List`, `ListRow`, `ListRowSection`, `ListFoldSection`, `ListFoldLine`, `ListRun`; `RowLead`, `RowLabel`, `RowTrail`, `RowBelow`), its `touch` row drawn as the phone's grid |
| a chat's state | chat mark (`ChatMark`) |
| counts, High risk, Waits | badge (`Count`, `Badge`) |
| every button, Back, Stop, Send | button (`Button`, `IconButton`, `touch` size) |
| search, the composer, a reply | field (`TextField type="search"`, `TextArea`; the composer is its `composer` shape, with Send at its `end`) |
| the project filter, the theme | select (`Select`) |
| Conversation · Changes · Screen | tabs (`PageTabs`) |
| an ask in a conversation, a report, Settings groups | card (`Card`, `CardTitle`, `Facts`, `Fact`) |
| Stop, Remove pairing | dialog (`AlertDialog`) |
| an open chat's tasks | dialog (`Dialog size="sheet"`) |
| out of reach | `Notice` (`app/src/Notice.tsx`) |
| empty lists | empty state (`EmptyState`) |
| switches in Settings | choice (`Switch`) |
| a chat's words | `ChatText` |

## New pieces this needs, and why

Each goes in its family under the family definition of done (`building-ui.md`, step 5), never
inline in a screen:

1. **A tab bar.** No family draws a bar of two or more places at the bottom of the screen. It is
   navigation between places, so it belongs to the tabs family as a new member, with a count on
   an icon, a `touch` size and the safe area under it.
2. **A `touch` size for the field and select families.** They have `sm`, `md` and `lg` (32 px)
   only; search, the message box and the filter need 44 points. The button and list families
   already have `touch`.
3. **A navigation bar with a large title** for the phone layout: Back with the name of the place
   it goes to, the small title, one or two buttons at the end, and the large title that gives way
   to it. It grows from `app/src/phone/Page.tsx`; it is layout, and its controls are the button
   family's.
4. **Swipe actions on a list row.** The list family has row menus and a drag that always has
   another way; a swipe that shows a row's actions is new behaviour for touch, with the same
   actions in the row's menu.
5. **A row one step in** (a task under its chat) in a list of rows that act: a `level` on
   `ListRow`, its mark under its parent's name and the guide drawn like the tree family's lines,
   and heard as part of the row ("Task").
6. **A bottom sheet** variant of the dialog family, for choices that come from the bottom on a
   phone (a reply, a snooze's length). The unlock itself is the iPhone's own prompt.
7. **A conversation turn**: what you said and what the chat answered, as a part of the message
   family or a family of its own, decided with #9917.
8. **The large title role**, above, in `app/src/primitives/text.css`.
9. **The phone's row grid** for the list family's `touch` size: the three columns and the line
   under the name in the name's column, the edge-to-edge separators from the name, and the second
   layout at accessibility sizes. Today a row is a flex line that wraps once it holds a line under
   its words; that is what put the first round's marks and times on lines of their own.
10. **Press, not hover, on touch**, for the list and button families: on a touch screen a row is
    washed only while pressed. In the app this keys on the pointer (`(hover: none)`), so the
    window keeps its hover.
11. **A composer** in the field family: the `strip` text area in a rounded box, one line growing to
    five, the end slot holding a round send button that keeps its place when off, and a status
    line over it. It keeps three slots empty for later (below).
12. **A bar title with a second line** (a chat's state and place), in the navigation bar of 3.
13. **A heading over a list's sections** (round three: a computer over its projects), in the
    heading role with an icon and, under it, an optional quiet line (out of reach). It is a level
    over `ListRowSection` and `ListFoldSection` in the list family, so its depth is heard, and it
    draws no separator of its own.

## What the home would send

What this design shows that the home does not send today (client protocol 1.3,
`crates/client-protocol`). These are proposals for a later protocol version; none is made here.
Each is optional on the wire, so an older home is still read, and the phone draws only what it
is sent.

| Addition | On | Why the design needs it |
|---|---|---|
| `workspace` and `workspace_name` | `ChatShown` | Grouping Chats by workspace. None for a chat at the project's root |
| `parent`: the id of the chat that started it | `ChatShown` | A task listed under its chat, and "Started by" on a chat |
| `kind`: `chat` or `task` | `ChatShown` | Saying "Task" on a row and to a screen reader |
| `chat_state`: one of the eight Chat states | `ChatShown` | The mark and the order of rows. Today `state` is only `running` or `ended` |
| `last`: when something last happened, in the home's time | `ChatShown` | The time at a row's end, and the order inside a state |
| `line`: its last line, masked, none where it could not be masked | `ChatShown` | The line under a row's name. Today only finished work has one (`FinishedShown::says`) |
| `persona` and `harness`: names | `ChatShown` | Who runs a chat, under its name |
| `branch`, and a count of files and lines changed | `ChatShown` | The Changes tab's count, without reading every chat's changes |
| `ask_chat`: the asking chat's id | `AskShown` | Opening the chat from an ask without matching by project and number |
| `projects`: each project's id and name | `Snapshot` | The project filter, including a project with no chat now |
| `starts`: whether a chat may be started in the project from the phone | `ProjectShown` | The New chat button, and which projects it offers (#9914). Built in 1.7 |
| `action`: the id of the action that started the chat | `ChatShown` | Opening the chat the phone started (#9914). Built in 1.7 |
| `home_name`: the computer's name, as the person named it there | `Snapshot`, and in pairing's last message so Paired can say it | "Can't reach Studio Mac", Settings, notifications; with several computers, every row's path, Chats' computer headings and the computer filter. `Snapshot::home` (the device id) already tells snapshots apart; the name is what is shown |
| a read of a chat's **conversation** | `Reads` | The Conversation tab (#9917): its turns, masked, from the source #9917 decides per harness |
| a watch of a chat's **screen**, and a read of its history | `Watch`, `Screen`, `Reads` | The Screen tab (#9913, #9918), only while it is open. Built in 1.6 |
| an `answered` outcome kept for an ask that went | `Snapshot` or `Acted` | Saying "You answered: Allowed once" in a conversation after the ask is gone |

Several computers need nothing more on the wire from a home: each home sends its own snapshot, and
the phone joins them. What it needs is on the phone's side, below.

## What several computers ask of the protocol and the link

None of this is made here; each is a change for its own pull request, with its record amended
first where one says "one".

- **The keys are ready; the link is not.** ADR 0136 §4 already gives a phone paired with two
  computers separate keys for each, and `Keys.swift` keeps a pairing per computer (`homes()` is a
  list; a new pairing takes the place only of that computer's). But `Linker.swift` links to
  `keys.homes().first` alone: one pinned home, one connection, one `Said` (`Linker.shared`).
- **One link per paired home.** `Linker` would hold a link for each pairing, each with its own
  retries, its own 30-second silence rule and its own reached or not, so one computer going away
  never stops another. ADR 0135 and ADR 0136 §3 and §6 are read again for this, and amended to
  say a phone may hold several links at once wherever they speak of one.
- **Pairing adds.** `Pairer.swift` and the page's pairing flow would start from Settings as well
  as from first start, and a pairing that pairs would join the list, never end another link.
- **What the page is handed** (`Said`: version, reached, snapshot) would be **one per home**,
  each with the home's id and name, and the time it was last heard (for "12 min ago"). The page
  joins them; Rust never merges two homes' views into one.
- **Ids are a home's own.** A chat's id, an ask's id and an action's id are unique only within
  their home (two homes may both have a chat "c1"). The page and the bridge would key everything
  by **(home, id)**: rows, routes, what is folded, an action waiting for its outcome, and a
  pushed screen, so Back finds the same chat after a refresh.
- **An action goes to its own home** and is signed for that home's key: the bridge's `act` and
  `unlock` take the home's id. An action kept for an unreached home waits for that home only.
- **Remove pairing** takes the home's id (`removeThisPhone` already takes one) and forgets that
  pairing alone; the others' links stay up.
- **Notifications** (#9767): a wake-up would carry which home woke it (its device id, never chat
  text), so the phone reads from that home and the notification names it when two or more are
  paired. One phone token may be registered with each home.
- **The client protocol** (`crates/client-protocol`) needs no new message for this, only
  `home_name` (above). Its version stays the home's own; a phone linked to two homes of
  different versions speaks each one's version on its own link, and draws for each only what that
  home sends.
- **Telling apart the same repo on two computers** needs nothing from the home: the phone keys a
  project by (home, project id), as it keys chats.

## How the layout grows

Each later feature has a place kept for it now, so adding it moves nothing that is there. None of
these is drawn in the prototype.

| Feature | Where it goes |
|---|---|
| **Attachments** (a photo, a file to a chat) | A slot at the composer's start, before the box: a round button the size of Send. In a conversation, an attachment is a turn of its own (a picture or a file row) in the same column as the words |
| **Voice** | The send slot: while the box is empty it shows a microphone in place of the off Send; as you type it turns to Send. One slot, never two buttons |
| **Slash commands, suggestions** | A row over the box, in the composer, where the status line is: suggestions push the status line up, never cover the conversation |
| **Model or mode** | A small chip at the start of the status line (or of that row when the chat is idle), opening a menu |
| **A queued message, a busy chat** | Already in: the status line counts what waits and offers Stop; a sent message says it waits |
| **Notifications** | A notification opens its screen pushed on the Inbox tab (an ask) or the Chats tab (a chat), so Back leads where it would by hand. Settings already holds the switches; a per-workspace choice would be a row there |
| **Several computers** | Designed in round three: [Several computers](#several-computers). All together, not a picker: one Inbox, a computer level over project in Chats, reach said per computer |
| **Search in a conversation** | A search button at the bar's end of a chat (the end is free now that Stop moved), opening a field under the bar that steps through matches, as Messages does |
| **More actions on a chat** (open on computer, mark seen) | A "…" menu at the bar's end, beside search, and the row's long press, which hold the same list |
| **iPad, sideways** | The list and the screen it opened side by side (as `phone.css` does at 45rem); the composer stays with the conversation's column |

## Round two: what changed

| The operator saw | Now |
|---|---|
| A status icon alone on a line, and the Waits badge and time on a line under the name | One row grid: mark, name with "…", time at the end, line under the name; badges never move anything |
| The task arrow floating between lines at a different x on each row | The task's mark under its chat's name, on a guide line from the chat's mark |
| One row kept a filled background | Rows are washed only while pressed |
| A tall box with a resize handle, a monospace look and a detached square Send | The composer: one line growing to five, round Send inside it, the app's font, off drawn clearly, room for what comes later |
| The chat's name twice | Once, in the bar, with its state and place under it |
| "Started by:" as a huge centred link | One small row at the conversation's start |
| Stop as an empty square | A Stop button with its words, on the status line over the composer |
| The tab bar on a chat, over the composer | The tab bar only on a tab's first screen |
| The header taking about 40% of the screen | About 100 points: the bar and the tabs; the panel scrolls, opening at the latest message |

The polish pass on every screen: margins of 16 points that do not grow with text, rows edge to edge
with separators from the name, workspace lines that stay at the top, bars that stop growing at the
larger sizes, the ask screen opening with the chat that asks as a row and the question in the title
role, Settings in groups with their notes under them, and empty states that say what will fill them.

## Round three: what changed

| The operator decided | Now |
|---|---|
| One Inbox across computers | One list from every computer, each row naming its computer first in its quiet line, only when two or more are paired |
| Chats grouped computer › project › workspace | A computer heading over its projects, folds as before; a computer filter beside the project filter; nothing of it with one computer |
| A computer out of reach said per computer | One standing line ("Work laptop out of reach · Studio Mac up to date"), a quiet line under its group in Chats, "Out of reach ·" on its Inbox rows, a `Notice` naming it on its chat, task and file screens; answers and messages only for reached ones |
| Settings lists computers | One group: each computer, how it stands, Remove pairing…; then Add a computer |
| Headers show the computer | An ask's chat row and search rows: the full path, computer first. A chat's and a task's bar: computer › workspace, the full path at the top of the conversation |

A file's change said nothing out of reach in round two; it now has the same `Notice` as a chat.
Out of reach was checked by eye on every screen this round, which round two did not do. The prototype's side
panel has a sample-data switch (one computer or two), a choice of which is out of reach, and two
more screens to jump to (a file's change, Add a computer).
