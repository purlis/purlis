// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import { commands, POOL_NO_ROOM, type PoolNoRoom } from "./bindings";
import { listen } from "./here";
import { Notice } from "./Notice";

/**
 * **A pool's runner had no room for a send of code or a chat's start** (#10752): how much is free
 * there and what holds the rest, in the core's words, with the way to the pool. One Notice for
 * each pool (cause `pool-no-room:<pool>`), whatever number of tries were refused. It goes once a
 * send or a start there has room; put away, it is back at the next refusal.
 */
export function PoolNoRoomNotice({ onOpenPool }: { onOpenPool: (pool: string) => void }) {
  const [pools, setPools] = useState<readonly PoolNoRoom[]>([]);
  const [putAway, setPutAway] = useState<readonly string[]>([]);
  const [none, setNone] = useState(false);

  useEffect(() => {
    let gone = false;
    const read = () =>
      void commands
        .poolsNoRoom()
        .then((answer) => {
          // A core that answers nothing has no Notice to draw.
          if (!gone && answer.status === "ok") {
            const found = answer.data ?? [];
            setPools((now) => (found.length === 0 ? [] : [...now, ...found]));
            setNone(Array.isArray(answer.data) && found.length === 0);
          }
        })
        .catch(() => undefined);
    read();
    const listening = listen(POOL_NO_ROOM, () => {
      if (!gone) read();
    }).catch(() => undefined);
    return () => {
      gone = true;
      void listening.then((stop) => stop?.()).catch(() => undefined);
    };
  }, []);

  return (
    <>
      {none && (
        <Notice
          cause="pool-no-room:none"
          tone="trouble"
          label="No room"
          onDismiss={() => setNone(false)}
        >
          Every pool had room.
        </Notice>
      )}
      {pools
        .filter((one) => !putAway.includes(one.pool))
        .map((one) => (
          <Notice
            key={`${one.pool}:${one.refusal}`}
            cause={`pool-no-room:${one.pool}`}
            tone="trouble"
            label={`No room on ${one.pool}`}
            link={{ label: "Open pool", onPress: () => onOpenPool(one.said) }}
            onDismiss={() => setPutAway((now) => [...now, one.pool])}
          >
            {one.said}
          </Notice>
        ))}
    </>
  );
}
