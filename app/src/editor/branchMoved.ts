// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A branch moved** (#1189): the window's `branch-changed`, heard for one branch only. The
 * light editor's tabs read again on it: the comparison tab its comparison, the file tabs
 * whether the branch changed the file they show.
 *
 * Two ways to hear: {@link useBranchMoved} asks nothing of the core, so it hears a branch
 * something else in the window listens to. {@link useBranchesHeard} has its branches listened to
 * for as long as its tab is drawn (`branchWatchSet.ts` joins what everyone wants).
 */
import { useEffect, useRef, useState } from "react";
import { answeredBy, heldWithin } from "../branchFolders";
import type { BranchChanged, PlaneId } from "../bindings";
import { listenToBranches, newestListen } from "../branchWatchSet";
import { useWindowSeen } from "../browserWatch";
import { listen } from "../here";
import type { Place } from "../pieceViews";
import { useShownAndPainted } from "../projectShown";

/** The least time between two reads that moves in a tab's branches ask for. */
export const READ_EVERY_MS = 1_000;

/** Calls `heard` each time the window hears that `cut`'s branch moved. */
export function useBranchMoved(plane: PlaneId, cut: Place, heard: () => void) {
  const latest = useRef(heard);
  useEffect(() => {
    latest.current = heard;
  });
  const { workspace, repo, piece } = cut;
  useEffect(() => {
    let gone = false;
    let stop: (() => void) | undefined;
    void (async () => {
      try {
        const unlisten = await listen<BranchChanged>("branch-changed", (event) => {
          if (gone) return;
          const mine = event.payload.branches.some(
            (one) =>
              one.plane === plane &&
              one.workspace === workspace &&
              one.repo === repo &&
              one.piece === piece,
          );
          if (mine) latest.current();
        });
        if (gone) unlisten();
        else stop = unlisten;
      } catch {
        // No window to listen in: a unit test.
      }
    })();
    return () => {
      gone = true;
      stop?.();
    };
  }, [plane, workspace, repo, piece]);
}

/**
 * Has `places` listened to until the tab closes, and calls `heard` when it owes a read:
 *
 * - **A branch of them moved.** The first at once, and then at most once in
 *   {@link READ_EVERY_MS}, the last one always told: a task writing many files is not read for each.
 * - **Their watch came to hold.** What moved before that was told to nothing.
 *
 * Nothing is called while the tab cannot be seen (its project behind, or the window hidden): what
 * is owed then is called once as it is seen again.
 *
 * @returns Whether the watch of these places holds, or has been waited for long enough
 * (`WATCH_WAIT_MS`): what a first read waits on.
 */
export function useBranchesHeard(
  plane: PlaneId,
  places: readonly Place[],
  heard: () => void,
): boolean {
  const key = JSON.stringify(places.map((one) => [one.workspace, one.repo, one.piece]));
  const painted = useShownAndPainted();
  const seen = useWindowSeen() && painted;
  const latest = useRef(heard);
  const seenNow = useRef(seen);
  /** Whether a call was held back because the tab could not be seen. */
  const owed = useRef(false);
  /** The wait before the next move may be told, and whether one came during it. */
  const spacing = useRef<{ wait: ReturnType<typeof setTimeout>; again: boolean }>(undefined);
  const call = useRef(() => {});
  const move = useRef(() => {});
  useEffect(() => {
    latest.current = heard;
    seenNow.current = seen;
    call.current = () => {
      if (seenNow.current) latest.current();
      else owed.current = true;
    };
    move.current = () => {
      if (spacing.current !== undefined) {
        spacing.current.again = true;
        return;
      }
      const next = () => {
        const moved = spacing.current?.again;
        spacing.current = undefined;
        if (moved) move.current();
      };
      spacing.current = { wait: setTimeout(next, READ_EVERY_MS), again: false };
      call.current();
    };
  });

  useEffect(() => {
    if (!seen || !owed.current) return;
    owed.current = false;
    latest.current();
  }, [seen]);

  const [owner] = useState(() => Symbol("a tab's branches"));
  /** The places whose watch holds, by their key. */
  const [held, setHeld] = useState<string>();
  useEffect(() => {
    const wanted = (JSON.parse(key) as [string, string, string | null][]).map(
      ([workspace, repo, piece]) => ({ plane, workspace, repo, piece }),
    );
    void listenToBranches(owner, wanted);
    if (wanted.length === 0) return;
    let gone = false;
    const holds = () => {
      if (gone) return;
      setHeld(key);
      call.current();
    };
    void heldWithin(newestListen).then((inTime) => {
      holds();
      // Waited long enough, and the watch does not hold yet: told again once it does.
      if (!inTime) void answeredBy(newestListen).then(holds);
    });
    return () => {
      gone = true;
    };
  }, [key, owner, plane]);

  // Nothing listened to for it once the tab is gone.
  useEffect(
    () => () => {
      clearTimeout(spacing.current?.wait);
      spacing.current = undefined;
      void listenToBranches(owner, []);
    },
    [owner],
  );

  useEffect(() => {
    const mine = new Set((JSON.parse(key) as unknown[]).map((one) => JSON.stringify(one)));
    let gone = false;
    let stop: (() => void) | undefined;
    void (async () => {
      try {
        const unlisten = await listen<BranchChanged>("branch-changed", (event) => {
          if (gone) return;
          const moved = event.payload.branches.some(
            (one) =>
              one.plane === plane && mine.has(JSON.stringify([one.workspace, one.repo, one.piece])),
          );
          if (moved) move.current();
        });
        if (gone) unlisten();
        else stop = unlisten;
      } catch {
        // No window to listen in: a unit test.
      }
    })();
    return () => {
      gone = true;
      stop?.();
    };
  }, [key, plane]);

  return held === key;
}
