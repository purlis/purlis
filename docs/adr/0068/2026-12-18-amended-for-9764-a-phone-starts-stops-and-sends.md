# Amended for #9764: a phone starts, stops and sends, 2026-12-18

Amends ADR 0068 §5 as amended for #9758 ([a phone is let in by its record](2026-12-17-amended-for-9758-a-phone-is-let-in-by-its-record.md)),
which refused a start and a message from a phone as not done yet. The session protocol number
below (1.117) is the next one free when this was written. It builds on
[ADR 0135](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) §4 and
[ADR 0136](../0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md) §6.

## A start, by its names

- **A phone's `start` is composed by the host from its project, workspace and persona alone**,
  through the host's own start, as a start with no launch is (the amendment for #2171). Its run
  says it was started by `phone`. Nothing a phone sends names a program, a launch, an
  environment, a profile, a first message, a conversation or an opt-out of the sandbox.
- **Its profile is its persona's own**: the `profile:` the persona names, where this machine
  offers it and the person approved it, held to the project's `[dispatch.profiles]` and refused
  where its command switches the harness's prompts off, as a dispatched chat's is. Nobody on the
  computer sees it start, as nobody sees a dispatched chat start. A persona with no such profile
  is not started from a phone, and the phone is told to start it on the computer.
- **It runs only inside the sandbox.** A start that would run outside it is refused, whatever
  the project allows for a start made on the computer.
- **It needs a window that holds the project**, as an answer does: with none, it is refused and
  nothing is started.
- **It is refused while the kill switch is thrown**, as ADR 0135 §4 says.
- **A start sent again starts nothing more.** Its id is written before it is carried out, and a
  repeat is told what the first came to (ADR 0135 §4). The chat it made names the action in what
  a phone is shown (client protocol 1.1, `action`), so a phone that heard no answer finds the
  one chat it made. A host started again shows the chat without it.
- **Once begun, it is the person's chat.** A phone removed after its start began leaves the chat
  running (ADR 0136 §8).
- **Starting a stopped chat again** (`start_again`) is still refused as not done from a phone.

## A message, as the person's data

- **A phone's `send` reaches the chat the way the person's words in the window do**: the window
  keeps it for the chat's next turn, and the chat's own `UserPromptSubmit` hook hands it over,
  quoted as data inside purlis's fixed words, which say it came from the person's paired phone
  and that it approves nothing and answers no question. Nothing of it is ever typed into the
  chat's terminal. A chat waiting with nothing on its screen is typed purlis's own line to take
  it, as for any word left for it; a chat showing a prompt is typed nothing.
- **The host hands it to a window that holds the chat's project** (session protocol 1.117,
  `deliver_message`, answered `message_delivered`). With none, it is refused and nothing is
  sent. A runner's host never says one: the relay drops it.
- **Only to the run the phone saw, and only at the turn it saw.** A chat's turns are counted by
  its own hooks, in the host's memory; a phone is shown the last as `turn` (client protocol 1.1),
  named by the life of the host's view, so a host started again never matches an old one. A
  message naming another run is `gone`, and one naming an earlier turn is `changed`.
- **Never while the chat waits on an ask**, which a message would seem to answer: refused, by
  the host and again by the window.
- **Words a chat can take whole**: some, at most 4096 bytes, with no control character but a
  line's end. Otherwise refused.
- **Done means kept for the next turn**, not read: a chat that ends before its next turn never
  has it.
- **A message sent again is sent once**, by its id, as every action is (ADR 0135 §4).

## What is recorded

Each action is `phone.acted`, with its kind, its phone's device id and what it came to, as the
amendment of ADR 0136 for #9758 says. A stop says `stop` as its choice. A message is recorded
with the chat it went to, and never with its words.
