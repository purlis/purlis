// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type Dispatch,
  type SetStateAction,
} from "react";
import { commands, type PlaneId } from "./bindings";
import { focusStands } from "./Cockpit";
import type { Spot } from "./Explorer";
import type { Place } from "./pieceViews";
import type { WorkspaceState } from "./workspaceState";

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
    kept.map((one) => [
      one.workspace,
      { workspace: one.workspace, repo: one.repo, piece: one.piece },
    ]),
  );
}

/** The branch a new branch's answer just cut, and its folder, until its listing names it. */
type JustCut = { place: Place; path: string };

/** What a workspace is narrowed to, as the window draws it (`useNarrowed`). */
export type Narrowed = {
  /** The narrowed place while it stands, else none: what Files lists and the head says. */
  place: Place | undefined;
  /** It as the Explorer marks it, with its folder: where the next chat starts. */
  spot: Spot | undefined;
};

/**
 * **The window's narrowing, held** (R-376, R-378's later part): every workspace's value, and
 * `narrow` and `widen`, the only ways in and out. `narrow` also opens the sidebar on Files
 * through `show`, from hidden or from another view; the keyboard is left where it is.
 * `newBranch` is a new branch's answer narrowing to the folder it cut, through `narrow`.
 * `setNarrowings` is for what is no caller's narrowing: a launch putting the record back, a
 * rename, and `useNarrowed` forgetting a narrowing whose folder is gone (#1152); none of them is
 * a person narrowing or widening. `PlaneView` holds the
 * window's; a story holds one of its own over the same hook.
 */
export function useNarrowings(show: (view: "explorer") => void): {
  narrowings: Narrowings;
  setNarrowings: Dispatch<SetStateAction<Narrowings>>;
  narrow: (workspace: string, place: Place) => void;
  widen: (workspace: string) => void;
  newBranch: (workspace: string, repo: string, cut: { piece: string; path: string }) => void;
  justCut: JustCut | undefined;
  setJustCut: Dispatch<SetStateAction<JustCut | undefined>>;
} {
  const [narrowings, setNarrowings] = useState<Narrowings>(NARROWED_NOWHERE);
  /**
   * **The branch a new branch's answer just cut, with its folder**: narrowed at once, and standing
   * until the workspace's listing names it, which it is read again for. Without it, the listing
   * read before the cut would make the new folder read as gone, and the narrowing would widen
   * before the folder it was cut for was ever listed.
   */
  const [justCut, setJustCut] = useState<JustCut>();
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
  const newBranch = useCallback(
    (workspace: string, repo: string, cut: { piece: string; path: string }) => {
      const place = { workspace, repo, piece: cut.piece };
      setJustCut({ place, path: cut.path });
      narrow(workspace, place);
    },
    [narrow],
  );
  return { narrowings, setNarrowings, narrow, widen, newBranch, justCut, setJustCut };
}

/** The Explorer's ways into the narrowing (`useExplorerWays`). */
export type ExplorerWays = {
  /** The Explorer's own pick, in the workspace in front: a branch or a clone narrows to it, and
   *  the workspace itself widens. */
  pick: (next: Spot | undefined) => void;
  /** The cockpit's own way in and out (FM-5): a place narrows to it, and none widens. */
  focus: (place: Place | undefined) => void;
  /** A clone's menu's Focus: its own folder, the same cockpit with no Merge or Done (#1152). */
  focusRepo: (repo: string) => void;
};

/**
 * **The Explorer's ways into the narrowing, for `workspace` in front** (R-376): each goes through
 * `narrow` or `widen`, so the window and a story drive the same ones.
 */
