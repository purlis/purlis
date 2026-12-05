# Amendment (2026-12-05, #9069): a push to main runs only what the queue did not

The decision said "the main run stays as it is". It now stays, but it runs only what the merge
group's run of the same commit did not.

## Why

- **The push repeated the queue's run.** The queue merges by fast-forward, so a push to `main` is
  the commit whose merge group run just passed. Across 285 merges (2026-11-27 to 12-05), 94.7% of
  the push run's ubuntu minutes and all of its macOS minutes were jobs that had already passed in
  that merge group run. That is about 527 runner minutes a merge.
- **The pool is the limit, not the compute.** The account runs about 180 hosted jobs at once, of
  which 50 can be macOS. On 2026-12-04 the pool was full for 634 minutes, and push runs held about
  a fifth of it. That queue wait took back the 5 to 9 minutes that the job splits (#8849, #8882,
  #8873) had saved on a run's critical path. The research is in the workspace's
  `research/ci-runner-contention-2026-12-05.md`.

## The decision

**A push to main runs only the jobs in `ON_PUSH` in `tools/ci-push-jobs.mjs`, each listed with its
reason.** Every other job's `if:` starts with `github.event_name != 'push' &&`. A pull request's run
and a merge group's run are unchanged, and the tools' tests check that.

The push still runs these jobs:

- **`changes`.** The jobs below need it.
- **`queue-verdict`.** It fails unless each required check that the push skips passed in a merge
  group run of the same SHA. It asks only for checks the merge queue gates on: the ruleset's ten,
  held as `QUEUE_GATES`. The queue merges once those pass, and `stale-group` then cancels the rest
  of the group's run, so another check can read `cancelled` in a group that merged green. The tests
  fail when it would ask for a check outside `QUEUE_GATES`, or when the push skips a required
  check that is not in it.
  - `release.yml`'s gate and `tools/land.mjs` still read the push run's conclusion, so a dev build
    still waits for the whole commit's verdict (ADR 0042). Neither needed a change.
  - A commit that reached `main` without the queue has no merge group run, so its push run is red.
    This is on purpose: nothing ran its suites.
- **The builds that save `main`'s Rust caches.** Pull requests and merge groups restore them:
  `rust-build`, `rust-build-app`, `rust-build-app-e2e`, `lint`, `app` (both OSes), `parity` and
  `bench`. `deny` stays too: it takes about a minute and saves the cargo-deny tarball.
- **Both parity checks.** Once a group merges, `stale-group` cancels the rest of its run. That cut
  remote parity short in 117 of 285 merge group runs, so the push run is often the only full run of
  either parity check.
- **`bench-record`.** It writes `main`'s latency point for the commit.
- **The outcome bars' Linux leg** (`outcome-bars-linux` and the check it carries, `outcome bars
  (ubuntu-24.04)`). It is required but the queue does not gate on it, so a group can merge, and
  its run be cancelled, before it ends. The push runs it to the end, and saves its cache on
  `main`.

**The scenario jobs' caches are now the nightly run's to save.** The nightly runs on
`refs/heads/main`, so it saves every cache that `main` saves. `NIGHTLY_CACHES` names each job that
saves a cache on `main` but no longer runs on a push, with the reason a day-old cache is enough.
A test fails when a cache-saving job is in neither list.

## What it costs

- **A push run goes from about 600 runner minutes to about 200.** The research measured 153 at the
  median. On 2026-12-05 parity alone took 39 minutes, so the push run sits nearer 200.
  - It no longer runs on macOS except for one app build.
  - Keeping the outcome bars' Linux leg on the push adds one Linux scenario build to it (27
    minutes cold), the price of a check the queue does not wait for.
  - The research's replay of 2026-12-02 to 12-04 halves the mean wait for a job, and brings a ci
    run's p90 from about 91 minutes to about 56.
- **A flake that would show only on the push run goes unseen until the nightly.** Before, it turned
  `main` red.
- **Merge groups' macOS scenario legs restore a cache that can be a day old, and so can Linux's
  scenario parts and `stress.yml`.** They rebuild whatever crates moved since the nightly. sccache
  keeps the workspace's crates, and it also loses up to a day of them.
- **ci-health reads the Rust parts' annotations from green push runs.** A push run no longer has
  those parts, so the readings have to come from merge group runs. That is a follow-up.

## Not done here

- **`stale-group` still cancels a merged group's run.** Letting that run finish would run both
  parity checks twice for each merge, once in the group and once on the push, because the push
  keeps them. Parity can move off the push, with the group's run finishing it, only once parity is
  plainly required or plainly evidence. That is the open question in #9069.
- **Cancelling a superseded push run** (option (b) in the research) is not done here. Measure this
  change first.
