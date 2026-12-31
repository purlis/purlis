// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A pool's disk, in Settings › Pools** (#10756, D-DISK-13): what is free and what holds the rest
 * on its page, the low disk's Notice over its tabs, and a few words in its line of the list. What
 * each says is the core's (`purlis_core::pooldisk`), read once for the window and again as the core
 * looked at a pool's disk.
 */
import type { PoolDiskShown } from "../bindings";
import { Notice } from "../Notice";
import { agoOf, lowCause, lowSaid, lowTab } from "../PoolDiskNotice";
import type { PoolTabId } from "../pools";
import { READS, useRead } from "../reads";
import { useNowDate } from "../rowClock";
import { Fact, Facts } from "../ui/card/Facts";
import { PoolGroup, type PoolState } from "./PoolCard";

/** Each pool's disk as it was looked at last. */
export const usePoolDisks = (): readonly PoolDiskShown[] => useRead(READS.poolsDisk())?.pools ?? [];

/** **What is free on pool `pool`'s disk, and what holds the rest**, the largest first. */
export function PoolDiskGroup({ pool }: { pool: string }) {
  const disk = usePoolDisks().find((one) => one.pool === pool);
  const now = useNowDate();
  const why = disk?.why ?? undefined;
  const said =
    why === undefined
      ? undefined
      : disk?.at == null
        ? `${why.startsWith("purlis") ? why[0] : why[0].toUpperCase()}${why.slice(1)}`
        : `Read ${agoOf(disk.at, now)}; ${why}`;
  return (
    <PoolGroup title="Disk">
      <Facts className="pool-disk-facts" aria-label={`What holds the disk of pool ${pool}`}>
        <Fact label="Free">{disk?.free ?? "not read"}</Fact>
        {disk?.rows.map((row) => (
          <Fact key={row.label} label={row.label}>
            {row.at === null ? row.said : `${row.said}, read ${agoOf(row.at, now)}`}
          </Fact>
        ))}
      </Facts>
      {said !== undefined && <p className="ui-setting-help ui-text-secondary">{said}</p>}
    </PoolGroup>
  );
}

/** **The low disk pool `pool` is on, on its page**: the window's Notice of it, drawn here too and
 *  not announced a second time. It offers no way to the disk while that is what `tab` shows. */
export function PoolDiskLowHere({
  pool,
  tab,
  onShow,
}: {
  pool: string;
  /** The tab of its page that is shown. */
  tab: PoolTabId;
  onShow: (pool: string, tab: PoolTabId) => void;
}) {
  const low = (useRead(READS.poolsDisk())?.low ?? []).find((one) => one.pools.includes(pool));
  const now = useNowDate();
  if (low === undefined) return null;
  const inSight = !low.older && low.pool === pool && lowTab(low) === tab;
  return (
    <Notice
      cause={lowCause(low)}
      tone={low.almost_full ? "trouble" : "attention"}
      quiet
      fixes={
        inSight
          ? undefined
          : [
              {
                label: low.older ? "Show older runners" : "Show disk",
                onPress: () => onShow(low.pool, lowTab(low)),
              },
            ]
      }
    >
      {lowSaid(low, now)}
    </Notice>
  );
}

/** **A pool's line in the list, its low disk said in it**: in place of a line that needs nothing,
 *  and after what the pool needs already. */
export function withDisk(state: PoolState, disk: PoolDiskShown | undefined): PoolState {
  if (disk?.low == null) return state;
  if (state.tone === "ok" || state.tone === "news")
    return { tone: disk.almost_full ? "bad" : "wait", says: disk.low };
  const apart = state.says.endsWith("…") ? " " : ". ";
  return { ...state, says: `${state.says}${apart}${disk.low}` };
}