export function useExplorerWays(
  workspace: string | undefined,
  narrow: (workspace: string, place: Place) => void,
  widen: (workspace: string) => void,
): ExplorerWays {
  return useMemo(
    () => ({
      pick: (next) => {
        if (workspace === undefined) return;
        if (next === undefined) widen(workspace);
        else narrow(workspace, { workspace, repo: next.repo, piece: next.piece ?? null });
      },
      focus: (place) => {
        if (place !== undefined) narrow(place.workspace, place);
        else if (workspace !== undefined) widen(workspace);
      },
      focusRepo: (repo) => {
        if (workspace !== undefined) narrow(workspace, { workspace, repo, piece: null });
      },
    }),
    [narrow, widen, workspace],
  );
}

/**
 * **What `workspace` is narrowed to, as drawn** (R-376), from its listing `state`: the place while
 * it stands (`focusStands`) or was just cut, and its folder. Called while rendering, it also
 * adjusts the state to what the render found, React's way: the just-cut branch stands aside
 * once listed, and **a narrowing whose folder the answered listing lacks is forgotten** (#1152),
 * so the record does not put it back at the next launch. Never while the listing is read, never
 * on a refusal, and never for the branch just cut.
 */
export function useNarrowed(
  held: Pick<
    ReturnType<typeof useNarrowings>,
    "narrowings" | "setNarrowings" | "justCut" | "setJustCut"
  >,
  workspace: string | undefined,
  state: WorkspaceState,
): Narrowed {
  const { narrowings, setNarrowings, justCut, setJustCut } = held;
  const narrowing = narrowingOf(narrowings, workspace);
  const cut =
    justCut !== undefined && narrowing !== undefined && samePlace(justCut.place, narrowing);
  if (justCut !== undefined && focusStands(state, justCut.place)?.piece !== undefined)
    setJustCut(undefined);
  if (narrowing !== undefined && !cut && focusGone(state, narrowing))
    setNarrowings((was) => widened(was, narrowing.workspace));
  const place =
    narrowing !== undefined && (cut || focusStands(state, narrowing) !== undefined)
      ? narrowing
      : undefined;
  const spot = useMemo<Spot | undefined>(() => {
    if (place === undefined) return undefined;
    const path =
      place.piece === null
        ? state.panels?.paths[place.repo]
        : (state.pieces[place.repo]?.find((one) => one.piece === place.piece)?.path ??
          (cut ? justCut?.path : undefined));
    return path === undefined
      ? undefined
      : { repo: place.repo, ...(place.piece === null ? {} : { piece: place.piece }), path };
  }, [place, cut, justCut, state.panels, state.pieces]);
  return { place, spot };
}

/**
 * **Whether the narrowed folder is gone** (#1152): its repo gone from the workspace, or its
 * branch folder missing from a listing that answered. A listing still read, or refused, says
 * nothing of it.
 */
export function focusGone(state: WorkspaceState, focus: Place): boolean {
  const repos = state.panels?.repos;
  if (repos !== undefined && !repos.includes(focus.repo)) return true;
  if (focus.piece === null) return false;
  if (state.piecesRefused[focus.repo] !== undefined) return false;
  const listed = state.pieces[focus.repo];
  return listed !== undefined && !listed.some((one) => one.piece === focus.piece);
}

/**
 * **Each workspace's narrowing, told to the core when it changes** (R-377), once `ready` (the
 * record heard, for the views' reason: a value said first would write over the record's). Only
 * `front`'s feeds the branch watch, as `focus`; `focuses` is every workspace's.
 */
export function useNarrowingsSaid(
  plane: PlaneId,
  front: string | undefined,
  narrowings: Narrowings,
  ready: boolean,
): void {
  const lastSaid = useRef<string | undefined>(undefined);
  useEffect(() => {
    if (!ready) return;
    const focus = narrowingOf(narrowings, front) ?? null;
    const focuses = narrowingsSaid(narrowings);
    const text = JSON.stringify([focus, focuses]);
    if (text === lastSaid.current) return;
    lastSaid.current = text;
    void commands.windowFocus(plane, focus, focuses).catch(() => undefined);
  }, [front, narrowings, plane, ready]);
}
