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
- **It runs in the sandbox or not at all.** A project's sandbox set to `off` is the person's choice
  at the computer, and a start from a phone does not take it.
- **The message is quoted as data** under purlis's own line, as a message from a phone is, so no
  word of it is read as an option or a command of the harness's.
- **The chat carries the action's id** (§2), so the phone opens the chat it started, also where
  the answer was lost. The host keeps that in memory: once it starts again the chat names no action.
- **The home says which projects take a start** (`starts`), so a phone offers it nowhere else, and a
  home or a window before these versions is never asked.
- **Once, as every action is.** A start whose end nobody knows is told as not known and is never
  tried again by the home. It is written in the event log with the phone, the action and the chat it
  started, and never with the message.
