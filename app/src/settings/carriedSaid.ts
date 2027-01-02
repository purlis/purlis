// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { CarriedEnding, CarriedMerge, FreedBranch, GivenBranch } from "../bindings";
import { chatNumberSaid } from "../chatNumber";

/** How the log's page names a chat that has closed, or that purlis could not name. */
export const UNKNOWN_CHAT_SAID = "a chat purlis does not know";

/** What became of it (#10662), after what the line says of it: nothing where it is not known yet. */
function endingSaid(ending: CarriedEnding | null): string {
  switch (ending?.is) {
    case "merged":
      return " It merged.";
    case "queued":
      return " It is queued.";
    case "refused":
      return ` The forge refused it: \`${ending.reason}\`.`;
    case "no-answer":
      return " The forge gave no answer.";
    case "left-queue":
      return " It left the merge queue.";
    default:
      return "";
  }
}

/** **A merge carried without the person's press** (#10657), as its row of the enforcement log says
 *  it. "Carried", not "merged": the line is written before the merge is sent. */
export function carriedSaid(merge: CarriedMerge, session: number | null): string {
  const chat = session === null ? UNKNOWN_CHAT_SAID : chatNumberSaid(session);
  const carried = `Carried for ${chat}: request ${merge.request} of \`${merge.repo}\` at \`${merge.head}\``;
  const ended = endingSaid(merge.ending);
  if (!merge.vouched) return `${carried}.${ended}`;
  if (merge.voucher === null) return `${carried}; ${UNKNOWN_CHAT_SAID} vouched for it.${ended}`;
  return `${carried}; the chat ${chatNumberSaid(merge.voucher)} vouched for it.${ended}`;
}

const named = (chat: string | null) => (chat === null ? UNKNOWN_CHAT_SAID : `\`${chat}\``);

/** **An ended task's folder taken off its branch** (#10674), as its row of the enforcement log says it. */
export function freedSaid(freed: FreedBranch): string {
  const of = `the folder \`${freed.folder}\` of ${named(freed.holder)} off \`${freed.branch}\` for ${named(freed.asker)}.`;
  if (freed.freed === null) return `Started to take ${of}`;
  return freed.freed ? `Took ${of} Its commits are kept.` : `Could not take ${of}`;
}

/** **A branch one chat gave another** (#10674), as its row of the enforcement log says it, and what
 *  came of the give where that is known. */
export function givenSaid(given: GivenBranch): string {
  const of = `\`${given.branch}\` from ${named(given.owner)} to ${named(given.receiver)} for ${named(given.giver)}, at \`${given.tip}\`.`;
  if (given.given === null) return `Started to give ${of}`;
  return given.given ? `Gave ${of}` : `Could not give ${of}`;
}
