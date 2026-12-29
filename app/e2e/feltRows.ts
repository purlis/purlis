// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The five rows for what the operator feels** (#4744, rows L11 to L15 of the spec's budgets of
 * record), and how a run is held to each.
 *
 * `bench/felt.bench.ts` drives the window; this file only reads the numbers it took, so the
 * reading can be tested without an app (`switchTimes.ts` is split from `switching.ts` the same
 * way). Each limit is the one an existing row already holds the same thing to, named beside it.
 */

import type { SlowMoment } from "../src/bindings.ts";

/** A row held to a time at the p95 of its samples. */
export type Row = { id: string; budgetMs: number };

export const ROWS = {
  /**
   * L12: a switch to a chat that is not among the last {@link KEPT} shown and has just taken a
   * burst, with fifty chats busy, held to L2's tab switch.
   */
  switchAtFiftyBusy: { id: "L12", budgetMs: 100 },
  /** L13: a keystroke in the first second after a switch, held to L1's keystroke to screen. */
  echoAfterASwitch: { id: "L13", budgetMs: 50 },
  /** L14: the new-chat dialog's open, held to L2's: it opens at once (#4724, item 6). */
  dialogOpen: { id: "L14", budgetMs: 100 },
} as const satisfies Record<string, Row>;

/** L11: a frame this long is two at a 60 fps display, L4's 30 fps floor (`docs/spec.md`). */
export const FRAME_P95_MS = 33;

/**
 * The fewest samples a p95 is read from. Of fewer than forty the p95 is the worst sample, and a
 * row that says p95 would be holding the worst.
 */
export const P95_SAMPLES = 40;

/**
 * How many chats the window keeps the terminal of once shown (#4724, item 5), **with one chat to
 * a tab**, as this bench opens them. A tab of several panes is kept whole as it is left, however
 * many it has (`src/keptTerminals.ts`, #8820).
 */
export const KEPT = 3;

/** A target's burst, as `--loops` of the recorded corpus: the spec's 2 MB and 13 MB. */
export const BURSTS = { "2 MB": 16, "13 MB": 99 } as const;

/** One of L12's switches: what `target` is sent first, and the chats shown before going back. */
export type Switch = { target: number; loops: number; away: number[] };

/** The burst `target` is sent each time, as its harness is started with: 2 MB and 13 MB in turn. */
export function burstOf(target: number): number {
  return target % 2 === 0 ? BURSTS["2 MB"] : BURSTS["13 MB"];
}

/**
 * **L12's switches** (#4744): over `targets` chats in turn, each sent its burst ({@link burstOf})
 * and then left for {@link KEPT} of the `streaming` chats, so the switch back is to a chat whose
 * terminal is no longer kept and whose output arrived while it was hidden: the operator's switch
 * to a chat that was working, not back to the one just left. An even number of targets, so the
 * switches alternate 2 MB and 13 MB.
 */
export function switchPlan(samples: number, targets: number, streaming: number): Switch[] {
  if (targets <= KEPT) throw new Error(`${targets} targets: one would always be kept`);
  if (targets % 2 !== 0) throw new Error(`${targets} targets: the bursts would not alternate`);
  if (streaming < KEPT) throw new Error(`${streaming} streaming: too few to leave a target for`);
  return Array.from({ length: samples }, (_, n) => ({
    target: n % targets,
    loops: burstOf(n % targets),
    away: Array.from({ length: KEPT }, (_, i) => (n * KEPT + i) % streaming),
  }));
}

/** L11: a gap this long is a stall, as the slow log counts one (`src/slowLog.ts`, #4725). */
export const STALL_MS = 200;

function percentile(sorted: readonly number[], at: number): number {
  return sorted[Math.min(sorted.length - 1, Math.floor((at / 100) * sorted.length))];
}

/** A row's numbers and its verdict, as `tools/window-verdicts.mjs` prints them. */
export type Held = {
  budgetMs: number;
  samples: number;
  p50: number;
  p95: number;
  worst: number;
  met: boolean;
  samples_ms: number[];
};

/**
 * Holds `samples` to `row`: met when there are at least {@link P95_SAMPLES} and their p95 is
 * within its budget.
 */
export function heldTo(row: Row, samples: readonly number[]): Held {
  const sorted = [...samples].sort((a, b) => a - b);
  const p95 = percentile(sorted, 95);
  return {
    budgetMs: row.budgetMs,
    samples: sorted.length,
    p50: percentile(sorted, 50),
    p95,
    worst: sorted[sorted.length - 1],
    met: sorted.length >= P95_SAMPLES && p95 <= row.budgetMs,
    samples_ms: [...samples],
  };
}

/**
 * L11, frame time while twenty agents stream in the background: met when the p95 gap between
 * frames is within {@link FRAME_P95_MS} and no gap was a stall.
 */
