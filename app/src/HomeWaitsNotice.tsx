// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import { commands, type HomeWaits, type PlaneId } from "./bindings";
import { Notice } from "./Notice";
import { everyWhileShown } from "./whileShown";

/** How long the session host may take to answer before the window says that it waits: most answers
 *  come at once. */
export const QUIET_FOR_MS = 30_000;

/** How often it is looked at again. */
export const LOOKED_AT_EVERY_MS = 15_000;

/** What the Notice says of `waits`. */
export function waitsSaid(waits: HomeWaits): string {
  const why = waits.why?.replace(/\.$/, "") ?? "it has not answered yet";
  return (
    "A paired phone shows nothing of this project's chats until purlis's session host has said " +
    `which secrets to mask in them: ${why}. purlis asks it again by itself, at most a minute apart.`
  );
}

/**
 * **Why a paired phone shows none of a project's chats for now** (#10619): the window waits for the
 * project's session host to say what it masks. Said once that takes longer than {@link QUIET_FOR_MS},
 * and only where a phone is paired. It goes by itself once the host has answered.
 */
export function HomeWaitsNotice({ plane }: { plane: PlaneId }) {
  const [said, setSaid] = useState<{ plane: PlaneId; waits: HomeWaits }>();
  const [dismissed, setDismissed] = useState<number>();
  useEffect(() => {
    let gone = false;
    const look = async () => {
      let waits: HomeWaits | undefined;
      try {
        const now = await commands.homeWaits(plane);
        if (now.status === "ok" && now.data && isLong(now.data)) {
          const phones = await commands.phonesShown();
          if (phones.status === "ok" && phones.data?.phones.length > 0) waits = now.data;
        }
      } catch {
        // What cannot be read shows nothing.
      }
      if (!gone) setSaid(waits && { plane, waits });
    };
    void look();
    const stop = everyWhileShown(LOOKED_AT_EVERY_MS, () => void look());
    return () => {
      gone = true;
      stop();
    };
  }, [plane]);
  if (said?.plane !== plane || said.waits.since === dismissed) return null;
  const { waits } = said;
  return (
    <Notice
      cause={`home-waits:${plane}`}
      tone="attention"
      label="Not shown on your phone yet"
      onDismiss={() => setDismissed(waits.since)}
    >
      {waitsSaid(waits)}
    </Notice>
  );
}

const isLong = (waits: HomeWaits) => Date.now() - waits.since * 1000 >= QUIET_FOR_MS;
