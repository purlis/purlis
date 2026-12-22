# Amended 2026-12-21: a stopped draining runner whose home holds no conversation is woken and drained

*Ruled by the person, 2026-12-21 (#10093). The details below it were decided in implementation,
to be confirmed.* This changes how the amendment of 2026-11-02, *a draining runner found stopped
is held with its home*, treats a runner that is still stopped (items 3 and 7). It also changes
the amendment of 2026-11-07, *a draining runner that cannot be asked is kept unchecked*, item 2.
For draining runners only, it lifts *"a draining runner's poll still never wakes one"* (#2051).

**Why.** On the person's machine, each app update left the pool's old runner behind once the
runner had stopped. A VM crash, a Docker Desktop restart, or the runner suspending itself after
its pool's idle time while the app was quit is enough to stop it. Each one kept its container
and its home volume, which hold disk space and a copy of a sign-in. Nothing ever removed them
without the person's press.

**The ruling.** A stopped draining runner that is not held has its home read without being
started. If the home holds a chat's conversation, the runner is held, as before. If not, it is
woken and checked as a running one is, then drained. Runners already held stay the person's.

1. **What is read.** A draining runner a look finds stopped, not held, and not yet unpaired.
   This covers one that stopped before its drain began (after an update or a Replace), one that
   stopped during its drain, and a row from before `last_stop` was noted. Its home is read as the
   2026-11-02 amendment *a stopped runner's home is kept for its chats' conversations* reads it,
   items 1 and 2. A read that fails keeps the runner as it is until the next look.
2. **A home that holds a conversation holds the runner** (`held`), whatever stopped it. Only
   the person's Bring back or Discard ends the hold, as before.
3. **A home that holds none is woken.** purlis first notes the runner's last stop, as Docker
   says it now, as `last_stop`. So once the runner runs, a look asks it, and a stop after this
   holds it again. Its link then starts it, as a link to a suspended runner does
   (`ToARunner::of_kept_waking`, checked as it was made first). With nothing in its home for a
   stop to have ended, a woken runner's answer of no chat is proof enough.
4. **Woken, it is checked as any running one is**: work still owed a fetch keeps it, which is
   read before it is linked to; then come its chats, the work no fetch brings, and its
   successor's seed. Then it is drained as any other: unpaired, its sign-ins carried (ADR 0095),
   and its container removed with its home. A woken runner that still has a chat stays, and the
   next look asks it again.
5. **A runner that is not woken, or does not answer once woken, stays unchecked**, as the
   2026-11-07 amendment keeps one: until it runs again or the person lets it go in Devices.
6. **A held runner a link started again** stays held, as before. A runner whose container was
   removed outside purlis cannot be woken: it goes as the 2026-11-07 amendment, item 1, has it.
7. **When.** At each look: the first comes a minute after the app starts, again after each
   follow, and every five minutes after that, in the builds that look for updates on their own.
