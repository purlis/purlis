// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { agoSaid } from "../../ages";
import { sizeSaid } from "../../devices";
import { counted } from "../../dispatches";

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

/** The list heads (UI.8: Goes and Stays stay as list heads, R-395). */
export const GOES = "Goes";
export const STAYS = "Stays";
/** What becomes of a going folder's branch, said on its item. */
export const BRANCH_DELETED = "branch deleted";
export const BRANCH_KEPT = "branch kept";
/** Two reasons a folder stays, which the list offers its callers by name (UI.8). */
export const NOT_FINISHED = "Not finished";
export const ALREADY_FINISHED = "Already finished";
/** The mark on an item its caller says changed since the list opened, and what it means. */
export const CHANGED = "Changed";
export const CHANGED_SAID = "This changed since the list opened.";
/** Why the main button is unavailable: nothing goes, or the act's answer is out. */
export const NOTHING_GOES = "Nothing in this list can go.";
export const WAITING = "Waiting for the answer.";
/** A size slot's words while no figure is known. */
export const NOT_MEASURED_YET = "Not measured yet";
export const SIZE_UNKNOWN = "Size unknown";

/** `bytes` in the window's one way of saying a size (`devices.ts`), as `du` counts them. */
const bytesSaid = (bytes: number): string => sizeSaid(Math.round(bytes / 1000));

/**
 * **The summary** (R-361): "4 folders go, 28.0 GB back · 1 stays". While sizes are not
 * measured the figure is a floor, "at least 3.0 GB back · 2 not measured". With nothing staying
 * the part after "·" is not drawn, and with nothing going only what stays is: a count of zero is
 * never drawn.
 */
export function summarySaid({ goes, stays, bytes, unmeasured }: Counted): string {
  const parts: string[] = [];
  if (goes > 0) {
    const going = counted(goes, "folder goes", "folders go");
    const notMeasured = counted(unmeasured, "not measured", "not measured");
    // None of it measured: no figure at all, never "at least 0 B back".
    if (unmeasured >= goes) parts.push(going, notMeasured);
    else if (unmeasured > 0) parts.push(`${going}, at least ${bytesSaid(bytes)} back`, notMeasured);
    else parts.push(`${going}, ${bytesSaid(bytes)} back`);
  }
  if (stays > 0) parts.push(counted(stays, "stays", "stay"));
  return parts.join(" · ");
}

/** **The line under a list's seventh item**, `below` counting what is below the box (R-362). */
export const moreSaid = (below: number): string => `${below} more: scroll the list`;

/** The bytes a size is known to hold, or none. */
const knownBytes = (size: FolderSize): number | undefined =>
  size.state === "known" ? size.total : undefined;

/** **What goes, largest first**, sizes not known last in the order they were given (R-585). */
export function goesInOrder(goes: readonly Going[]): Going[] {
  return goes
    .map((one, at) => ({ one, at, bytes: knownBytes(one.size) }))
    .sort((a, b) => {
      if (a.bytes === undefined || b.bytes === undefined)
        return a.bytes === b.bytes ? a.at - b.at : a.bytes === undefined ? 1 : -1;
      return b.bytes - a.bytes || a.at - b.at;
    })
    .map(({ one }) => one);
}

/**
 * **A size slot's words** (R-585, D22.3): a quiet "—" named "Not measured yet"; "Size unknown"
 * with its cause, in the caller's words, as its tooltip; a known size, `du`'s figure and no
 * other; a stale one keeps its number and says when it was measured, in its tooltip and its
 * description, so a reader hears the age too.
 */
export function sizeWords(size: FolderSize, now: Date): SizeWords {
  switch (size.state) {
    case "not_measured":
      return { shown: "—", name: NOT_MEASURED_YET };
    case "failed":
      return { shown: SIZE_UNKNOWN, tip: size.why };
    case "known": {
      const shown = bytesSaid(size.total);
      if (!size.stale) return { shown };
      const measured = `Measured ${agoSaid(now.getTime() / 1000 - size.measured_at, now)}`;
      return { shown, tip: measured, description: measured };
    }
  }
}
