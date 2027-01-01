// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { commands, type MergeShown, type Shown } from "./bindings";
import { asksMoved } from "./asks";

/**
 * **The question a high-risk ask's confirmation is asked of** (Q242, Q268): the ask, the
 * sentence it asks once more, and what its answer is bound to. A confirmation holds only while
 * this is the same, so a row that moves under it takes it back.
 *
 * A held merge's is its head and the core's own number for the question (#10785), which is
 * another one wherever a fact changed that the person is asked of again: the ruleset state
 * (R-150), a check that failed, a title. A re-read that finds the same, checks that passed since,
 * or a read that came late is the same question, of newer facts.
 */
export function confirmationOf(ask: Shown, facts?: MergeShown): string {
  const path = ask.answer;
  const bound =
    path.via === "merge-hold"
      ? JSON.stringify([path.repo, path.number, path.head, (facts ?? path.facts).question])
      : JSON.stringify(path);
  return [ask.ask, ask.risk?.confirm ?? "", bound].join("\n");
}

/**
 * **What a held merge says while a press of it is at the forge** (#9156), in purlis's words, or
 * nothing where none is. While it says it, the ask's answers are off wherever it is drawn.
 */
export function performingOf(ask: Shown): string | undefined {
  return ask.answer.via === "merge-hold" ? (ask.answer.performing ?? undefined) : undefined;
}

/** What Merge says while the request is read again, before it asks once more: nothing is merged
 *  yet (#10789). It names what the wait is for, which on a slow network can be long (#10977). */
export const CHECKING = "Checking with the forge…";

/** **What the Merge that acts says while it is at the forge**, as the core says it lands: into the
 *  merge queue, or merged. Nothing for any other ask. */
export function mergingSaid({ answer }: Shown): string | undefined {
  if (answer.via !== "merge-hold") return undefined;
  return answer.queues ? "Enqueueing on the forge…" : "Merging on the forge…";
}

/**
 * **A held merge read again before Merge asks once more** (Q248): the question to ask once
 * more, of what the forge says now; or why it can't be asked. Neither where the request moved
 * to another head: its row is another ask now (Q242), which asks from the start.
 */
export async function rereadMerge(
  plane: string,
  ask: Shown,
): Promise<{ question?: string; refused?: string }> {
  const path = ask.answer;
  if (path.via !== "merge-hold") return { question: confirmationOf(ask) };
  const read = await commands.rereadHeldMerge(
    plane,
    ask.session,
    path.repo,
    path.number,
    path.head,
  );
  // The ask shows what the forge said now: the list is read again.
  asksMoved(plane);
  if (read.status === "error") return { refused: String(read.error) };
  if (read.data.head !== path.head) return {};
  return { question: confirmationOf(ask, read.data.facts) };
}

/** **purlis's own question for a hold that arrived without its risk** (Q268, Q269): asked once
 *  more on the pane and on the row alike, so a merge always takes two presses. */
export function fallbackConfirm(hold: Shown): string {
  const path = hold.answer;
  return path.via === "merge-hold"
    ? `Merge request ${path.number} of ${path.repo} at ${path.head.slice(0, 7)}? There is no undo.`
    : "Merge this request? There is no undo.";
}
