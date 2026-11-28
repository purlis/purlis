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

/** How many chats the window keeps the terminal of once shown (#4724, item 5). */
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

/** The gaps between the frames of one phase, as `watchFrames` and `frames` took them. */
export type Watched = { phase: string; gapsMs: readonly number[] };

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
  const phases = watched.map(({ phase, gapsMs }) => {
    const longestMs = gapsMs.reduce((longest, gap) => Math.max(longest, gap), 0);
    return {
      phase,
      frames: gapsMs.length,
      longestMs,
      met: gapsMs.length > 0 && longestMs < FREEZE_MS,
    };
  });
  return {
    evidence: true,
    budgetMs: FREEZE_MS,
    met: phases.every((one) => one.met),
    phases,
  };
}

/** L17: what each command's reads are held to (#7889): its p50 and p99 stay under these. */
export const READ_BUDGET = { p50Ms: 50, p99Ms: 200 } as const;

/** A summary row of the core's answers, as the slow log holds it (FS-M1a, #7893). */
type AnswerSummary = Extract<SlowMoment, { kind: "answer_summary" }>;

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

function anAnswerSummary(line: string): AnswerSummary | undefined {
  let moment: unknown;
  try {
    moment = JSON.parse(line);
  } catch {
    // A line cut short by a write in progress, or the empty one after the last newline.
    return undefined;
  }
  if (typeof moment !== "object" || moment === null) return undefined;
  const { kind, at, since, commands } = moment as Record<string, unknown>;
  if (kind !== "answer_summary" || typeof at !== "number" || typeof since !== "number")
    return undefined;
  if (!Array.isArray(commands)) return undefined;
  return moment as AnswerSummary;
}

/**
 * **L17, window reads** (#7896): each command's p50 and p99 from the core's own histogram, the
 * summary rows FS-M1a writes to `slow.jsonl` once an hour and as the app quits. Evidence only:
 * a miss is reported and the run never fails for it.
 *
 * The histogram counts every answer from the app's launch or its last hourly row to the quit,
 * the bench's setup with them; it is never cut at a phase, so a row reads the whole run.
 *
 * @param log the slow log's text after the app has quit, or `undefined` where none was written.
 * @param since when the bench began (ms since the epoch): a row written before it is another
 *   run's. No row at all is not met: the run measured no read (ADR 0086, amended 2026-11-27).
 */
export function readTimes(
  log: string | undefined,
  since: number,
): {
  evidence: true;
  budget: typeof READ_BUDGET;
  summaryWritten: boolean;
  met: boolean;
  summaries: Summary[];
} {
  const summaries: Summary[] = [];
  for (const line of log?.split("\n") ?? []) {
    const row = anAnswerSummary(line);
    if (row === undefined || row.at === null || row.at < since) continue;
    summaries.push({
      since: row.since ?? 0,
      at: row.at,
      commands: row.commands.map((spread) => ({
        command: spread.command,
        class: spread.class,
        n: spread.n,
        p50Ms: spread.p50_ms,
        p99Ms: spread.p99_ms,
        met: spread.p50_ms < READ_BUDGET.p50Ms && spread.p99_ms < READ_BUDGET.p99Ms,
      })),
    });
  }
  const summaryWritten = summaries.length > 0;
  return {
    evidence: true,
    budget: READ_BUDGET,
    summaryWritten,
    met: summaryWritten && summaries.every(({ commands }) => commands.every(({ met }) => met)),
    summaries,
  };
}
