# Amended 2026-12-17: a chat resumes on the pool it ran on

Amends the amendments of 2026-10-21 and 2026-10-31 (draining runners). Issue #9798.

1. **Reopen on a finished task, and Resume or Reopen on an ended chat, start it where it last ran**,
   since its conversation is there. A dispatch's record says where (`ran_on` in
   `docs/plane-format.md`), and so does an ended chat's own. Where its workspace runs its chats by
   then decides nothing. The person's press is all it needs.
2. **A draining runner still starts no chat, a resumed one included.** A conversation still on one
   is carried to the pool's runner now, over the desktop, with the calls a chat's move uses, and
   the chat starts there. The session protocol does not change.
3. **Before it is carried**, the older runner must say that the chat's program has ended and that no
   work where the chat works is uncommitted, and its commits must have come home onto the branch the
   chat is sent on. The copy is read back from the new runner and compared. Each doubt refuses, in a
   sentence that names the pool, and nothing starts. Uncommitted work refuses because no fetch
   brings it, so the chat would go on without it. It is not lost: a draining runner stays while it
   holds work that is not on this machine (ADR 0089, amended 2026-11-07).
4. **A chat in a branch folder finds the carried conversation**: the runner that composes its start
   puts it where its harness looks for that folder.
5. **A record that does not say where its task ran is not guessed at.** It is reopened as before
   where this machine keeps no pool, or where the conversation is on this machine. Any other is
   refused.
6. **A harness whose conversations purlis can't carry** (Codex, opencode) is reopened on its pool
   while the pool has one runner. While an older one drains, which of the two has the conversation
   can't be told, so it is refused.
