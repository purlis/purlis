# A conversation is read a page at a time, 2026-12-22

Amends [ADR 0135](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) §2, for
#10104 (client protocol 1.5).

- **A chat's conversation is a third thing read by id**, beside its report and its changes, by the
  same rule and answered the same ways. Where its text comes from is ADR 0138.
- **A read may name a page**, `before` or `after` an entry's id, and none is the newest. Only a
  conversation has pages; a page of anything else is refused.
- **It is never part of a snapshot or a change.** A client that shows a conversation reads again
  when the snapshot shows that the chat moved.
