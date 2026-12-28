# Amended 2026-12-27: purlis carries an older runner's conversations itself

*Ruled by the person, 2026-12-27 (D-DISK-10 in [`docs/disk.md`](../../disk.md)), and built in
#10753.* This changes the ruling of 2026-11-02 (#4633), *a stopped runner's home is kept for its
chats' conversations*, and item 2 of the amendment of 2026-12-21, *a stopped draining runner whose
home holds no conversation is woken and drained*, which rests on it.

**Why.** An older runner whose home held a conversation waited for the person to press **Bring back
conversations**, so it could stay for days, with its home's disk space and its sign-ins.

**The ruling.** After a pool update, purlis copies an older runner's conversations to the pool's
current runner by itself as the older one drains, as it already does for sign-ins. The person is
asked only about what could not be carried.

What stays of the 2026-11-02 ruling: a home that still holds a conversation is never removed by
itself, and Discard asks twice.

## How it is done

1. **When.** At the look that would have held the runner: no chat runs on it, asked again right
   before the copy, or its container is stopped or gone. An older runner with an open chat is left
   as it is.
2. **What is copied, and what counts.** The files **Bring back conversations** copies, by the same
   script, in a container of its own (`<runner>-carry`) with no network and the older home mounted
   read-only. Nothing is written through a link or over a file. A conversation counts as carried
   only once it is there and the same. A `.jsonl` transcript also counts where the one there
   *begins* with the whole of the older one, since its chat was resumed there and went on. Claude
   Code's memory of a folder is no conversation: where the two differ, the older one is put beside
   the new under a name of its own.
3. **The profile's place comes first.** A runner an update made keeps no profile until a chat starts
   on it, so the look first has it keep the pool's profiles whose conversations are waiting. One the
   person took off the pool, or that this machine no longer has, is not put back: its conversations
   stay, and the runner with them. A harness's own default folder is made where there is none.
4. **The newest older runner goes first.** While a pool has several, the conversations of an earlier
   one wait until the newer ones are gone. A chat that moved on with its pool has its later turns on
   the newer one, and an old copy would take their place.
5. **A carry removes nothing.** With none left, the runner is not held, and the same look checks it
   for work no fetch brings and drains it as any other, sign-ins included.
6. **A copy cut short changes nothing**, and the next look finishes it. After a second failure the
   looks wait longer each time, from ten minutes to four hours.
7. **What could not be carried holds the runner.** Devices names those chats and why: opencode's
   conversations, which only its own import reads; a runner a chat ran on, or may have, without the
   sandbox, which a runner made before 0.5.0 counts as, as for its sign-ins; runners that run as different users; a profile the pool's runner does not keep;
   something different in its place; or a copy that failed. A held runner is tried again on the same
   waits, so one that an earlier purlis held goes too. **Bring back conversations** tries at once.
8. **Remove by hand and Let it go carry first**, and ask about conversations only where some could
   not be.

**Its sign-ins still go with it.** A runner held for what could not be carried keeps its sign-ins
until it goes, so a pool can still ask for a sign-in while one is held.