export function frameTime(gapsMs: readonly number[]): {
  frames: number;
  p50Ms: number;
  p95Ms: number;
  longestMs: number;
  stalls: number;
  met: boolean;
} {
  const sorted = [...gapsMs].sort((a, b) => a - b);
  const p95Ms = percentile(sorted, 95);
  const stalls = sorted.filter((gap) => gap >= STALL_MS).length;
  return {
    frames: sorted.length,
    p50Ms: percentile(sorted, 50),
    p95Ms,
    longestMs: sorted[sorted.length - 1],
    stalls,
    met: sorted.length > 0 && p95Ms <= FRAME_P95_MS && stalls === 0,
  };
}

/** An answer of 1 s or longer, as the slow log wrote it down, and the phase it fell in. */
export type Late = { command: string; ms: number; hot: number; phase: string };

/** A stretch of the run that measured a row, in ms since the epoch: the bench's setup is not. */
export type Phase = { name: string; from: number; to: number };

/**
 * L15, no late answer while the rows were measured: read off the window's slow log
 * (`slow.jsonl`, #4725), which writes down every command answer of 1 s or longer and every stall
 * of 200 ms or longer. Only what was written inside one of `phases` counts: what the bench asked
 * to set a phase up (fifty chats started, a project opened) is not what the operator waits on. A
 * stall is evidence beside the row, counted and not judged: L11 holds the frames.
 *
 * @param log the file's text, or `undefined` where the window wrote none: not met, since a log
 *   that was never written says nothing about the answers (the bench makes a stall first, so a
 *   window that writes its log has one).
 */
export function lateAnswers(
  log: string | undefined,
  phases: readonly Phase[],
): { met: boolean; logWritten: boolean; answers: Late[]; stalls: number } {
  if (log === undefined) return { met: false, logWritten: false, answers: [], stalls: 0 };
  const answers: Late[] = [];
  let stalls = 0;
  for (const line of log.split("\n")) {
    let moment: { kind?: unknown; command?: unknown; ms?: unknown; at?: unknown; hot?: unknown };
    try {
      moment = JSON.parse(line) as typeof moment;
    } catch {
      // A line cut short by a write in progress, or the empty one after the last newline.
      continue;
    }
    const at = moment.at;
    if (typeof at !== "number") continue;
    const phase = phases.find(({ from, to }) => from <= at && at <= to);
    if (phase === undefined) continue;
    if (moment.kind === "stall") stalls += 1;
    if (moment.kind === "answer")
      answers.push({
        command: String(moment.command),
        ms: Number(moment.ms),
        hot: Number(moment.hot),
        phase: phase.name,
      });
  }
  return { met: answers.length === 0, logWritten: true, answers, stalls };
}

/**
 * L16: a frame this long is a freeze by the person's target (#7889, FS-G3 #7896): stricter than
 * L11's {@link STALL_MS}, which stays the row of record (ADR 0086, amended 2026-11-27).
 */
export const FREEZE_MS = 100;

/** One phase's frames, as `frames` took them since `watchFrames`: each gap, and the longest. */
export type Watched = { phase: string; gapsMs: readonly number[]; longestGapMs: number };

/** A phase's longest frame against {@link FREEZE_MS}. */
export type LongestFrame = { phase: string; frames: number; longestMs: number; met: boolean };

/**
 * **L16, the longest frame of each phase** (#7896): evidence only, so a miss is reported and the
 * run never fails for it. A phase met has drawn frames and none of {@link FREEZE_MS} or longer;
 * one that drew none measured nothing, and is not met.
 */
export function longestFrames(watched: readonly Watched[]): {
  evidence: true;
  budgetMs: number;
  met: boolean;
  phases: LongestFrame[];
} {
  const phases = watched.map(({ phase, gapsMs, longestGapMs }) => ({
    phase,
    frames: gapsMs.length,
    longestMs: longestGapMs,
    met: gapsMs.length > 0 && longestGapMs < FREEZE_MS,
  }));
  return {
    evidence: true,
    budgetMs: FREEZE_MS,
    met: phases.every((one) => one.met),
    phases,
  };
}

/** L17: what each command's reads are held to (#7889): its p50 and p99 stay under these. */
export const READ_BUDGET = { p50Ms: 50, p99Ms: 200 } as const;

/**
 * A summary row of the core's answers, as the slow log holds it (FS-M1a, #7893), with a time at
 * each end: the bindings allow `null` there, which JSON writes for a number it cannot hold.
 */
type AnswerSummary = Extract<SlowMoment, { kind: "answer_summary" }> & {
  at: number;
  since: number;
};

/** One command's answers over a summary, held to {@link READ_BUDGET}. */
export type CommandReads = {
  command: string;
  class: string;
  n: number;
  p50Ms: number;
  p99Ms: number;
  met: boolean;
};

/** What one summary row says, from `since` to `at` (ms since the epoch). */
export type Summary = { since: number; at: number; commands: CommandReads[] };

