# ADR 0086, amended: the fifty opens' guard is read against the machine's own reference (2026-12-02)

**Decided in #8516, by the chat that fixed it, for the person to confirm on the pull request.**
The scenario guard on the fifty opens (`app/e2e/openTimes.ts`, `specs/panes.e2e.ts`: the median
under 6,700 ms, the p90 under 8,000 ms, any one open under 20,000 ms) no longer promises those
numbers on any machine. On a GitHub-hosted runner it measures how much slower the machine ran a
fixed reference, timed in the same job, and reads the median and p90 against limits stretched by
that much. **On GitHub-hosted macOS that reading is evidence only until its basis is calibrated
(#8615)**: it is printed, and it never fails the job. Everywhere else the limits stay absolute and
gate, as before. Nothing else in this record moves.

**Why.** The guard is an absolute timing in CI with a 20% margin, which this record allows only
when the margin is many times the runner's noise, and a hosted macOS runner's speed is not. Twice
on 2026-12-02 (`main`'s runs 46553493467 and 46782893409) every one of the opens was slower,
medians 10.6 s and 7.1 to 7.6 s, with swap flat at 0 MB, and the next commit passed on the same
code. The swap rule (#7523) could not see it: the machine was slow, not short of memory. A red
`main` for the runner's speed teaches the repo to ignore the guard.

**What it holds now.**

- **The reference** is a Node process that hashes a fixed 1 MiB buffer forty times, timed seven
  times, its median taken (`machineReferenceMs`, `app/e2e/processes.ts`). It starts a process,
  loads a runtime and spends CPU, as an open does, and runs none of the app, so a slower start of
  the app does not slow it. It is timed **before the first open and again after the last**, and
  the machine is read by the quicker of the two: a start that leaves the app busy slows only the
  second, so it cannot excuse itself, and a runner stalled during one timing does not stretch the
  limits. Both times are printed.
- **The scale** is the reference over its basis for the platform (`REFERENCE_BASES`), never under
  1: a quick machine is held to the limits as they are. A slower start on the same machine still
  fails once the basis gates: 30% slower than the run the limits came from fails on a machine as
  fast as the basis, and on one 40% slower.
- **Too slow to judge.** A machine that ran the reference more than twice as slow as its basis is
  _inconclusive_, as a swapping runner already is. While GitHub-hosted macOS is evidence only,
  this cut-off decides nothing: it is printed as a flag on the machine
  (`over x2: too slow to judge`) and in the would-be verdict, so the runs that calibrate the basis
  also show whether 2 is the right cut-off.
- **A hang is never scaled.** One open over 20 s fails on any machine, evidence only or not, as
  does a run that timed nothing.
- **Only a GitHub-hosted runner is scaled.** The reference is read against a basis only where
  `RUNNER_ENVIRONMENT` is `github-hosted`. A self-hosted runner, whose hardware is fixed, a Mac
  run by hand, where the variable is unset, and Linux, which has no basis measured, keep the
  absolute limits, and a miss there fails. The benchmark Mac (the operator's M1 Max, the
  self-hosted runner of the 2026-11-27 amendment) does not run this spec today:
  `outcome-bars.yml` runs no specs.
- **Every verdict names the machine**: the runner's name, its image and version (or, where the
  runner names none, its `RUNNER_ENVIRONMENT`), the reference before and after, its basis and the
  scale, beside the open times, in a failure, a warning and the line a held run prints.

**Evidence only on GitHub-hosted macOS, until #8615.** No run had printed a reference before this,
so macOS's basis is a provisional value: the reference's 55 ms on an M4 Pro, times about 1.7 for
one Node thread on a hosted runner's M1, rounded up to 100 ms. A basis guessed too low would
stretch every run's limits and hide a regression; one guessed too high would leave the slow
machines red. So this follows §1's rule that **a new row's first five green runs on `main` measure
its noise before it gates**: on GitHub-hosted macOS each run prints its reference and the scale,
and its verdict against the scaled limits as the _would-be verdict_, beside the verdict against
the absolute ones. When either would not have held, the run says so in a `::warning::`
annotation; when both held, the line it prints names the basis as provisional. It is never red
there for its median or p90, and never silently green. #8615 sets the basis from those runs'
references and then lets the scaled verdict gate.

**§1's exception gains this row.** The list of timings §1's absolute exception covers (L5, L6, T1,
T2, E1, ADR 0079 §4's budgets) gains **the fifty opens' guard**: the median of fifty opens under
6,700 ms and their p90 under 8,000 ms, absolute on Linux and on self-hosted runners and, on
GitHub-hosted macOS, evidence only until #8615, then scaled by the machine's reference; and one
open under 20,000 ms, absolute everywhere.

**What was not chosen.** Timing a launch of the previous release as the reference measures the
same kind of work most closely, but needs that release's build in every scenario job and a second
window run of its own. A micro-benchmark gives the same answer to the question asked here, whether
the machine is slow, for about a second.
