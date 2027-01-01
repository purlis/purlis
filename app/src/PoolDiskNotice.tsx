// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { agoSaid } from "./ages";
import type { PoolDiskLow } from "./bindings";
import { Notice } from "./Notice";
import type { PoolTabId } from "./pools";
import { READS, useRead } from "./reads";
import { useNowDate } from "./rowClock";

/** What a Notice of a low disk is about, on the page as in the window's Notices. */
export const lowCause = (low: PoolDiskLow) => `pool-disk-low:${low.pools[0]}`;

/** Where a low disk's way out leads: its older runners where they hold the most. */
export const lowTab = (low: PoolDiskLow): PoolTabId => (low.older ? "older" : "overview");

/** `at`, a moment the core gave, as an age in a sentence. */
export const agoOf = (at: string, now: Date) =>
  agoSaid((now.getTime() - Date.parse(at)) / 1000, now);

/** **A low disk in the core's words**, and when it was read where no runner says it now. */
export const lowSaid = (low: PoolDiskLow, now: Date) =>
  low.at === null ? low.said : `${low.said} Read ${agoOf(low.at, now)}.`;

/**
 * **A pool's disk is low** (#10756, D-DISK-13): what is free there and what holds the most, in the
 * core's words, before a send or a start fails for want of room. One Notice for each disk (cause
 * `pool-disk-low:<pool>`), whatever number of pools are on it, and none where one of them had no
 * room, whose own Notice says so (`PoolNoRoomNotice`). It goes once there is room; put away, it is
 * back once the disk falls further.
 */
export function PoolDiskNotice({
  onOpenPool,
}: {
  onOpenPool: (pool: string, tab: PoolTabId) => void;
}) {
  const low = useRead(READS.poolsDisk())?.low ?? [];
  const [putAway, setPutAway] = useState<readonly number[]>([]);
  const now = useNowDate();
  return (
    <>
      {low
        .filter((one) => !putAway.includes(one.fall))
        .map((one) => (
          <Notice
            key={lowCause(one)}
            cause={lowCause(one)}
            tone={one.almost_full ? "trouble" : "attention"}
            label={`${one.almost_full ? "Disk almost full" : "Disk low"} on ${one.pools.join(", ")}`}
            link={{
              label: one.older ? "Show older runners" : "Open pool",
              onPress: () => onOpenPool(one.pool, lowTab(one)),
            }}
            onDismiss={() => setPutAway((was) => [...was, one.fall])}
          >
            {lowSaid(one, now)}
          </Notice>
        ))}
    </>
  );
}
