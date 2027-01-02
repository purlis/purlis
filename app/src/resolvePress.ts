// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useSyncExternalStore } from "react";
import type { PlaneId } from "./bindings";

/** What a press in the conflict's Notice asks for. */
export type ResolveStep = "start" | "chat" | "continue" | "skip" | "abort";

/** What the last press of a project's conflict Notice did, and the one still under way. */
export type ResolvePress = {
  /** The step under way, from the press until the core answers. */
  running?: ResolveStep;
  /** What the last step answered, in words, and which step it was. */
  said?: { step: ResolveStep; outcome: string; words: string };
  /** Whether Continue found nothing of this machine's left: Skip is offered instead. */
  empty: boolean;
  /** The files git stopped in, as the last answer named them: Continue stages them with what
   *  git still calls unmerged, so a file settled and staged by hand is still checked. */
  files: readonly string[];
};

const NONE: ResolvePress = { empty: false, files: [] };

/**
 * **The press, kept for each project and not by the Saving tab** (#10581). Making a resolve
 * folder fetches and checks files out, which can take a while. A press held by the tab was lost
 * when the tab closed: Resolve was offered again as if never pressed, and a refusal that came
 * later was told to nobody.
 */
const presses = new Map<PlaneId, ResolvePress>();
const readers = new Set<() => void>();

const now = (plane: PlaneId): ResolvePress => presses.get(plane) ?? NONE;

function set(plane: PlaneId, press: ResolvePress): void {
  presses.set(plane, press);
  for (const changed of readers) changed();
}

/** Marks `step` as under way in `plane`. False, changing nothing, while another still is. */
export function beginResolveStep(plane: PlaneId, step: ResolveStep): boolean {
  const was = now(plane);
  if (was.running !== undefined) return false;
  set(plane, { ...was, running: step, said: undefined });
  return true;
}

/** Ends the step under way in `plane` with what it answered, over what was known before. */
export function endResolveStep(
  plane: PlaneId,
  answer: Partial<Pick<ResolvePress, "said" | "empty" | "files">>,
): void {
  set(plane, { ...now(plane), ...answer, running: undefined });
}

/** The project's save is not blocked any more, so what was said of its conflict is over: the
 *  next conflict never opens on an old answer. A step still under way stays. */
export function conflictOver(plane: PlaneId): void {
  const was = presses.get(plane);
  if (was === undefined || was.running !== undefined) return;
  presses.delete(plane);
  for (const changed of readers) changed();
}

function subscribe(changed: () => void): () => void {
  readers.add(changed);
  return () => readers.delete(changed);
}

/** The press of `plane`'s conflict Notice, drawn again as it moves. */
export function useResolvePress(plane: PlaneId): ResolvePress {
  return useSyncExternalStore(subscribe, () => now(plane));
}
