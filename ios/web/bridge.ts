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
