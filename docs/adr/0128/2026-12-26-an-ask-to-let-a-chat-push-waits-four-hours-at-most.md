# Amendment 2026-12-26: an ask to let a chat push waits 4 hours at most

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), and the amendment
of the same day that keeps these asks across a restart
(`2026-12-26-the-asks-to-let-a-chat-push-outlive-the-app.md`), which gave them no end.

## What was wrong

A *Let this chat push it* ask waited until it was answered or its chat ended. Once it outlived the
app, that could be days, with the chat that raised the ask waiting for a press. It could also end
twice: two presses in flight together each read the forge and each told the chat. And it could end
too early: a chat that was only waiting to start lost its ask as if it had ended.

## Decision

- **An ask goes 4 hours after it was raised**, the time a held act waits. It is wall clock, so a
  relaunch does not start it again. The chat that raised the ask is told once that nobody answered,
  and its next push of that branch says so as it raises the ask again.
- **No timer of its own.** It is ended wherever it is looked at: as the asks are listed, on a
  press and on the chat's next push. For a chat that is idle, the merge watch ends it, and so runs
  while a push ask waits too, every 30 seconds.
- **A press claims its ask before it reads the forge.** Another press meanwhile is refused, and the
  ask does not go unanswered under the first. If the ask went with its chat while the forge was
  read, the press records nothing.
- **A chat that is waiting to start is not gone.** Its asks and its Keep blocked stay in the file,
  listed to nobody, until it starts, when an ask past its 4 hours goes at once and the chat is told.
  If the person lets go of the chat, they go as they do where a chat ends.
- **A file that can't be read is told at one launch**, and is replaced by it.
