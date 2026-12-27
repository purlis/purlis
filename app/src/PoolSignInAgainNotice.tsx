// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import { commands, POOL_SIGN_INS_WANTED, type PoolSignInAgain } from "./bindings";
import { listen } from "./here";
import { Notice } from "./Notice";
import { namesSaid } from "./pools";

/** What the Notice of one pool says: its new runner, its ended sign-ins, or both. */
function signInAgainSaid({ pool, profiles, ended }: PoolSignInAgain): string {
  const said: string[] = [];
  if (profiles.length > 0)
    said.push(
      `Pool ${pool} has a new runner, and new chats start there. Sign in again on it: ${namesSaid(profiles)}.`,
    );
  if (ended.length === 1)
    said.push(
      `A sign-in on pool ${pool} ended, so chats on it stop there. Sign in again: ${namesSaid(ended)}.`,
    );
  if (ended.length > 1)
    said.push(
      `Sign-ins on pool ${pool} ended, so chats on them stop there. Sign in again: ${namesSaid(ended)}.`,
    );
  return said.join(" ");
}

/**
 * **A pool's new runner needs its profiles signed in again** (#10174): an update, Update runner or
 * a change of image made it beside the old one, whose sign-ins stay there until its chats end. One
 * Notice for each pool, naming the profiles. The core keeps them, so a window opened later still
 * says it, and it goes once each is signed in there or the old runner's sign-ins have followed.
 *
 * **Or a sign-in on it ended** (#10438): its harness could not renew it, so every chat on it stops.
 * The same Notice says so once for the pool, whatever number of chats stopped.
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
      {pools.map((one) => (
        <Notice
          key={one.pool}
          cause={`pool-sign-in-again:${one.pool}`}
          tone="attention"
          label={
            one.profiles.length > 0
              ? `Pool ${one.pool} has a new runner`
              : `Sign in again on pool ${one.pool}`
          }
          link={{ label: "Open Pools settings", onPress: onOpenPools }}
        >
          {signInAgainSaid(one)}
        </Notice>
      ))}
    </>
  );
}
