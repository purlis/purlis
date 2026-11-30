// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

export const STALL_MS: number;
export const NAMED_SHARE: number;
export const STAMP: string;
export const CAUSES: readonly string[];

/** A stretch of a run, in ms since 1970, as `app/e2e/feltRows.ts` keeps them. */
export type Phase = { name: string; from: number; to: number };

/** One stall, named: `cause` null when nothing measured held half of it. */
export type NamedStall = {
  at: number;
  ms: number;
  phase: string | undefined;
  cause: string | null;
  shares: Record<string, number>;
  timeline: boolean;
  ref: string;
};

export type StallCauses = {
  stalls: number;
  named: Record<string, number>;
  unattributed: number;
  notMeasured: string[];
  rows: NamedStall[];
};

export function stallCauses(
  log: string,
  options?: { phases?: readonly Phase[]; timeline?: string },
): StallCauses;
export function causeLines(result: StallCauses): string[];
