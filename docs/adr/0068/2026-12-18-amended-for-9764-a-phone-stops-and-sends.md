# Amended for #9764: a phone stops and sends, 2026-12-18

Amends ADR 0068 §5 as amended for #9758 ([a phone is let in by its record](2026-12-17-amended-for-9758-a-phone-is-let-in-by-its-record.md)),
which refused a start and a message from a phone as not done yet. A message is done now; a
start is not. The session protocol number below (1.117) is the next one free when this was
written. It builds on
[ADR 0135](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) §4 and
[ADR 0136](../0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md) §6.

## A start waits for the window to start it

- **A phone's `start` and `start_again` are still refused** as not done from a phone, and
  nothing is started. A chat the session host started by itself would be one no window knows:
  it would have no tab, a message to it would find no chat, and what it asks would wait where
  nobody sees it. A start from a phone will be the window's own start of the persona's chat,
  as a dispatched chat's is, in a later change that amends this decision again.

## A message, as the person's data

- **A phone's `send` reaches the chat the way the person's words in the window do**: the chat's
  own `UserPromptSubmit` hook hands it over, quoted as data inside purlis's fixed words, which
  say it came from the person's paired phone and that it approves nothing and answers no
  question. Nothing of it is ever typed into the chat's terminal. The window types purlis's own
  line to start the turn that takes it.
- **Only to a chat that waits for the person.** A chat at work, or showing a prompt, is sent
  nothing, since the turn it would reach is not the one the phone saw.
- **The host hands it to one window that holds the chat's project** (session protocol 1.117,
  `deliver_message`, answered `message_delivered`), the one that linked last. With none, it is
  refused and nothing is sent. A runner's host never says one: the relay drops it.
- **Only to the run the phone saw, and only at the turn it saw.** A chat's turns are counted by
  its own hooks, in the host's memory; a phone is shown the last as `turn` (client protocol 1.1),
  named by the life of the host's view, so a host started again never matches an old one. A
  message naming another run is `gone`, and one naming an earlier turn is `changed`. Only the
  chat's own harness is counted: a sub-agent's turns and a harness nested in the chat are not.
  A chat whose hooks purlis has never heard shows no `turn` and takes no message.
- **Never while the chat waits on an ask**, which a message would seem to answer: refused, by
  the host and again by the window.
- **Words a chat can take whole**: some, at most 4096 bytes, with no control character but a
  line's end, no mark that sets the direction of text, and no line or paragraph separator.
  Otherwise refused.
- **Done means the chat's hook has taken it.** A message the chat has not taken within 15
  seconds is taken back by the window and refused, so nothing kept only in the window's memory
  is said to be sent, and a phone may send it again as a new message. Where purlis's line for it
  is already typed, the turn that line starts runs all the same: the message is kept for that
  turn's hook and the phone is told the outcome is not known. A line no turn takes within the
  minute it is given has its message taken back.
- **A message whose outcome is not known keeps its chat from another.** Where the window's
  answer never comes, or its link goes first, the phone is told the outcome is not known, and
  the host refuses another message to that chat at the same turn for two minutes, past the
  longest the window holds one: the first may still arrive, and a message that did arrive has
  moved the turn on.
- **The chat is named by the id the host lists it by**, never by its own id (ADR 0066), which
  only the window keeps.
- **A message sent again is sent once**, by its id, as every action is (ADR 0135 §4).

## What is recorded

Each action is `phone.acted`, with its kind, its phone's device id and what it came to, as the
amendment of ADR 0136 for #9758 says. A stop says `stop` as its choice. A message is recorded
with the chat it went to, and never with its words.
