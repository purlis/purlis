// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useLayoutEffect, useState } from "react";
import { type Measured, measuredFrom } from "./madeOf";
import type { Size } from "./paneDrop";

/**
 * **The room an element gives the panes**, as it is resized (#4766): nothing until it has been
 * laid out with some width and height (jsdom never lays out), so nothing folds before then. Held
 * outside React's state: a dragged side column or Panel changes it at each pixel (#11106).
 */
export function usePaneRoom(): [(element: HTMLElement | null) => void, Measured<Size | undefined>] {
  const [element, setElement] = useState<HTMLElement | null>(null);
  const [room] = useState(() => measuredFrom<Size | undefined>(undefined));
  useLayoutEffect(() => {
    if (element === null) return;
    const measure = () => {
      const box = element.getBoundingClientRect();
      room.is(
        box.width > 0 && box.height > 0
          ? { width: Math.round(box.width), height: Math.round(box.height) }
          : undefined,
      );
    };
    measure();
    const watching = new ResizeObserver(measure);
    watching.observe(element);
    return () => watching.disconnect();
  }, [element, room]);
  const at = useCallback((one: HTMLElement | null) => setElement(one), []);
  return [at, room];
}
