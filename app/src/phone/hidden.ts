// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **What chats said is shown for ten minutes without a link** (#10351), and then let go of: a
 *  value learned on the computer meanwhile can't be masked here before the next one. */
import { useEffect, useState } from "react";
import { AWAY_AT_MOST } from "./memory";

/** Whether the computer has not been `reached` for {@link AWAY_AT_MOST}: from when `awaySince`
 *  says, where that is known, and else from when this is first asked. */
export function useIsHidden(reached: boolean, awaySince?: () => number | undefined): boolean {
  const [isHidden, setIsHidden] = useState(false);
  useEffect(() => {
    if (reached) return;
    const since = awaySince?.() ?? Date.now();
    const look = () => {
      if (Date.now() - since >= AWAY_AT_MOST) setIsHidden(true);
    };
    const timer = setTimeout(() => setIsHidden(true), since + AWAY_AT_MOST - Date.now());
    // No timer runs while the app is behind others: the time is looked at as it comes back.
    document.addEventListener("visibilitychange", look);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", look);
      setIsHidden(false);
    };
  }, [reached, awaySince]);
  return isHidden;
}
