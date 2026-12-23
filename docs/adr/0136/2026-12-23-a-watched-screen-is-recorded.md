# A watched screen is recorded, 2026-12-23

Amends [ADR 0136](../0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md)
§6, for #9918 (client protocol 1.6).

- **The home records that a phone watched a chat's terminal screen, and when**: `phone.watched` in
  the event log, with the phone, the chat and its run. It is written as the watch begins, and never
  holds anything the screen showed.
- **A watch ends as the phone is removed.** Its link ends then, and the end is taken before any
  screen that is ready, so a removed phone is sent no more.
- **There is still no terminal input.** §6's row holds as written: the client protocol has no such
  action, and a test names every frame and action a client may send.
