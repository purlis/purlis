// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the page asks the app's native half** (#9910): one message handler that replies, and
 * a closed list of questions (`App/Bridge.swift`). Outside the app there is none, and every
 * question is refused.
 */

/** What the native half answers `hello` with. */
export interface Hello {
  /** The client protocol's version, as `major.minor`, answered by Rust. */
  protocol: string;
}

interface Handler {
  postMessage(message: unknown): Promise<unknown>;
}

function handler(): Handler | undefined {
  const kit = (globalThis as { webkit?: { messageHandlers?: Record<string, Handler | undefined> } })
    .webkit;
  return kit?.messageHandlers?.purlis;
}

async function ask(message: Record<string, unknown>): Promise<unknown> {
  const native = handler();
  if (native === undefined) throw new Error("the page is not in the app");
  return native.postMessage(message);
}

/** What the app is: for now, the client protocol its Rust speaks. */
export const hello = async (): Promise<Hello> => (await ask({ ask: "hello" })) as Hello;

/** A computer this phone is paired with, as the native half shows it: never a key. */
export interface PairedHome {
  /** The computer's device id. */
  home: string;
  address: string;
  port: number;
  /** When it was paired, in seconds since 1970. */
  pairedAt?: number;
}

/** Why a pairing ended with no phone paired: a word the page has words for (`pairingWords.ts`). */
export type PairingEnded =
  | "code_used"
  | "code_expired"
  | "no_code"
  | "not_accepted"
  | "refused"
  | "not_understood"
  | "went_away"
  | "unreachable"
  | "camera_refused"
  | "no_camera"
  | "no_passcode"
  | "unlock_cancelled"
  | "keys_failed"
  | "not_a_code"
  | "not_private";

/** What a step of pairing came to. */
export type PairingSaid =
  | { says: "number"; number: string }
  | { says: "paired"; home: PairedHome }
  | { says: "ended"; why: PairingEnded; said?: string }
  | { says: "cancelled" };

/** **What the page may ask of pairing** (#9911). Every key stays in the native half. */
export interface Pairing {
  /** The computers this phone is paired with. */
  paired(): Promise<PairedHome[]>;
  /** Scans the computer's code and pairs as far as the number to show. */
  pair(): Promise<PairingSaid>;
  /** Waits for the person to type the number on the computer. */
  pairWait(): Promise<PairingSaid>;
  /** Ends the pairing under way. */
  cancel(): Promise<void>;
  /** Forgets `home` on this phone: its keys and what was kept of it. */
  unpair(home: string): Promise<void>;
}

/** The native half's pairing. */
export const pairing: Pairing = {
  paired: async () => ((await ask({ ask: "paired" })) as { homes: PairedHome[] }).homes,
  pair: async () => (await ask({ ask: "pair" })) as PairingSaid,
  pairWait: async () => (await ask({ ask: "pair_wait" })) as PairingSaid,
  cancel: async () => {
    await ask({ ask: "pair_cancel" });
  },
  unpair: async (home) => {
    await ask({ ask: "unpair", home });
  },
};
