// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A change Settings wrote** (#10002, spec #9987 § Back to the chat): told by the level's driver
 * on each write the core took (a value, a reset, a move, an entry added or removed, the raw
 * file), and by the pages that write through their own commands. The window hears it while
 * Settings shows and notes whether the group on screen applies only at a chat's start, so
 * Back's chat offers "Restart chat and try again". With no window hearing (a story, a test of
 * one part), it does nothing.
 */

const hearing = new Set<() => void>();

/** Settings wrote a change the core took. */
export function tellWritten(): void {
  for (const hear of hearing) hear();
}

/** The window hears every change Settings writes from now on; the answer stops it. */
export function hearWritten(hear: () => void): () => void {
  hearing.add(hear);
  return () => {
    hearing.delete(hear);
  };
}
