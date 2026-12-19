# ADR 0086, amended: macOS search at scale runs nightly, and T1 is measured on the local disk (2026-12-18)

**Decided in #9805 (PR #9848).** `stress.yml` never ended green on `main`. Two jobs caused it, and neither failure was about purlis's own cost.

**Search at scale on macOS.** From 2026-12-09 it was cancelled at its 40-minute limit on nearly every push and measured nothing.
- Every job started with "No cache found", and a cancelled job saves no cache.
- On the same commit and image, the release build took 10 minutes on one runner and more than 38 on another (run 49802662592).
- Even the faster runner needed 32 minutes at 300,000 files.
- A timed-out job ends `cancelled`, which `continue-on-error` does not cover, so the whole run ended cancelled.

**What changes:**
- G2–G4's evidence on macOS is taken nightly and on dispatch, with 90 minutes, as *fifty tabs* already is.
- Ubuntu still measures on every merge.
- The rows, their budgets and their release-absolute run on the operator's machine are unchanged.

**T1, event log throughput (L5).** In 586 runs on `main` from 2026-11-26 to 2026-12-18, 96 failed, each on the same code as passing neighbours. Of their 1,758 rounds:
- two thirds had a write p95 under 10 ms;
- a quarter had one over 50 ms, up to 4 s;
- the first round was slow most often (44% of runs).

The logs were written under `/tmp`, on the network-attached OS disk that had just taken the build's `target/`.

**What changes:**
- The test binary is built and flushed to disk (`sync`) before anything is timed.
- The logs go to the runner's local resource disk (`/mnt`).
- The disk's dirty and writeback state is logged, so a stall that remains can be read from the run.
- L5's 50 ms budget is unchanged.
- Whether this is enough is read from the first runs after merge. If T1 still stalls there, #9805 reopens.
