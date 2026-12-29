// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { DiskPressure, LowDisks, PlaneId, ReposModel } from "./bindings";

/**
 * **What the window says of a low disk** (#10747, D-DISK-13, R-258): its words, which workspaces
 * they are about, and the dismissals, which last until free space falls a further step. Every
 * number is the core's (`Limits`): the window holds none.
 */

/** The family of a low disk's cause. Not kept (`keptCauses.ts`): a relaunch forgets a dismissal. */
export const DISK_LOW = "disk-low";

/** What the notice of the disk at `mount` is keyed by. */
export const lowDiskCause = (mount: string) => `${DISK_LOW}:${mount}`;

/** One low disk, as the window draws it: its words, and the workspaces with a folder on it. */
export type LowDisk = {
  mount: string;
  says: string;
  workspaces: readonly string[];
};

/** `bytes` in GB, as the design's `gbSaid` says a size: one decimal under 10 GB, MB under one. */
function gbSaid(bytes: number): string {
  const gb = bytes / 1e9;
  if (gb <= 0) return "0 GB";
  if (gb < 1) return `${Math.max(1, Math.round(gb * 1000))} MB`;
  return gb < 10 ? `${gb.toFixed(1)} GB` : `${Math.round(gb)} GB`;
}

/** **What a low disk's notice says**: how low, what is free, and which disk where it is named. */
export function lowDiskSays(disk: DiskPressure): string {
  const how = disk.pressure.kind === "floor" ? "Disk is almost full" : "Disk is low";
  return `${how}: ${gbSaid(disk.free_bytes ?? 0)} free${disk.named ? ` on ${disk.mount}` : ""}.`;
}

/** **The low disks of a head** (`repos-model-changed`), as `reposmodel::changed::low_disks` reads
 *  them: a window that holds the Repos view is sent the head and no glance. */
export function lowDisksOf(head: ReposModel): LowDisks {
  return {
    pressure: head.disks
      .filter((disk) => disk.pressure.kind !== "off")
      .map(({ mount, pressure, free_bytes, hysteresis }) => ({
        mount,
        pressure,
        free_bytes,
        hysteresis,
        named: head.disks.length > 1,
      })),
    notices: head.workspaces
      .filter((ws) => ws.notices.length > 0)
      .map(({ workspace, notices }) => ({ workspace, notices })),
  };
}

/** What the core last said of each project's disks: what a dismissal is measured from. */
const lastSaid = new Map<PlaneId, LowDisks>();

/** What was free as each disk's notice was dismissed, by project and mount, for this run. */
const dismissedAt = new Map<PlaneId, Map<string, number>>();

/** **The person dismissed the notice of the disk at `mount`** in `plane`: what it draws now. */
export function dismissLowDisk(plane: PlaneId, mount: string): LowDisk[] {
  const low = lastSaid.get(plane) ?? { pressure: [], notices: [] };
  const disk = low.pressure.find((one) => one.mount === mount);
  const kept = dismissedAt.get(plane) ?? new Map<string, number>();
  if (disk !== undefined) kept.set(mount, disk.free_bytes ?? 0);
  dismissedAt.set(plane, kept);
  return heardLow(plane, low);
}

/**
 * **The core said `low` of `plane`'s disks**: what it draws now, each disk under pressure whose
 * notice is not dismissed. A dismissal ends here, once the disk has room again or its free space
 * has fallen a further step ({@link DiskPressure.hysteresis}) below what it was at the dismissal.
 */
export function heardLow(plane: PlaneId, low: LowDisks): LowDisk[] {
  lastSaid.set(plane, low);
  const kept = dismissedAt.get(plane);
  for (const [mount, at] of kept ?? []) {
    const disk = low.pressure.find((one) => one.mount === mount);
    if (disk === undefined || (disk.free_bytes ?? 0) <= at - (disk.hysteresis ?? 0))
      kept?.delete(mount);
  }
  return low.pressure
    .filter(({ mount }) => kept?.has(mount) !== true)
    .map((disk) => ({
      mount: disk.mount,
      says: lowDiskSays(disk),
      workspaces: low.notices
        .filter((one) => one.notices.some(({ mount }) => mount === disk.mount))
        .map((one) => one.workspace),
    }));
}

/** Lets every dismissal go, as a relaunch does. For the tests. */
export function forgetLowDisks(): void {
  dismissedAt.clear();
  lastSaid.clear();
}
