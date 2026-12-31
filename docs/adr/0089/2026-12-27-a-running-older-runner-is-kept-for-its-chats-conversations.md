# Amended 2026-12-27: a draining runner that runs is kept for its chats' conversations too

*Asked for in #10737, as part of the plan for purlis's own disk (#10742). The details below were
decided in implementation, to be confirmed.* It changes item 1 of the amendment of 2026-11-02,
[*a stopped runner's home is kept for its chats' conversations*](2026-11-02-a-stopped-runners-home-is-kept-for-its-chats-conversations.md),
whose last sentence was: *"A runner that runs and answers that it has no chat goes as before: its
chats ended while it ran, so the person ended them."*

**Why.** A chat that ended is not one the person is done with. A closed chat can be opened again,
and its conversation is only in that runner's home. A chat left on an older runner had to be ended
and resumed at once (#10687), or its conversation went with the runner minutes later.

1. **A running one's home is read by the same rule.** Once a draining runner that runs says it has
   no chat, and before its drain removes it, its home is read as a stopped one's is (items 1 and 2
   there): by a short-lived container that mounts it read-only. A home that holds a conversation
   holds the runner (`held`), and one that can't be read keeps it as it is until a look reads it.
   One woken to be checked had its home read before its wake, and is not read twice.
2. **Work is asked for first.** Work still owed a fetch, and work no fetch brings, keep the runner
   as before, and only then is its home read. A held runner goes by Bring back or Discard, and
   neither names such work. Let it go names that work and no conversation, so where the home holds
   one too, the runner is held instead of removed.
3. **It is held as any other is**: the person brings its conversations back or discards them. The
   pool's runner is seeded with its code (#9359) as it is held, since no later look asks it.
   Its sign-ins stay with it until then, as
   [ADR 0095's amendment of 2026-12-25](../0095/2026-12-25-a-change-of-image-drains-an-idle-runner-at-once.md),
   item 4, has it for a runner held for its conversations. That is now the usual case after a change
   of a pool's runner, until purlis carries the conversations by itself (#10753).
4. **What is not told apart.** The read counts files and never says which chat each is of. So a
   conversation whose chat is closed, with no record of it left here, keeps the runner too, until
   the person discards it. So does one Resume already copied to the pool's runner, which leaves the
   older copy where it is: Bring back passes over a copy that is the same, and counts one as left
   behind once its chat went on. purlis removes less than it could here, never more.
5. **What waits longer for it.** A chat whose harness keeps its conversation in a way purlis can't
   carry (Codex, opencode) is not resumed on a pool while an older runner of it runs, since its
   conversation may be there. A runner held while it runs keeps that so until it suspends itself, or
   the person brings its conversations back or discards them.
