// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback } from "react";

/**
 * **Keeps the keyboard where it was working when a Notice goes** (WCAG 2.4.3): where the control
 * it was on leaves the page, it goes on to the Notice now in that place, or the one before it, or
 * the element marked `data-focus-fallback`. Put the ref on an element that stays.
 */
export function useFocusKept(): (within: HTMLElement | null) => (() => void) | undefined {
  return useCallback((within: HTMLElement | null) => {
    if (within === null) return undefined;
    // A Notice's box: its line, and what it opened under the line.
    const BOX = '[data-scope="notice"][data-part="root"]';
    // One folded away takes no focus.
    const notices = () =>
      [...within.querySelectorAll<HTMLElement>(BOX)].filter((box) => !box.closest("[hidden]"));
    /** What the keyboard was last on, and the place of its Notice among those shown. */
    let was: { on: Element; at: number } | undefined;
    const into = (event: FocusEvent) => {
      const on = event.target as Element;
      const box = on.closest<HTMLElement>(BOX);
      was = box === null ? undefined : { on, at: notices().indexOf(box) };
    };
    const goOn = () => {
      if (was === undefined || was.on.isConnected) return;
      const at = was.at;
      was = undefined;
      const active = document.activeElement;
      if (active !== null && active !== document.body) return;
      const left = notices();
      const next = left[Math.min(at, left.length - 1)];
      // Never onto an answer that grants (ADR 0097 §6).
      const button = next?.querySelector('[data-variant="grants"]')
        ? null
        : next?.querySelector<HTMLElement>("button:not([disabled])");
      (button ?? within.querySelector<HTMLElement>("[data-focus-fallback]"))?.focus();
    };
    // A press elsewhere takes the keyboard's place with it, though nothing there takes focus.
    const away = (event: Event) => {
      if (was !== undefined && !was.on.contains(event.target as Node)) was = undefined;
    };
    const page = within.ownerDocument;
    page.addEventListener("pointerdown", away, true);
    const watch = new MutationObserver(goOn);
    watch.observe(within, { childList: true, subtree: true });
    within.addEventListener("focusin", into);
    return () => {
      watch.disconnect();
      page.removeEventListener("pointerdown", away, true);
      within.removeEventListener("focusin", into);
    };
  }, []);
}
