// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { UsageDataSent, UsageDataStanding, UsageDataTerms } from "./bindings";

/**
 * **What the window and the iPhone app both say of Usage data** (spec #10702), written once, so that
 * a yes on either is a yes to the same words. It reaches neither app's commands.
 */

/**
 * **Where a person writes to have what was sent deleted.** The one place it is named: the address
 * is not in the repository yet, and this stands in for it. No build is made with the key Usage data
 * is sent with until it is here (`crates/usage-data/build/key.rs`, which reads this line), and
 * #10717 checks that it receives mail.
 */
export const DELETION_ADDRESS = "To be completed: the address to write to";

/** What neither a report nor Usage data holds. */
export const NEVER_SENT =
  "Never sent: your code, your chats, file paths, project or workspace names, or secrets.";

const WHAT =
  "At most once a day, purlis sends which main features you used and roughly how often, where you got stuck in setup or on its screens, and your purlis and OS versions";

/** What is sent, to whom and for which company: `terms` are what a yes is a yes to. */
export const usageSays = ({ company, recipient }: UsageDataTerms) =>
  `${WHAT}. It goes to ${recipient}, for ${company}, under a random ID for this device.`;

/** What is sent, where there is nobody to name. */
export const USAGE_SAYS = `${WHAT}, under a random ID for this device.`;

export const addressSays = ({ recipient }: UsageDataTerms) =>
  `Usage data goes to ${recipient}, which sees your IP address when purlis connects. It is not stored, and not used to find where you are.`;

/** Why a yes given before does not hold now. */
export const TERMS_CHANGED_SAYS =
  "Who receives usage data, or what its privacy notice says, has changed since you said yes. Nothing is sent until you choose again.";

/** What came of a send, in both apps' words. */
export function cameOf({ outcome, to }: UsageDataSent): string {
  if (outcome === "taken") return `Sent to ${to}`;
  if (outcome === "refused") return `Sent, and ${to} refused it`;
  return `No answer from ${to}, so it may have arrived`;
}

/** Why an answer could not be kept (`trouble`), and what that leaves: the answer before it. */
export function notKeptSays(trouble: string, standing: UsageDataStanding | undefined): string {
  const why = `${trouble.replace(/\.$/, "")}.`;
  // Never read, so a yes may stand: nothing is claimed of it.
  if (!standing) return why;
  if (standing.sends === "yes")
    return `${why} Usage data is still on, and purlis goes on sending it until a Don't send is kept.`;
  // What stops these is not the answer, and choosing again starts nothing.
  if (standing.sends === "do_not_track" || standing.sends === "no_recipient")
    return standing.answer?.yes
      ? `${why} Nothing is sent now, but your earlier yes still stands.`
      : `${why} Nothing is sent.`;
  return `${why} Nothing is sent until you choose again.`;
}

/** What is said of `ids` a no deleted: what they are for, and that they are offered once, until
 *  the person closes the offer or `whole`, the window or the app, whichever comes first. */
export function deletedSays(
  ids: readonly string[],
  whole: "the window" | "the app",
): { offer: string; forgets: string } {
  const [these, them] = ids.length > 1 ? ["these IDs", "them"] : ["this ID", "it"];
  return {
    offer: `Nothing more is sent, and what was waiting is deleted. To have anything already sent deleted too, write to purlis with ${these}.`,
    forgets: `purlis offers ${these} once, until you close this or ${whole}, whichever comes first, so copy ${them} first. Without ${them}, nobody can find what was sent, so nobody can delete it.`,
  };
}

/** What a person does with `ids` to have what was sent deleted. */
export function deletionSays(ids: readonly string[]): string {
  const [these, find] = ids.length > 1 ? ["these IDs", "They are"] : ["this ID", "It is"];
  return `Write to purlis with ${these} to have what was sent deleted. ${find} the only thing that finds it.`;
}
