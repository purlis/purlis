// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useSyncExternalStore } from "react";
import type { PlaneId } from "./bindings";

/**
 * **A held file's press, kept for each project and not by the Saving tab** (#10580), as
 * Resolve's is (`resolvePress.ts`): a tab closed and opened again still draws the press under
 * way, and what it answered.
 */
type Held = {
  /** The act under way: a value's mark, or the act and the file's path. */
  sending?: string;
  /** What the last press on a file came to, by its path. */
  notes: Readonly<Record<string, string>>;
};

const NONE: Held = { notes: {} };
const held = new Map<PlaneId, Held>();
const readers = new Set<() => void>();

const now = (plane: PlaneId): Held => held.get(plane) ?? NONE;

function set(plane: PlaneId, next: Held): void {
  held.set(plane, next);
  for (const changed of readers) changed();
}

/** The act under way in `plane`, or none. */
export function holdHeldPress(plane: PlaneId, sending: string | undefined): void {
  set(plane, { ...now(plane), sending });
}

/** What is said of the file at `path`, or nothing. */
export function noteHeld(plane: PlaneId, path: string, words: string | undefined): void {
  const notes = Object.fromEntries(Object.entries(now(plane).notes).filter(([of]) => of !== path));
  if (words !== undefined) notes[path] = words;
  set(plane, { ...now(plane), notes });
}

/** Forgets what was said of every file not in `paths`: one saved and held again starts afresh. */
export function forgetHeld(plane: PlaneId, paths: readonly string[]): void {
  const was = now(plane).notes;
  const notes = Object.fromEntries(Object.entries(was).filter(([path]) => paths.includes(path)));
  if (Object.keys(notes).length !== Object.keys(was).length) set(plane, { ...now(plane), notes });
}

function subscribe(changed: () => void): () => void {
  readers.add(changed);
  return () => readers.delete(changed);
}

export function useHeldPress(plane: PlaneId): string | undefined {
  return useSyncExternalStore(subscribe, () => now(plane).sending);
}

export function useHeldNotes(plane: PlaneId): Held["notes"] {
  return useSyncExternalStore(subscribe, () => now(plane).notes);
}

/** For a test: no press under way and nothing said, as a window just opened has it. */
export function forgetHeldPresses(): void {
  held.clear();
  for (const changed of readers) changed();
}
