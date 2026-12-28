// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { daySaid } from "../daySaid";
import type { PhoneApprovesShown, PhoneApprovesWith, PhoneWaitingKeyShown } from "../bindings";

/**
 * **What the window says of the key a phone approves with** (ADR 0136 as amended 2026-12-26), in
 * the list of paired phones and in the Notice that opens it.
 */

/** The unlock a key takes, as its phone names it: for the words alone. */
const unlockSaid = (one: PhoneApprovesWith) => (one === "touch_id" ? "Touch ID" : "Face ID");

/** What a phone approves with. A host that does not say it keeps no approval keys. */
export function approvesSaid(approves: PhoneApprovesShown | null): string {
  switch (approves?.with) {
    case undefined:
      return "Not known";
    case "nothing":
      return "Reading only";
    case "old_key":
      return approves?.until == null
        ? "Approves"
        : `Approves until ${daySaid(approves.until)}, then reading only`;
    case "face_id":
    case "touch_id":
      return `Approves with ${unlockSaid(approves?.with ?? "face_id")}`;
  }
}

/** When, by the clock today and with its day before that. */
function whenSaid(at: number, now: Date): string {
  const then = new Date(at * 1000);
  const time = then.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  return then.toDateString() === now.toDateString() ? `at ${time}` : `on ${daySaid(at)} at ${time}`;
}

/** A phone's new key that waits, as its row and the Notice say it. */
export const newKeySaid = (name: string, waiting: PhoneWaitingKeyShown, now: Date): string =>
  `${name} made a new key ${whenSaid(waiting.given_at, now)}, so that it approves with ${unlockSaid(waiting.with)} only.`;

/** The start of a key's hash, which names it: enough to tell one new key from another. */
export const shortKey = (key: string): string => key.slice(0, 12);

/** What a press says that named a key the phone has replaced since. */
export const keyChangedSaid = (waiting: PhoneWaitingKeyShown, now: Date): string =>
  `This phone's new key changed ${whenSaid(waiting.given_at, now)}. Check your iPhone, then press again.`;
