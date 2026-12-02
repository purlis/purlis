// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **How the fifty-sessions opening's times are judged** (#2157; `specs/panes.e2e.ts`).
 *
 * One New tab's time on a 3-core macOS runner is a noisy number: it is about 3.4 s there, and a
 * runner that swaps now and then takes 8 to 9 s for one open and not the next (2026-11-23: opens
 * 4, 6, 8 and 45 of four runs took 8,052 to 8,822 ms, on a `main` and a queue run that passed on
 * re-run). A line on every single open turned that noise into a red `main`, and the one failure
 * hid the rest of the file's results behind it. So the opens are judged as a set:
 *
 * - **the median** is what a start usually costs, and a start that got slower for every open
 *   moves it: this is the guard that catches a regression;
 * - **the p90** is what a bad open costs: a few slow opens pass, a run that is slow often does not;
 * - **a hang** is one open that took longer than any loaded runner explains, and fails alone.
 *
 * **A swapping runner is not judged on speed.** Each open records the runner (swap, free memory,
 * load; `judgeOpens`). When swap in use grew by more than `SWAP_GROWTH_MB` across the run, a
 * median or p90 over its limit is *inconclusive*, not red: the slowdown tracks the machine's
 * memory. A hang and an empty run fail regardless. The opens are timed with the cheap
 * `harnessesRunningCheaply` probe (250 ms), so the limits' basis (older runs, 100 ms probe with
 * two full `ps` listings) was, if anything, measured slower than what is read now.
 *
 * **A slow machine is not a slow start** (#8516). A GitHub-hosted macOS runner is a shared
 * virtual machine, and on some it runs everything slower, swap or not: main's runs 46553493467
 * and 46782893409 had every open slower (medians 10.6 and 7.1 to 7.6 s, swap flat at 0 MB) and
 * the next commit passed. So before the first open and after the last the job times a fixed
 * piece of work on the same machine (`machineReferenceMs` in `processes.ts`: a Node process
 * that hashes a fixed buffer), and the median and p90 limits stretch by how much slower the
 * quicker of the two ran than on the machines the limits were set on ({@link machineScale}).
 * The limits never tighten, a hang's limit never stretches, and a machine more than
 * {@link REFERENCE_MAX_SCALE} times slower is too slow to judge a start by: inconclusive, as a
 * swapping one is. Only a GitHub-hosted runner is scaled (`RUNNER_ENVIRONMENT`): a self-hosted
 * one, whose hardware is fixed, a local Mac, and Linux, with no basis measured, keep the limits
 * absolute, and those still go red.
 *
 * **Evidence only until the basis is calibrated** (#8615). The darwin basis is a provisional
 * value, not yet measured on a hosted runner, so on GitHub-hosted macOS the scaled verdict is
 * printed as the *would-be verdict*, beside the absolute one, as a warning, and never fails the
 * job: a new row's first runs measure its noise before it gates (ADR 0086 §1). A hang still
 * fails there, as everywhere.
 */

/** A start that is slower than this on its own is a hang, not load: it fails by its number. */
export const OPEN_HANG_MS = 20_000;
/**
 * What the median open stays under: the CI median plus 20% headroom, from measured runs, not a
 * guess (#7404's 5,000 was one, and failed twice). Basis: `main`, run 45144506452 (macos-latest,
 * part 2, job 137590652671), both attempts failed on the median alone, each open steady between
 * 4.6 and 7.4 s: attempt 1 median 5,586 ms (p90 6,797, slowest 7,387); attempt 2 median 5,545 ms
 * (p90 6,191, slowest 7,131). 5,586 x 1.2 = 6,703, so 6,700. The p90 (8,000) and the hang (20,000)
 * limits hold: the worst measured p90 is 6,797 and the worst open 7,387.
 */
export const OPEN_MEDIAN_MS = 6_700;
/**
 * What the p90 of the opens stays under: the old per-open ceiling. Of fifty opens, the four
 * slowest may pass it (nearest rank, so the fifth slowest is the p90).
 */
export const OPEN_P90_MS = 8_000;

/** The `fraction` of `samples` by nearest rank: the smallest sample that `fraction` are at or below. */
export function rank(samples: readonly number[], fraction: number): number {
  const ordered = [...samples].sort((a, b) => a - b);
  return ordered[Math.max(0, Math.ceil(ordered.length * fraction) - 1)];
}

/**
 * What the opens showed, and the sentence a failure carries; `null` when they hold. `scale`
 * stretches the median and p90 limits for a machine slower than the basis ({@link machineScale});
 * the hang's limit is the same on every machine.
 */
export function opensVerdict(samples: readonly number[], scale = 1): string | null {
  if (samples.length === 0) return "no open was timed, so none can be judged";
  const slowest = Math.max(...samples);
  const median = rank(samples, 0.5);
  const p90 = rank(samples, 0.9);
  const medianLimit = Math.round(OPEN_MEDIAN_MS * scale);
  const p90Limit = Math.round(OPEN_P90_MS * scale);
  const said =
    `over ${samples.length} opens: median ${median} ms (limit ${medianLimit}), ` +
    `p90 ${p90} ms (limit ${p90Limit}), slowest ${slowest} ms (hang at ${OPEN_HANG_MS}); ` +
    `each open: ${samples.join(", ")}`;
  if (slowest > OPEN_HANG_MS) return `an open hung, ${said}`;
  if (median > medianLimit) return `a start is slower than it was, ${said}`;
  if (p90 > p90Limit) return `too many opens were slow, ${said}`;
  return null;
}

/**
 * What the reference (`machineReferenceMs`, before the first open) takes on the machines the
 * limits were set on, per platform. **darwin, provisional (#8516):** GitHub's `macos-latest` is
 * a 3-core M1 virtual machine and printed no reference before this; the reference takes 55 ms
 * on an M4 Pro (2026-12-02, 53 to 56 ms over 14 rounds) and an M1 runs one Node thread about
 * 1.7 times slower, so 100 ms. Each run now prints its reference beside the open times
 * (`open times held; ...`, or the warning): set this from those lines' median once a week of
 * `main` has them, and only then drop `provisional`, so the scaled verdict gates (#8615). Until
 * then it serves only the would-be verdict a run prints.
 */
export const REFERENCE_BASES: Partial<Record<NodeJS.Platform, ReferenceBasis>> = {
  darwin: { ms: 100, provisional: true },
};

/** What the reference takes on the machines a platform's limits were set on. */
export interface ReferenceBasis {
  ms: number;
  /**
   * `true` until a week of `main`'s own references has set it (#8615). A machine read against a
   * provisional basis is judged **evidence only**: the scaled verdict is printed, never gated.
   */
  provisional: boolean;
}

/** A machine slower than its basis by more than this is too slow to judge a start by. */
export const REFERENCE_MAX_SCALE = 2;

/**
 * The basis the reference is read against, or `null` where the limits stay absolute: anywhere
 * but a GitHub-hosted runner (`RUNNER_ENVIRONMENT`, which GitHub sets to `github-hosted`), so a
 * self-hosted runner, whose hardware is fixed, and a local Mac, where it is unset; and a
 * platform with no basis measured.
 */
export function referenceBasis(
  platform: NodeJS.Platform,
  runnerEnvironment: string | undefined,
): ReferenceBasis | null {
  if (runnerEnvironment !== "github-hosted") return null;
  return REFERENCE_BASES[platform] ?? null;
}

/** The machine the opens ran on, as a failure names it. */
export interface Machine {
  /** The runner's name (`RUNNER_NAME`), or the host's. */
  name: string;
  /** The runner's image and its version (`ImageOS`, `ImageVersion`), or what stands for it. */
  image: string;
  /**
   * The reference's median time on this machine before the first open, in ms; `null` when it
   * could not be timed.
   */
  referenceBeforeMs: number | null;
  /** The same, timed again after the last open; `null` when it could not be timed. */
  referenceAfterMs: number | null;
  /** The reference's time on the machines the limits were set on; `null`: absolute limits. */
  basis: ReferenceBasis | null;
}

/**
 * How much slower `machine` ran the reference than its basis: the reference over the basis,
 * never under 1, so a quick machine is held to the limits as they are, and exactly 1 where the
 * limits are absolute (no basis, or no reference timed). Always a number: whether the machine
 * is too slow to judge by is {@link tooSlowToJudge}, read from it.
 */
export function machineScale(machine: Machine | null): number {
  const reference = machine === null ? null : referenceMs(machine);
  if (reference === null || machine?.basis == null) return 1;
  return Math.max(1, Math.round((reference / machine.basis.ms) * 100) / 100);
}

/**
 * The reference `machine` is read by: the quicker of its times before and after the opens, as
 * a runner's noise only ever slows work down; `null` when neither was timed.
 */
export function referenceMs(machine: Machine): number | null {
  const timed = [machine.referenceBeforeMs, machine.referenceAfterMs].filter(
    (ms): ms is number => ms !== null,
  );
  return timed.length === 0 ? null : Math.min(...timed);
}

/** Whether `machine` ran the reference more than {@link REFERENCE_MAX_SCALE} times slower. */
export function tooSlowToJudge(machine: Machine | null): boolean {
  return machineScale(machine) > REFERENCE_MAX_SCALE;
}

/** The one line a verdict says about the machine: its name, image, the reference and its basis. */
export function machineSummary(machine: Machine | null): string {
  if (machine === null) return "machine: not described";
  const ms = (time: number | null) => (time === null ? "not timed" : `${time} ms`);
  const reference =
    `${ms(referenceMs(machine))} (before ${ms(machine.referenceBeforeMs)}, ` +
    `after ${ms(machine.referenceAfterMs)};`;
  const provisional = machine.basis?.provisional ? ", provisional: evidence only (#8615)" : "";
  const basis =
    machine.basis === null
      ? "no basis, limits absolute"
      : `basis ${machine.basis.ms} ms${provisional}`;
  const slow = tooSlowToJudge(machine) ? `, over x${REFERENCE_MAX_SCALE}: too slow to judge` : "";
  return (
    `machine: ${machine.name}, image ${machine.image}, reference ${reference} ${basis}), ` +
    `limits x${machineScale(machine)}${slow}`
  );
}

/** What the runner looked like at one open: what a swapping machine shows and a slow product does not. */
export interface RunnerSample {
  /** Swap in use, in MB; `null` when the platform would not say. */
  swapMb: number | null;
  /** Free memory, in MB. */
  freeMb: number;
  /** The one-minute load average. */
  load: number;
}

/** One open: how long it took and the runner at that moment. */
export interface Open {
  ms: number;
  runner: RunnerSample | null;
}

/** Swap that grew by more than this across the run (MB) says the runner was swapping, not the product. */
export const SWAP_GROWTH_MB = 256;

/** `sysctl vm.swapusage` on macOS: "vm.swapusage: total = 2048.00M  used = 1180.25M  free = 867.75M ...". */
export function parseSwapUsedMb(text: string): number | null {
  const found = /used\s*=\s*([\d.]+)\s*([KMG])/i.exec(text);
  if (found === null) return null;
  const unit = { K: 1 / 1024, M: 1, G: 1024 }[found[2].toUpperCase() as "K" | "M" | "G"];
  return Math.round(Number.parseFloat(found[1]) * unit * 100) / 100;
}

/** Whether swap use grew across the opens by more than {@link SWAP_GROWTH_MB}. */
export function runnerWasSwapping(opens: readonly Open[], before: number | null = null): boolean {
  const swaps = (before === null ? [] : [before]).concat(
    opens.flatMap((open) => (open.runner?.swapMb == null ? [] : [open.runner.swapMb])),
  );
  return swaps.length >= 2 && Math.max(...swaps) - swaps[0] > SWAP_GROWTH_MB;
}

/** The one line a failing or inconclusive run prints about the runner. */
export function runnerSummary(opens: readonly Open[]): string {
  const seen = opens.flatMap((open) => (open.runner === null ? [] : [open.runner]));
  if (seen.length === 0) return "runner: not sampled";
  const first = seen[0];
  const last = seen[seen.length - 1];
  const swap = (r: RunnerSample) => (r.swapMb === null ? "n/a" : `${r.swapMb} MB`);
  return (
    `runner: swap ${swap(first)} -> ${swap(last)}, free memory ${first.freeMb} -> ${last.freeMb} MB, ` +
    `load ${first.load} -> ${last.load}`
  );
}

/**
 * How the opens fared: held, failed, too disturbed by the runner to say about speed, or
 * **evidence**: measured on a machine whose basis is provisional, where a verdict is printed
 * as a warning and never fails the job (#8615).
 */
export interface OpensJudgment {
  state: "held" | "failed" | "inconclusive" | "evidence";
  said: string | null;
}

/**
 * Judges the opens with the runner and the machine beside them. A hang fails always, as does an
 * opening that timed nothing. The median and p90 limits stretch by the machine's reference
 * ({@link machineScale}). Over them, the opens fail on a runner that was not swapping, and are
 * **inconclusive** on one that was, or on a machine too slow to judge: the slowdown then tracks
 * the machine, and a red `main` would blame the product for it.
 *
 * **Evidence only on a provisional basis** (#8615): there the verdict against the scaled limits
 * is printed as the *would-be verdict*, beside the verdict against the absolute ones, and the
 * opens are `evidence` when either would not have held. Never red, never silently green.
 */
export function judgeOpens(
  opens: readonly Open[],
  swapBefore: number | null = null,
  machine: Machine | null = null,
): OpensJudgment {
  const samples = opens.map((open) => open.ms);
  const tooSlow = tooSlowToJudge(machine);
  const gated = gate(opens, swapBefore, machine, tooSlow ? 1 : machineScale(machine), tooSlow);
  // By the numbers, not the message's words: a hang, or nothing timed, always fails.
  const hung = samples.length === 0 || Math.max(...samples) > OPEN_HANG_MS;
  if (!machine?.basis?.provisional || hung) return gated;
  const absolute = gate(opens, swapBefore, machine, 1, false);
  if (gated.state === "held" && absolute.state === "held") return gated;
  const word = { held: "held", failed: "FAIL", inconclusive: "inconclusive", evidence: "evidence" };
  return {
    state: "evidence",
    said:
      `evidence only, the basis is provisional (#8615), so not red: would-be verdict ` +
      `${word[gated.state]} against the scaled limits, absolute limits: ${word[absolute.state]}; ` +
      `${gated.said ?? absolute.said}`,
  };
}

/**
 * The verdict against the median and p90 limits stretched by `scale`, swap and machine beside
 * it; `tooSlow` makes a miss inconclusive, as a machine too slow to judge a start by.
 */
function gate(
  opens: readonly Open[],
  swapBefore: number | null,
  machine: Machine | null,
  scale: number,
  tooSlow: boolean,
): OpensJudgment {
  const samples = opens.map((open) => open.ms);
  const trouble = opensVerdict(samples, scale);
  if (trouble === null) return { state: "held", said: null };
  const said = `${trouble}; ${runnerSummary(opens)}; ${machineSummary(machine)}`;
  if (samples.length === 0 || Math.max(...samples) > OPEN_HANG_MS) {
    return { state: "failed", said };
  }
  if (tooSlow) {
    return {
      state: "inconclusive",
      said: `the machine was too slow to judge a start by: ${said}`,
    };
  }
  if (runnerWasSwapping(opens, swapBefore)) {
    return {
      state: "inconclusive",
      said: `the runner was swapping, so the open times say nothing about the app: ${said}`,
    };
  }
  return { state: "failed", said };
}
