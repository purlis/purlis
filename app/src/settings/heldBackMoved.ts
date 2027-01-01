// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** Whoever in this window draws what phones aren't shown, and reads it on a beat of its own. */
const listeners = new Set<() => void>();

/** Calls `read` as the person presses, and no more once what this answers is called. */
export function onHeldBackMoved(read: () => void): () => void {
  listeners.add(read);
  return () => {
    listeners.delete(read);
  };
}

/** **The person pressed, so what phones aren't shown may be another now** (#10619): each reads it again. */
export function heldBackMoved(): void {
  for (const read of [...listeners]) read();
}
