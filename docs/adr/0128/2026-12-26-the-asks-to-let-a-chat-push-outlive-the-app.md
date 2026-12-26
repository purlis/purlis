# Amendment 2026-12-26: the asks to let a chat push outlive the app

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), and the amendment
that let the person let a chat push a branch it has no record of
(`2026-11-23-the-person-may-let-a-chat-push-a-branch-it-has-no-record-of.md`): its asks and its
Keep blocked answers were memory only.

## What was wrong

A *Let this chat push it* ask went with the app, or with the project's close, and nobody was told
(#10435). The chat went on waiting for a press on an ask no window showed, and its next push was
answered in the first one's words, as if that ask still waited. A Keep blocked was forgotten the
same way, so the person was asked again what they had answered.

## Decision

- **Both are kept in a file per project on this machine**, `push-asks/<project>.json` in the data
  home (`docs/plane-format.md`), by the chat's lasting id. It is written as an ask is raised or
  answered and as its chat ends, never as the project closes or the app quits.
- **A launch puts them back** once the project's chats are, each under its own chat. An ask whose
  chat did not come back is dropped, and the chat that asked for that task is told once; where no
  open chat did, the person gets an Update. A file that can't be read is told to each open chat.
- **A lost ask is said to be lost**: the chat's next push of that branch says so, once, as it
  raises the ask again.
- **A chat started again in its own place keeps both.** It is the same chat going on.
- **No chat may read or write the file.** Until now an Allow was honoured only for an ask this
  process raised. A restored ask rests on the file instead, so the sandbox denies the folder to
  every chat, as it does the requests in a merge queue. The press itself is unchanged: the
  window's alone, for an ask that waits, at the tip the forge shows the person then.

## Tier

Machine, device-bound.
