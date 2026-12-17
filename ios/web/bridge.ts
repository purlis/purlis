// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the page asks the app's native half** (#9761): one message handler that replies, and
 * a closed list of questions. Outside the app there is none, and every question is refused.
 */

/** What the native half found, as it answers `probe`. */
export interface Probe {
  /** The client protocol's version, answered by Rust. */
  protocol: string;
  /** Whether Rust read the sample snapshot as the client protocol's, and what it holds. */
  snapshot: { read: boolean; asks: number; chats: number };
  /** The key that signed, and whether Rust found the signature good, and refused a changed one. */
  key: {
    kept: "secure-enclave" | "keychain" | "none";
    verified: boolean;
    refusedChanged: boolean;
    signMs: number;
    trouble?: string;
  };
}

interface Handler {
  postMessage(message: unknown): Promise<unknown>;
}

function handler(): Handler | undefined {
  const kit = (globalThis as { webkit?: { messageHandlers?: Record<string, Handler | undefined> } })
    .webkit;
  return kit?.messageHandlers?.purlis;
}

/** Whether the page is drawn inside the app. */
export const inTheApp = (): boolean => handler() !== undefined;

async function ask(message: Record<string, unknown>): Promise<unknown> {
  const native = handler();
  if (native === undefined) throw new Error("the page is not in the app");
  return native.postMessage(message);
}

/** Has Rust read the sample `snapshot`, and the phone's key sign a sample action. */
export const probe = async (snapshot: unknown): Promise<Probe> =>
  (await ask({ ask: "probe", snapshot: JSON.stringify(snapshot) })) as Probe;

/** Tells the app a moment it measures: `drawn`, or what `measure.ts` found. */
export const tell = async (what: string, found: Record<string, unknown> = {}): Promise<void> => {
  if (inTheApp()) await ask({ ask: "measured", what, found: JSON.stringify(found) });
};
