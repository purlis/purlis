// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's Settings** (#10101), as the approved prototype draws them: each paired computer
 * with how it stands and its own Remove pairing, Add a computer, the theme, and the version.
 *
 * - **It asks for nothing itself.** The page over it holds the pairings and the choice of theme,
 *   and says what a removal came to (`ios/web/Inbox.tsx`).
 * - **This version shows one computer's chats at a time**, the first one paired, and says which:
 *   showing them all together is #10097.
 * - **A computer not linked now is not told it was removed**, so the words say to remove this
 *   phone there too.
 * - **Nothing is drawn of notifications or of quiet on this phone** until the phone has
 *   notifications (#9767): a switch here would do nothing.
 */
import type { Look } from "./look";
import { oneLine } from "./said";

/** How a paired computer stands. */
export type Standing =
  | { is: "reached" }
  /** Not reached now; `heard` is when it last was, in ms by this phone's clock. */
  | { is: "away"; heard?: number }
  /** The link to it is over until the person does something: its tab says why. */
  | { is: "ended" }
  /** Paired, and not the one whose chats this version shows. */
  | { is: "not_shown" };

/** A computer this phone is paired with, as Settings lists it. */
export interface PairedComputer {
  /** Its device id. */
  id: string;
  /** Its name, where it has said one. */
  name?: string;
  address: string;
  standing: Standing;
}

/** What removing a pairing did (`ios/web/bridge.ts` says each). */
export type Removal = "removed" | "not_reached" | "unconfirmed" | "declined" | "failed";

/** What a computer is called: its name, or where it is until it has said one. */
export const computerSaid = ({ name, address }: Pick<PairedComputer, "name" | "address">) =>
  name === undefined || name.trim() === "" ? `Computer at ${address}` : oneLine(name);

const THERE_TOO = "Remove this phone there too, under Settings, Phones, Paired phones.";

/** What removing the pairing with `name` came to, as the person is told it. */
export function removalSaid(removal: Removal, name: string): string {
  switch (removal) {
    case "removed":
      return `${name} is no longer paired with this phone, and it removed this phone too.`;
    case "not_reached":
      return `This phone forgot ${name}, but couldn't reach it. ${THERE_TOO}`;
    case "unconfirmed":
      return `This phone forgot ${name}, but it didn't confirm it removed this phone. ${THERE_TOO}`;
    case "declined":
      return "Your phone wasn't unlocked, so the pairing stays.";
    case "failed":
      return "The pairing wasn't removed. Try again.";
  }
}

/** How long ago `heard` was, as a computer's line says it. */
export function heardSaid(heard: number, now: number): string {
  return `${now - heard} ms ago`;
}

export function PhoneSettings(_props: {
  /** In the order they were paired. */
  computers: readonly PairedComputer[];
  /** The computer whose pairing is being removed: nothing else is removed meanwhile. */
  removing?: string;
  /** What the last removal came to. */
  said?: string;
  onRemove: (id: string) => void;
  onAdd: () => void;
  look: Look;
  onLook: (look: Look) => void;
  /** The app's version and its client protocol's, where the app has said them. */
  version?: string;
  protocol?: string;
}) {
  return null;
}
