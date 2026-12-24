# A phone starts a chat on its first message, 2026-12-24

Amends [ADR 0135](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) §2 and §4,
for #9914. Client protocol 1.7 and session protocol 1.126.

- **A start may name a project and a first message, and nothing else** (`start_chat`). The home
  picks the rest: the project's default persona, that persona's harness profile or else the
  project's default one, and the project's own folder. The start that names a workspace and a persona
  stays in the protocol and stays refused until a phone has a screen for it.
- **It needs the phone's unlock**, and its signature covers the project and the message.
- **A window starts it, by the gates its own starts pass.** The host hands the start to one window
  that holds the project (`start_for_a_phone`), which answers with the chat's number
  (`phone_started`). With no such window it is refused. While every chat is stopped it is refused.
- **Nothing waits for a person who is not at the computer.** Where the window would wait for their
  answer, for the project's policy or for a harness profile not approved, the start is refused and
  the phone is told why.
- **It runs in the sandbox or not at all**, at its first start and at every later one. A sandbox set
  to `off`, by the person or by the project, is not read for it, and where the sandbox cannot be
  applied it is refused, also where another chat would start at the basic level without one. Its
  record says it came from a phone (`from_a_phone`), and so does the dispatch record of a task it
  asks for, so a relaunch, a restart, a wake and a Reopen read the sandbox as the first start did.
  The person may still restart it without the sandbox in the window, as any chat. Resuming its
  session record there starts a chat of the window's own.
- **What it asks for is held as it is.** A task or a handoff of such a chat, and of theirs in turn,
  carries `from_a_phone` on its own record: it runs in the sandbox, never below the project's own
  level, or is refused, at its first start and at every later one. That holds also where the person
  restarted the asking chat without the sandbox: its tasks start in it, and nobody is asked. A chat
  the person asks for from its tab in the window is the person's.
- **It is attended.** The person who started it reads it and answers its asks on the phone. A task it
  asks for is unattended, as any task is.
- **It runs with its harness's prompts on.** Words of its profile's command that switch them off are
  left out at every start, as for a chat another chat asked for, and its tab says so. On a pool's
  runner it starts on a profile that keeps the prompts on, and is refused on any other, with what to
  do.
- **A runner's sandbox counts.** Where a pool's runner composes the chat, this machine's want of a
  sandbox refuses nothing: the runner sandboxes every chat it starts, or refuses it.
- **A phone's starts are bounded**: two under way at once, five in a minute and twenty in an hour.
  One past that is refused with the reason. A start is under way until its window says its end, also
  once the phone was told its end is not known. Where the window's link ends first, the window says
  the end on its next link, by the action's id, and the start counts as under way for ten minutes
  more at most.
- **The message is quoted as data** under purlis's own line, as a message from a phone is, so no
  word of it is read as an option or a command of the harness's.
- **The chat carries the action's id** (§2), so the phone opens the chat it started, also where
  the answer was lost. The host keeps that in memory: once it starts again the chat names no action.
- **The home says which projects take a start** (`starts`), so a phone offers it nowhere else, and a
  home or a window before these versions is never asked.
- **Once, as every action is.** A start whose end nobody knows is told as not known and is never
  tried again by the home. It is written in the event log with the phone, the action and the chat it
  started, and never with the message. A start whose end the window says after its phone was told it
  is not known is written there too, started or not, with the same phone and action and never why. A
  chat this host ran is written by its id, also where it has ended by then. One on a pool's runner is
  written as started and `unnamed`.
