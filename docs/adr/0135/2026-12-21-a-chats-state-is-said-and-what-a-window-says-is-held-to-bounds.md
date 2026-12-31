# A chat's state is said, and what a window says is held to bounds, 2026-12-21

Amends [ADR 0135 as amended today](2026-12-21-the-snapshot-carries-what-the-chats-tab-needs.md),
for #10130. No new version: client protocol 1.4 and session protocol 1.121 already carry every
field.

- **The window says each chat's Chat state and when it came into it.** The one rule that picks a
  chat's state stays in the window's page (`shownState.ts`), which already works it out for All
  chats; the page hands the state, and when its chat clock saw the chat come into it, to the
  window's own process as they change (`phone_chat_states`, a command of the window's alone), and
  the summary carries them as `chat_state` and `last`. No second copy of the rule is written. A
  chat whose move the window did not see has no `last`.
- **A Chat state is one of eight words, or nothing.** The window keeps, and the host passes on,
  a state only as one of ADR 0121's eight keys (`needs`, `stuck`, `failed`, `working`, `waiting`,
  `idle`, `ended`, `cant-tell`). They are fixed words and a time, given for every listed chat as
  its board's state is, so no text reaches a phone that the rules for a read would not give.
- **The host bounds every string a window says of a chat** before a phone is sent it: the
  masked workspace name, the persona, the harness and the branch to 256 bytes, the line to 512,
  each cut at a character's edge with an ellipsis. A filed workspace name longer than that is
  not sent at all, since a cut one would name another workspace.
- **How much a branch changed stays unsaid.** The window keeps no count of it without reading
  the branch's whole change, so `changed` is not sent.
- **A phone is not sent an item it already holds.** A change of only what a phone's version
  leaves out (a 1.4 field, to a 1.3 phone; a mark of 1.3, to a 1.2 one) is not sent to that
  phone: cut to its version it is the chat, the ask or the marks it holds, and sent again it would
  reset when that ask was last shown to it, which an Allow is judged by.
