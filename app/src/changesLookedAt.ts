// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The person looks at changes** (#10711), told for Usage data: once, as a comparison's tab comes
 * in front in the window they are in, by the branches it compares.
 *
 * What nobody did is no look. So nothing is told as a tab reads again by itself or the window is
 * come back to with one open, in a project kept drawn behind the one in front, or before the person
 * has pressed anything in the window: purlis may open by itself with a comparison in front.
 */
import { useEffect, useRef } from "react";
import { commands, type PlaneId } from "./bindings";
import type { Place } from "./pieceViews";
import { useProjectShown } from "./projectShown";

/** Whether the person has pressed anything in this window. No, where its engine is too old to say. */
function hasPressed(): boolean {
  const { userActivation } = navigator as Partial<Navigator>;
  return userActivation?.hasBeenActive === true;
}

/** Tells that the tab `tab` shows the changes of `places`, while it is drawn. `undefined` is not read
 *  yet: a tab is told by what it first showed. */
export function useChangesLookedAt(
  plane: PlaneId,
  tab: string,
  places: readonly Place[] | undefined,
) {
  const shown = useProjectShown();
  const told = useRef<string>(undefined);
  useEffect(() => {
    if (!shown) told.current = undefined;
    if (!shown || places === undefined || told.current === tab) return;
    told.current = tab;
    if (!document.hasFocus() || !hasPressed()) return;
    for (const branch of new Set(places.map(nameOf)))
      void commands.changesLookedAt(plane, branch).catch(() => undefined);
  });
}

const nameOf = ({ workspace, repo, piece }: Place) => `${workspace}/${repo}/${piece ?? ""}`;
