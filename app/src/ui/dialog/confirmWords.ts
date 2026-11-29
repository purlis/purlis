// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the confirm list says** (#8118, R-361, R-420, R-585): its data, typed by hand to design
 * §7.1's `ConfirmList` until phase 2's F2 generates the binding, and its words, each one of
 * spec.md's Window copy rows whose owner is L4, word for word.
 */

/** A folder's size, as the sweep's measure holds it (design §7.1's `Size`). */
export type FolderSize =
  | { state: "not_measured" }
  | { state: "failed"; why: string }
  | { state: "known"; total: number; measured_at: number; stale: boolean };

/** What becomes of a going folder's branch. */
export type BranchFate = "deleted" | "kept";

/** A folder that goes. */
export interface Going {
  id: string;
  name: string;
  repo: string;
  branch: BranchFate;
  size: FolderSize;
  changed?: boolean;
  group?: string;
}

/** A folder that stays, with its reason. */
export interface Staying {
  id: string;
  name: string;
  repo: string;
  reason: string;
  changed?: boolean;
  group?: string;
}

/** The counts and bytes the summary is built from. */
export interface Counted {
  goes: number;
  stays: number;
  bytes: number;
  unmeasured: number;
}

/** What a size slot draws and says. */
export interface SizeWords {
  shown: string;
  name?: string;
  tip?: string;
  description?: string;
}

export function summarySaid(_counted: Counted): string {
  return "";
}

export function moreSaid(_below: number): string {
  return "";
}

export function goesInOrder(goes: readonly Going[]): Going[] {
  return [...goes];
}

export function sizeWords(_size: FolderSize, _now: Date): SizeWords {
  return { shown: "" };
}

/** A staying folder's reasons the list offers its callers by name (UI.8). */
export const NOT_FINISHED = "";
export const ALREADY_FINISHED = "";
export const GOES = "";
export const STAYS = "";
export const BRANCH_DELETED = "";
export const BRANCH_KEPT = "";
export const CHANGED = "";
export const CHANGED_SAID = "";
export const NOTHING_GOES = "";
export const WAITING = "";
export const NOT_MEASURED_YET = "";
export const SIZE_UNKNOWN = "";
