// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **What chats said is shown for ten minutes without a link** (#10351), and then let go of: a
 *  value learned on the computer meanwhile can't be masked here before the next one. */
import { useEffect, useState } from "react";

const HIDDEN_AFTER = 10 * 60_000;

/** Whether the computer has not been `reached` for {@link HIDDEN_AFTER}. */
export function useIsHidden(reached: boolean): boolean {
  const [isHidden, setIsHidden] = useState(false);
  useEffect(() => {
    if (reached) return;
    const since = Date.now();
    const look = () => {
      if (Date.now() - since >= HIDDEN_AFTER) setIsHidden(true);
    };
    const timer = setTimeout(() => setIsHidden(true), HIDDEN_AFTER);
    // No timer runs while the app is behind others: the time is looked at as it comes back.
    document.addEventListener("visibilitychange", look);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", look);
      setIsHidden(false);
    };
  }, [reached]);
  return isHidden;
}
