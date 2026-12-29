// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { Notice } from "../Notice";
import { dismissSetupLeft, type SetupLeft } from "../pools";

/** Where a setup was to run its chats, by its kind on Where. */
const PLACES: Readonly<Record<string, string>> = {
  docker: "in Docker on this machine",
  "remote-docker": "in Docker on another machine",
  cluster: "on a Kubernetes cluster",
};

/** What the setup replaced had, in a sentence: its pool, or what was chosen for one not made. */
function whatItHad({ pool, name, kind }: SetupLeft): string {
  if (pool !== null) return `Pool ${pool} is kept, in Settings › Pools.`;
  const place = kind === null ? undefined : PLACES[kind];
  const none = "It had made no pool, so there is none to finish.";
  if (name !== null)
    return `${none} Its name was ${name}${place ? `, and it was to run ${place}` : ""}.`;
  return place ? `${none} It was to run ${place}.` : none;
}

/**
 * **The setup Add a pool replaced, said once** (#9952): the half-typed one this window's Add
 * dropped, or the one this tab was on when Add was pressed in another window, since Pool setup's
 * choices are one file for the machine. It stands until dismissed or the next start.
 */
export function SetupLeftNotice({ left }: { left: SetupLeft }) {
  return (
    <Notice
      cause="pool-setup.left"
      tone="news"
      title={
        left.elsewhere
          ? "Pool setup was started over in another window"
          : "Your unfinished setup was dropped"
      }
      onDismiss={dismissSetupLeft}
    >
      {whatItHad(left)}
    </Notice>
  );
}
