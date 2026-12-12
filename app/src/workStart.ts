// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { commands, type PlaneId } from "./bindings";

/**
 * **The Work view's outcome bar's one timer** (W8, #737; QA-16, V12): how long the person took
 * from opening a workspace's Work view (its tab drawn) to a chat started on one of its items
 * (`start_chat_on_item` answered with the chat).
 *
 * Written as a `work_start` line of the slow log (`slow.jsonl`, `purlis_core::slowlog`), under
 * that log's rules: on this machine, never sent by purlis, and never a chat's content. Copy
 * diagnostics copies the log's newest entries, these among them, into a report that leaves the
 * machine only where the person pastes it (`diagnostics.ts`), and a chat on this machine can read
 * the file (#9523). The line says how long and when, and the core adds the release; never which
 * item, workspace or project. `tools/work-start-bar.mjs` reads the median of each release from
 * it, a start over 30 min counted apart.
 *
 * An opening is counted once, by its first chat. One that ends with no chat started writes
 * nothing, and the next opening starts the timer again, as does the window focused again or the
 * view's project back in front (`WorkView.tsx`, #9523): time away from the window is not time
 * spent choosing. A refused start stops nothing. The view has no triaged state, so the bar counts
 * a start on any open item.
 */

/** When each workspace's Work view was last opened, by the monotonic clock, until a chat starts. */
const openedAt = new Map<string, number>();

const keyOf = (plane: PlaneId, workspace: string) => `${plane}\u0000${workspace}`;

/** The Work view of `workspace` is drawn: the timer starts, or starts again. */
export function workOpened(plane: PlaneId, workspace: string): void {
  openedAt.set(keyOf(plane, workspace), performance.now());
}

/** A chat started on an item of `workspace`: written, if its Work view's timer is running. */
export function workChatStarted(plane: PlaneId, workspace: string): void {
  const key = keyOf(plane, workspace);
  const from = openedAt.get(key);
  if (from === undefined) return;
  openedAt.delete(key);
  const ms = Math.round(performance.now() - from);
  // A log that cannot be written is let go, as a slow moment's is (`slowLog.ts`).
  void commands.recordSlow({ kind: "work_start", ms, at: Date.now() }).catch(() => {});
}

/** Forgets every opening: for tests, which share the module. */
export function forgetWorkOpenings(): void {
  openedAt.clear();
}