/**
 * What the bench's last take of the core's summary (`answer_summary_take`) answered: the
 * summary, `null` where no answer closed since the one before, or why the ask failed.
 */
export type Taken = { summary: unknown } | { trouble: string };

/** Whether `value` has every field of {@link AnswerSummary}, each of its type. */
function anAnswerSummary(value: unknown): value is AnswerSummary {
  if (typeof value !== "object" || value === null) return false;
  const { kind, at, since, commands } = value as Record<string, unknown>;
  return (
    kind === "answer_summary" &&
    typeof at === "number" &&
    typeof since === "number" &&
    Array.isArray(commands) &&
    commands.every((spread: unknown) => {
      if (typeof spread !== "object" || spread === null) return false;
      const one = spread as Record<string, unknown>;
      return (
        typeof one.command === "string" &&
        typeof one.class === "string" &&
        typeof one.n === "number" &&
        typeof one.p50_ms === "number" &&
        typeof one.p99_ms === "number"
      );
    })
  );
}

/** A line of the slow log, as the summary it holds, if it holds one. */
function aSummaryLine(line: string): AnswerSummary | undefined {
  try {
    const moment: unknown = JSON.parse(line);
    return anAnswerSummary(moment) ? moment : undefined;
  } catch {
    // A line cut short by a write in progress, or the empty one after the last newline.
    return undefined;
  }
}

/**
 * The bench's own command for taking the summary: a window read itself (`Class::Window`), so a
 * take would show in the summary it answers as a read of 1, the take measuring itself.
 */
const THE_TAKE = "answer_summary_take";

/** A summary's commands, each held to {@link READ_BUDGET}, but the take's own. */
function heldToTheBudget({ since, at, commands }: AnswerSummary): Summary {
  return {
    since,
    at,
    commands: commands
      .filter((spread) => spread.command !== THE_TAKE)
      .map((spread) => ({
        command: spread.command,
        class: spread.class,
        n: spread.n,
        p50Ms: spread.p50_ms,
        p99Ms: spread.p99_ms,
        met: spread.p50_ms < READ_BUDGET.p50Ms && spread.p99_ms < READ_BUDGET.p99Ms,
      })),
  };
}

/**
 * **L17, window reads** (#7896): each command's p50 and p99 from the core's own histogram
 * (FS-M1a), over the bench's phases alone. Evidence only: a miss is reported and the run never
 * fails for it.
 *
 * The bench takes the core's summary once at its start and throws it away, which starts the
 * count again there and leaves its setup out, and once more at its end (`taken`). An hour's
 * summary the core wrote to `slow.jsonl` in between counted from the start too, so it is read
 * beside the last take: each row counts from `since` to `at`, and the rows do not overlap.
 *
 * @param log the slow log's text, or `undefined` where none was written.
 * @param taken what the last take answered.
 * @param since when the first take was asked (ms since the epoch): a row counting from before it
 *   has the bench's setup in it, or is another run's, and is left out; a last take counting from
 *   before it (the first take having failed) leaves the run not measured. No summary at all is
 *   not met: the run measured no read (ADR 0086, amended 2026-11-27 and 2026-11-29).
 */
export function readTimes(
  log: string | undefined,
  taken: Taken,
  since: number,
): {
  evidence: true;
  budget: typeof READ_BUDGET;
  measured: boolean;
  met: boolean;
  summaries: Summary[];
  trouble?: string;
} {
  const found = (log?.split("\n") ?? [])
    .map(aSummaryLine)
    .filter((row): row is AnswerSummary => row !== undefined && row.since >= since);
  let trouble: string | undefined;
  if ("trouble" in taken) trouble = `the last summary was not taken: ${taken.trouble}`;
  else if (anAnswerSummary(taken.summary)) {
    // A first take that failed left the count running from the app's launch, setup included.
    if (taken.summary.since < since) trouble = "the last take counts from before the bench began";
    else found.push(taken.summary);
  } else if (taken.summary !== null)
    trouble = "the last take answered something other than a summary";
  const summaries = found.map(heldToTheBudget);
  const measured = summaries.length > 0 && trouble === undefined;
  return {
    evidence: true,
    budget: READ_BUDGET,
    measured,
    met: measured && summaries.every(({ commands }) => commands.every(({ met }) => met)),
    summaries,
    ...(trouble === undefined ? {} : { trouble }),
  };
}

/**
 * **The rows a run missed**, by name, for the spec to fail on: every row recorded with `met`
 * false, but an evidence row (`evidence: true`), whose miss is reported and never fails the run
 * (ADR 0086, amended 2026-10-04 and 2026-11-27).
 */
export function missedRows(results: Record<string, unknown>): string[] {
  return Object.entries(results)
    .filter(([, row]) => {
      const held = row as { met?: unknown; evidence?: unknown };
      return held.evidence !== true && held.met !== true;
    })
    .map(([name]) => name);
}
