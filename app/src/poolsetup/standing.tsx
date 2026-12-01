// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState, type ReactNode } from "react";
import type { PoolSetupStanding } from "../bindings";
import { READS, useRead } from "../reads";
import { everyWhileShown } from "../whileShown";

/** How often Pool setup asks where a pool's link stands: the bar counts the seconds between. */
export const ASK_AGAIN_MS = 2000;

/** Pool `pool`'s standing, asked as it is drawn and every {@link ASK_AGAIN_MS} while shown. */
function Read({
  pool,
  children,
}: {
  pool: string;
  children: (standing: PoolSetupStanding | undefined) => ReactNode;
}) {
  const [asked, setAsked] = useState(0);
  useEffect(() => everyWhileShown(ASK_AGAIN_MS, () => setAsked((was) => was + 1)), []);
  // An answer of nothing is no standing, as none yet is.
  return children(useRead(READS.poolSetupStanding(pool), asked) ?? undefined);
}

/**
 * **Where the made pool's link stands, as the window keeps it** (#7865), handed to what draws
 * it: nothing is asked where Pool setup has made no pool.
 */
export function WithStanding({
  pool,
  children,
}: {
  pool: string | null | undefined;
  children: (standing: PoolSetupStanding | undefined) => ReactNode;
}) {
  return pool ? <Read pool={pool}>{children}</Read> : children(undefined);
}
