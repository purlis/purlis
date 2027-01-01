// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useMemo, useState } from "react";
import { dequal } from "dequal/lite";
import {
  commands,
  REPOS_GLANCE,
  REPOS_MODEL_CHANGED,
  type LowDisks,
  type PlaneId,
  type ReposGlance,
  type ReposModelChanged,
} from "./bindings";
import type { StandingNotice } from "./ChipNotices";
import { Notice } from "./Notice";
import { listen, untilStopped } from "./here";
import { dismissLowDisk, heardLow, lowDiskCause, lowDisksOf, type LowDisk } from "./lowDisk";

/** **A project's low disks**, read once and drawn in two places: each workspace's chip in the
 *  title bar, and the Notices centre, with one dismissal. */
export type LowDiskLines = {
  /** The low disks not dismissed, by mount. */
  disks: readonly LowDisk[];
  /** One line for each workspace with a folder on one, for its chip. */
  chips: readonly StandingNotice[];
  dismiss: (mount: string) => void;
};

/** The chips' lines for `disks`: amber, and ▲ on the chip, so never told by colour alone. */
export const lowDiskChips = (
  disks: readonly LowDisk[],
  dismiss: (mount: string) => void,
): StandingNotice[] =>
  disks.flatMap(({ mount, says, workspaces }) =>
    workspaces.map((workspace): StandingNotice => ({
      workspace,
      cause: lowDiskCause(mount),
      says,
      kind: "warning",
      tone: "attention",
      // No way to clear anything here: the Repos view it would open is not mounted (#8217).
      fixes: [],
      dismiss: () => dismiss(mount),
    })),
  );

/**
 * **`plane`'s low disks** (#10747, R-258): asked once the window listens, then kept by what the
 * core sends as the disks move. A window that does not hold the Repos view is sent the glance and
 * one that does the model's head, never both, so it follows the two; holding the view only to
 * hear of the disks would have the sweeper work for it (R-281). Only a change in what is drawn
 * draws the project again: free space moves by the minute.
 */
export function useLowDisks(plane: PlaneId): LowDiskLines {
  const [disks, setDisks] = useState<readonly LowDisk[]>([]);

  useEffect(() => {
    let live = true;
    let heard = false;
    const draw = (low: LowDisks) => {
      const now = heardLow(plane, low);
      setDisks((was) => (dequal(was, now) ? was : now));
    };
    const hear = (low: LowDisks) => {
      if (!live) return;
      heard = true;
      draw(low);
    };
    const listening = [
      listen<ReposGlance>(REPOS_GLANCE, ({ payload }) => {
        if (payload.plane === plane) hear(payload);
      }),
      listen<ReposModelChanged>(REPOS_MODEL_CHANGED, ({ payload }) => {
        if (payload.plane === plane) hear(lowDisksOf(payload.head));
      }),
    ];
    const stops = listening.map(untilStopped);
    void Promise.allSettled(listening)
      .then(() => (live ? commands.lowDisks(plane) : undefined))
      .then((answer) => {
        // An event heard while the ask was out says more than its answer.
        if (!live || heard || answer?.status !== "ok") return;
        if (Array.isArray(answer.data?.pressure)) draw(answer.data);
      })
      // A project not held yet says nothing: the first reading of its disks is an event.
      .catch(() => {});
    return () => {
      live = false;
      for (const stop of stops) stop();
    };
  }, [plane]);

  const dismiss = useCallback((mount: string) => setDisks(dismissLowDisk(plane, mount)), [plane]);

  // One object while none of it moved, as `useStaleClones`' is.
  return useMemo(() => ({ disks, chips: lowDiskChips(disks, dismiss), dismiss }), [disks, dismiss]);
}

/** **The project's low disks in the Notices centre**: one line each, however many workspaces
 *  have a folder there. */
export function LowDiskNotices({ low }: { low: LowDiskLines }) {
  return low.disks.map(({ mount, says }) => (
    <Notice
      key={mount}
      cause={lowDiskCause(mount)}
      tone="attention"
      onDismiss={() => low.dismiss(mount)}
    >
      {says}
    </Notice>
  ));
}
