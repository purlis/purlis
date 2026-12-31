# A chat's screen is watched, 2026-12-23

Amends [ADR 0135](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) §2 and §6,
for #9918 (client protocol 1.6). What is shown and how it is masked is
[ADR 0139](../0139-a-conversation-is-one-channel-any-client-draws-and-a-phone-sees-a-chats-terminal-as-masked-text.md)
§2.

- **A watched screen is a third thing a client is sent**, beside the snapshot and what it reads by
  id. A client watches one chat's terminal screen at a time, `Watch { id, chat, run }`, and each
  `Screen` it is sent is the whole screen in place of the one before. It is never part of a
  snapshot or a change, and has no revision.
- **It is the one stream with nothing to catch up on.** What a slow link has not been sent is
  replaced by the newest, never queued. `n` counts the screens sent.
- **A watch goes with its link** and is not resumed on the next: the client asks again, when the
  person does.
- **What scrolled off the screen is a read**, `history`, a page at a time: `before` counts rows up
  from the screen, so output that comes between two reads can move a page's rows. `after` is
  refused.
- **A home before 1.6 is never sent a watch or a read of the history**: it could not read the
  frame and would end the link. A client before 1.6 is never sent a screen: its watch is passed
  over, and its read of the history is refused.
- **Watching is not an action.** It changes nothing on the home, carries no signature and needs no
  unlock, as a read does not. No frame and no action of the protocol types into a terminal.
