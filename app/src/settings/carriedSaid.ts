// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { CarriedMerge } from "../bindings";
import { chatNumberSaid } from "../chatNumber";

/** How the log's page names a chat that has closed, or that purlis could not name. */
export const UNKNOWN_CHAT_SAID = "a chat purlis does not know";

/** **A merge carried without the person's press** (#10657), as its row of the enforcement log says
 *  it. "Carried", not "merged": the line is written before the merge is sent. */
export function carriedSaid(merge: CarriedMerge, session: number | null): string {
  const chat = session === null ? UNKNOWN_CHAT_SAID : chatNumberSaid(session);
  const carried = `Carried for ${chat}: request ${merge.request} of \`${merge.repo}\` at \`${merge.head}\``;
  if (!merge.vouched) return `${carried}.`;
  if (merge.voucher === null) return `${carried}; ${UNKNOWN_CHAT_SAID} vouched for it.`;
  return `${carried}; the chat ${chatNumberSaid(merge.voucher)} vouched for it.`;
}
