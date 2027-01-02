// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The element `list` scrolls in**: itself where it scrolls (a list drawn in part given a
 * height), else its nearest ancestor that scrolls, else the page. React Aria's virtualizer lays
 * the rows out in whichever it is.
 */
export function scrollerOf(list: HTMLElement): HTMLElement {
  for (let at: HTMLElement | null = list; at !== null; at = at.parentElement) {
    const { overflowY } = getComputedStyle(at);
    if (overflowY === "auto" || overflowY === "scroll") return at;
  }
  return (list.ownerDocument.scrollingElement ?? list.ownerDocument.documentElement) as HTMLElement;
}
