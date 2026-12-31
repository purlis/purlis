// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **When the press under way began** (#11035): what the settle guard on an answer that grants
 * (`useSettledPlace`) measures. A press lands as the pointer or the key is let go, so one begun
 * before its answer had stood would count if it were held long enough.
 *
 * On `performance.now()`, as every hold is (`noticeSettle.ts`).
 */

/** How long after its release a press still lands: its `click` follows at once. */
const LANDS_WITHIN_MS = 50;

/** The press under way or just let go, or none. */
let press: { at: number; endedAt?: number } | undefined;

/** The press's start and its end, heard before anything acts on them. */
function heard(event: Event) {
  const now = performance.now();
  switch (event.type) {
    case "pointerdown":
      // A new one: the last was let go, if only where the window could not hear it.
      press = { at: now };
      return;
    case "keydown": {
      const { key, repeat } = event as KeyboardEvent;
      if (repeat || (key !== "Enter" && key !== " ")) return;
      // A key pressed while the pointer is held begins nothing earlier.
      if (press === undefined || press.endedAt !== undefined) press = { at: now };
      return;
    }
    case "pointerup":
    case "keyup":
      if (press !== undefined && press.endedAt === undefined) press = { ...press, endedAt: now };
      return;
    default:
      // Cancelled, or the window lost the keyboard: an element's own blur, heard here too as a
      // press moves the keyboard to it, ends nothing.
      if (event.type !== "blur" || event.target === window) press = undefined;
  }
}

if (typeof window !== "undefined") {
  for (const type of ["pointerdown", "pointerup", "pointercancel", "keydown", "keyup", "blur"]) {
    window.addEventListener(type, heard, { capture: true, passive: true });
  }
}

/** **When the press landing now began**: now, for one with no pointer and no key of its own (a
 *  screen reader's). */
export function pressBegan(): number {
  const now = performance.now();
  if (press === undefined) return now;
  const landed = press.endedAt !== undefined && now - press.endedAt > LANDS_WITHIN_MS;
  return landed ? now : press.at;
}
