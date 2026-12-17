# A phone is let in by its record, 2026-12-17

Amends ADR 0068 §2 and §5, and ADR 0067 §5, for #9758, as
[ADR 0136](../0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md)
decides.

- **§5 gains a scope, `phone`.** It has no credential file, and the host's own socket refuses it:
  a phone is admitted only by the link key its handshake proved and its device key's signature,
  both checked against its **phone record** under the lock its removal takes. It speaks the client
  protocol (ADR 0135), not the session protocol, so no command of the session protocol is its.
- **What it did names it.** An answer of a phone is held, kept and written as `phone:<its device
  id>`, and each action of one is an event of its own naming that id.
- **§5's human scopes may see and remove phones.** The window and a terminal list the paired
  phones and remove one (session protocol 1.116). No other scope does, and neither command is
  passed to a runner.
- **A secret's ask is denied from a phone, and never allowed there.** This narrows no scope that
  was there before.
- **§2, the login item.** A paired phone is a reason the host runs on after the app quits, by the
  name in its record.
- **ADR 0067 §5, class 3** gains `phones.json`: a chat neither reads nor writes it.

What a phone may ask for and this version does not do yet is refused as such, with nothing done:
a reply, a message to a chat, starting a chat or starting one again, and a mark.
