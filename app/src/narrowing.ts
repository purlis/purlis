// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useState, type Dispatch, type SetStateAction } from "react";
import type { Place } from "./pieceViews";

/**
 * **One narrowing value per workspace** (R-376, R-377, N1 #8178; design UI.6): for each
 * workspace of a window, the branch folder or the repo's own folder (`piece: null`) Files is
 * narrowed to, or no entry for the whole workspace. It sets what Files lists, where the next chat
 * starts and what the head says. It is the cockpit `focus` (FM-5) the window already carried,
 * made per workspace; the Explorer's pick that was beside it retired into it.
 *
 * Pure: the window holds it (`PlaneView`'s `narrow` and `widen`, the only ways in and out), tells
 * the core it on every change (`window_focus`), and reads it back at a launch
 * (`reopened_focuses`).
 */
export type Narrowings = Readonly<Record<string, Place>>;

/** No workspace narrowed. */
export const NARROWED_NOWHERE: Narrowings = Object.freeze({});

/** What `workspace` is narrowed to, or `undefined` for its whole. */
export function narrowingOf(all: Narrowings, workspace: string | undefined): Place | undefined {
  return workspace === undefined ? undefined : all[workspace];
}

/** Whether two places are the same one. */
export function samePlace(one: Place, other: Place): boolean {
  return one.workspace === other.workspace && one.repo === other.repo && one.piece === other.piece;
}

/**
 * `all` with `workspace` narrowed to `place`: it replaces what was there, with no stack. The same
 * value back when it is narrowed there already, so a narrow to where it is draws nothing again.
 * A place of another workspace is a caller's mistake, never stored under the wrong key.
 */
export function narrowed(all: Narrowings, workspace: string, place: Place): Narrowings {
  if (place.workspace !== workspace)
    throw new Error(`a place in ${place.workspace} cannot narrow ${workspace}`);
  const was = all[workspace];
  if (was !== undefined && samePlace(was, place)) return all;
  return { ...all, [workspace]: { workspace, repo: place.repo, piece: place.piece } };
}

/** `all` with `workspace` on its whole; the same value back when it was already. */
export function widened(all: Narrowings, workspace: string): Narrowings {
  if (!(workspace in all)) return all;
  return Object.fromEntries(Object.entries(all).filter(([name]) => name !== workspace));
}

/** `all` after `old` was renamed `now`: its value is the new name's, with its place. The same
 *  value back when `old` was not narrowed. */
export function renamedIn(all: Narrowings, old: string, now: string): Narrowings {
  const was = all[old];
  if (was === undefined) return all;
  return { ...widened(all, old), [now]: { ...was, workspace: now } };
}

/** The values as `window_focus` takes them: one entry per workspace, in name order. */
export function narrowingsSaid(all: Narrowings): Place[] {
  return Object.keys(all)
    .sort()
    .map((workspace) => all[workspace]);
}

/** The values a launch read back (`reopened_focuses`), keyed by workspace. */
export function narrowingsKept(kept: readonly Place[]): Narrowings {
  return Object.fromEntries(
    kept.map((one) => [one.workspace, { workspace: one.workspace, repo: one.repo, piece: one.piece }]),
  );
}

/**
 * **The window's narrowing, held** (R-376): every workspace's value, and `narrow` and `widen`, the
 * only ways in and out. `narrow` also opens the sidebar on Files through `show`, from hidden or
 * from another view (R-378's later part); the keyboard is left where it is. `setNarrowings` is
 * for what is no caller's narrowing: a launch putting the record back, a rename, a gone folder.
 * `PlaneView` holds the window's; a story holds one of its own over the same hook.
 */
export function useNarrowings(show: (view: "explorer") => void): {
  narrowings: Narrowings;
  setNarrowings: Dispatch<SetStateAction<Narrowings>>;
  narrow: (workspace: string, place: Place) => void;
  widen: (workspace: string) => void;
} {
  const [narrowings, setNarrowings] = useState<Narrowings>(NARROWED_NOWHERE);
  const narrow = useCallback(
    (workspace: string, place: Place) => {
      setNarrowings((was) => narrowed(was, workspace, place));
      show("explorer");
    },
    [show],
  );
  const widen = useCallback((workspace: string) => {
    setNarrowings((was) => widened(was, workspace));
  }, []);
  return { narrowings, setNarrowings, narrow, widen };
}
