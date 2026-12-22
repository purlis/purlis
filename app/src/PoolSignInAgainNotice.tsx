// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import { commands, POOL_SIGN_INS_WANTED, type PoolSignInAgain } from "./bindings";
import { listen } from "./here";
import { Notice } from "./Notice";
import { namesSaid } from "./pools";

/**
 * **A pool's new runner needs its profiles signed in again** (#10174): an update, Update runner or
 * a change of image made it beside the old one, whose sign-ins stay there until its chats end. One
 * Notice for each pool, naming the profiles. The core keeps them, so a window opened later still
 * says it, and it goes once each is signed in there or the old runner's sign-ins have followed.
 */
export function PoolSignInAgainNotice({ onOpenPools }: { onOpenPools: () => void }) {
  const [pools, setPools] = useState<readonly PoolSignInAgain[]>([]);

  useEffect(() => {
    let gone = false;
    const read = () =>
      void commands
        .poolsSignInAgain()
        .then((answer) => {
          // A core that answers nothing has no Notice to draw.
          if (!gone && answer.status === "ok") setPools(answer.data ?? []);
        })
        .catch(() => undefined);
    read();
    const listening = listen(POOL_SIGN_INS_WANTED, () => {
      if (!gone) read();
    }).catch(() => undefined);
    return () => {
      gone = true;
      void listening.then((stop) => stop?.()).catch(() => undefined);
    };
  }, []);

  return (
    <>
      {pools.map(({ pool, profiles }) => (
        <Notice
          key={pool}
          cause={`pool-sign-in-again:${pool}`}
          tone="attention"
          label={`Pool ${pool} has a new runner`}
          link={{ label: "Open Pools settings", onPress: onOpenPools }}
        >
          {`Pool ${pool} has a new runner, and new chats start there. Sign in again on it: ${namesSaid(profiles)}.`}
        </Notice>
      ))}
    </>
  );
}
