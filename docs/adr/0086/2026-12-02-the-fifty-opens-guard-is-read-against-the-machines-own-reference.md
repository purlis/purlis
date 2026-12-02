# ADR 0086, amended: the fifty opens' guard is read against the machine's own reference (2026-12-02)

**Decided in #8516, by the chat that fixed it, for the person to confirm on the pull request.**
The scenario guard on the fifty opens (`app/e2e/openTimes.ts`, `specs/panes.e2e.ts`: the median
under 6,700 ms, the p90 under 8,000 ms, any one open under 20,000 ms) no longer promises those
numbers on any machine. On a GitHub-hosted runner it promises them **for a machine as fast as the
one they were measured on**, and stretches the median and p90 limits by how much slower this
machine ran a fixed reference, timed in the same job just before the first open. Nothing else in
this record moves.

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
  the app does not slow it. It is taken before the fifty opens, so a start that leaves the app busy
  cannot excuse itself.
- **The scale** is the reference over its basis for the platform (`REFERENCE_BASIS_MS`), never under
  1: a quick machine is held to the limits as they are. A slower start on the same machine still
  fails: 30% slower than the run the limits came from fails on a machine as fast as the basis, and
  on one 40% slower.
- **Too slow to judge.** A machine that ran the reference more than twice as slow as its basis is
  _inconclusive_, a warning and not red, as a swapping runner already is.
- **A hang is never scaled.** One open over 20 s fails on any machine, as does a run that timed
  nothing.
- **Absolute where the hardware is fixed or no basis was measured.** A self-hosted runner
  (`RUNNER_ENVIRONMENT=self-hosted`, the benchmark Mac) and Linux keep the absolute limits. The
  Max does not run this spec today (`outcome-bars.yml` runs no specs).
- **Every verdict names the machine**: the runner's name, its image and version, the reference, its
  basis and the scale, beside the open times, in a failure and in the line a held run prints.

**The basis is provisional.** No run had printed a reference before this. macOS's 100 ms is the
reference's 55 ms on an M4 Pro, times about 1.7 for one Node thread on a hosted runner's M1, rounded
up. A basis set too high only judges a slow machine by the absolute limits, as before; one set too
low stretches every run's limits, so it errs high. Once a week of `main` has printed its reference
(`open times held; ...`), the basis is set to their median.

**What was not chosen.** Timing a launch of the previous release as the reference measures the
same kind of work most closely, but needs that release's build in every scenario job and a second
window run of its own. A micro-benchmark gives the same answer to the question asked here, whether
the machine is slow, for about a second.
