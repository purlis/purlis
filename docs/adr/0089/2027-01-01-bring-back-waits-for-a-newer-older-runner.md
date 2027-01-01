# Amended 2027-01-01: Bring back waits for a newer older runner, and a home not checked still waits for the person

*Decided in implementation, delegated, for #10831.* It settles the two ends left open by the
amendment of 2026-12-27,
[*purlis carries an older runner's conversations itself*](2026-12-27-purlis-carries-an-older-runners-conversations-itself.md)
(#10753). Neither end lost a conversation.

## 1. Bring back on an earlier older runner is refused while a newer one may hold later turns

Item 4 of that amendment has a look carry the newest older runner first, since a chat that moved on
with its pool has its later turns there. **Bring back conversations** had no such rule: pressed on
an earlier runner, it could put the older copy on the pool's runner first. The later turns then
differed from the file in their place, so they were not carried.

1. **The press is refused, and names the newer runner.** Nothing is stopped, held or copied.
2. **One rule for both.** The press asks the same function a look does (`newer_goes_first` in
   `pools.rs`), and says the same reason. It narrows item 4: a newer runner counts only while it may
   still hold conversations that were not carried. One whose conversations a look carried, or that
   held none, blocks neither, though it stays for other work or not checked. What was carried is
   kept in memory, so after a restart of the app the next look finds it again.
3. **The refusal is never a dead end.** It says what the person can do with the newer runner. One
   held is brought back or discarded in Devices. One not held goes by itself, or, where it is stuck,
   is let go in Devices or removed in Settings › Pools.
4. **Why it does not carry the newer one itself.** The newer runner may still have a chat on it, or
   hold work no fetch brought. Bring back stops and removes the runner it is pressed on, and a press
   on one runner must not do that to another.
5. **Discard is not held to it.** It copies nothing, so it cannot put an old copy first.

## 2. A home whose conversations are all carried, but whose work is unknown, waits for the person

A runner whose container was removed outside purlis may leave its home. Its conversations are
carried from there, and nothing can then say whether the home also holds work no fetch brought: a
stash, a commit on no branch, or a repository only there. Only the runner itself lists those, and it
has no container to run in.

**It stays "not checked" until the person lets it go in Devices**, as the
[amendment of 2026-11-07](2026-11-07-a-draining-runner-that-cannot-be-asked-is-kept-unchecked.md)
has it for a home with no conversation. That every conversation was carried changes nothing here.

**Why.** Safety rule 2 of [`docs/disk.md`](../../disk.md) says that what cannot be read is kept, and
rule 1 that work is never deleted to make room. Carried conversations say nothing of the work beside
them, so removing the home by itself could delete the only copy of somebody's work to save disk. The
cost of keeping it is its disk space and one press.

Such a home keeps no earlier older runner of its pool waiting: with its conversations carried, it
can hold no later turns that are only there.
