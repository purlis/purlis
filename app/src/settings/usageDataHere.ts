// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect } from "react";
import { readUsageData, useUsageData, type HeldUsageData } from "../usageDataAnswers";

/** How many rows of the page are drawn now. */
let drawn = 0;
const readAgain = () => void readUsageData();

/**
 * **Usage data as Settings shows it** (#10708, spec #10702): what this window holds
 * (`usageDataAnswers.ts`), read again each time the page is opened and as the window comes to the
 * front, since a send may have left meanwhile. While it cannot be read there is no `standing`, so
 * the page claims nothing that may be out of date.
 */
export function useUsageDataHere(): HeldUsageData {
  const held = useUsageData();
  useEffect(() => {
    drawn += 1;
    if (drawn === 1) {
      readAgain();
      window.addEventListener("focus", readAgain);
    }
    return () => {
      drawn -= 1;
      if (drawn === 0) window.removeEventListener("focus", readAgain);
    };
  }, []);
  return held.unread === undefined ? held : { ...held, standing: undefined };
}
