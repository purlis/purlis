# Amended for #9764: a phone starts, stops and sends, 2026-12-18

Amends ADR 0068 §5 as amended for #9758 ([a phone is let in by its record](2026-12-17-amended-for-9758-a-phone-is-let-in-by-its-record.md)),
which refused a start and a message from a phone as not done yet. It builds on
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

## What is recorded

Each action is `phone.acted`, with its kind, its phone's device id and what it came to, as the
amendment of ADR 0136 for #9758 says. A stop says `stop` as its choice.
