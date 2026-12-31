# Amended 2026-12-29: what waits for a chat is read by no sandboxed chat

*Amends class 2 of
[ADR 0067](../0067-a-chat-runs-in-a-sandbox-charter-compiles-for-its-harness.md) as amended 2026-10-07
(D-T59-19), which left the folder readable where a harness's hooks run inside its sandbox (#10619).*

- **`<state>/handbacks/` is denied for reading, listing and writing to a sandboxed chat of every
  harness**, under every spelling of the state folder: the reports, and the messages in `said-<n>/`
  beside them.
- **A hook inside the sandbox is handed them by the app**, over the hook socket. For reports it asks
  `WaitingReports`, which names no folder: the app takes the chat's own, or its place's, from its own
  record of the chat whose token the line carries. For messages it asks `Messages`, as a chat on a
  pool's runner does.
- **The reader is judged first** ([ADR 0138](../0138-a-phones-conversation-is-built-from-what-purlis-hears-never-from-a-transcript.md)),
  by the very words that are handed over.
- **Nothing is taken by the answer.** The hook says what it has once it has printed it, as before.
- **Of what is kept for a place**, a chat is handed what waited there as it began. One that was resumed,
  or whose conversation its own arguments name, is handed none, and it waits for the next chat to start
  there.
- **With no app that answers**, a hook inside the sandbox is handed nothing, as before, and all of it
  waits for a turn the app answers.
- **Over an update** nothing is lost: the app answers the words an older hook asks in, and a hook whose
  app does not know the new word asks in the older ones, of a folder its chat may still read.

A hook outside the sandbox (Claude Code's own) reads the folder as it did.
