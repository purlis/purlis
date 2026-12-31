# ADR 0086, amended: the disk guard scales with the disk (2026-12-27)

**Confirmed by the person on 2026-12-27** as D-DISK-7 in [`docs/disk.md`](../../disk.md). Built by #8347.

**Why.** The guard's numbers suited a big disk. On a small one they never let go: a disk of 50 GB was always low, and one of 20 GB could never reach the 20 GB at which a task waiting for disk resumes. Runners are often that small.

**What changes.** This replaces GL-15's two numbers (a warning under 20 GB, no new branch folder under 5 GB). Each limit is worked out from the size of the disk that holds the folders:

| Limit | Rule | On 1 TB | On 200 GB | On 100 GB | On 20 GB |
|---|---|---|---|---|---|
| Low: the disk is said to be low | the smaller of 50 GB and 25%, and never under 10% | 100 GB | 50 GB | 25 GB | 5 GB |
| Floor: a new task waits for disk | the smaller of 15 GB and 10% | 15 GB | 15 GB | 10 GB | 2 GB |
| Step: how far past a limit free space goes before it lets go | the smaller of 5 GB and 5% | 5 GB | 5 GB | 5 GB | 1 GB |

- A disk of 200 GB or more keeps the numbers it had in the code before this change.
- Low lets go at low plus a step. A waiting task resumes at the floor plus a step: 3 GB on a disk of 20 GB. The wait itself is #8208's.
- `sweep::Limits::on_disk` is the one place they are worked out. The numbers behind it are private to it, so no caller can use one without the disk's size.
- It stays a guard and not a budget: no job measures it.
