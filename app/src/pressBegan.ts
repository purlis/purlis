// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **When the press landing now began** (#11035, #11194): the one place every settle guard on an
 * answer that grants asks, in a row, a Notice, a dialog or a page. A guard measures from here to
 * when its answer came to stand, and never reads a clock of its own for the press.
 *
 * - **From when the hand made it**, which its event carries (`event.timeStamp`), never from when
 *   the page came to it: on a busy page a press waits in the browser's queue, and that wait is no
 *   time the answer stood.
 * - **From its start**: a press lands as the pointer or the key is let go, so one begun before its
 *   answer had stood would count if it were held long enough.
 *
 * `event.timeStamp` is on `performance.now()`'s clock, which every hold is kept on
 * (`noticeSettle.ts`): it only goes forward, so a step of the wall clock changes nothing.
 */

/**
 * How long after its release a press's `click` may be made, on the events' own clock. A click of
 * the same press is made at once, or a little later where a touch waits to be no double tap. One
 * made later is a press of its own, with no pointer and no key: a screen reader's.
 */
const LANDS_WITHIN_MS = 500;

/** What `event.timeStamp` may be ahead of `performance.now()` by: each is rounded by itself. */
const ROUNDED_BY_MS = 1;

/** The keys that answer: Return and Space press what they are on, Esc a dialog's safe answer. */
const PRESS_KEYS = new Set(["Enter", " ", "Escape"]);

/** A press: when it began, when it was let go once it was, and whether its click came. */
type Press = { at: number; key?: string; endedAt?: number; clicked?: boolean };

/** The pointer's press and the keyboard's, under way or let go. Kept apart, so a release that was
 *  never heard of the one says nothing of the other. */
let pointer: Press | undefined;
let key: Press | undefined;
/** The press of the two, or the screen reader's, that was heard last: the one landing now. */
let landing: Press | undefined;

/**
 * **When the hand made `event`.** One that cannot be right (none, or a time still to come, so on
 * another clock) is taken as made before anything stood: its press waits, and never counts as
 * made now.
 */
function madeAt(event: Event): number {
  const at = event.timeStamp;
  return at > 0 && at <= performance.now() + ROUNDED_BY_MS ? at : -Infinity;
}

/** Whether a `click` made at `at` is `press`'s own. */
function lands(press: Press, event: Event, at: number): boolean {
  if (press.endedAt === undefined) return true;
  // React Aria clicks by itself where a long touch brought no click: that one is the touch's,
  // however late the page came to it.
  if (press === pointer && press.clicked !== true && !event.isTrusted) return true;
  const after = at - press.endedAt;
  return after >= 0 && after <= LANDS_WITHIN_MS;
}

/** Each press's start, its end and its click, heard before anything acts on them. */
function heard(event: Event) {
  const at = madeAt(event);
  switch (event.type) {
    case "pointerdown":
      // A new one: the last was let go, if only where the window could not hear it.
      landing = pointer = { at };
      return;
    case "pointerup":
      if (pointer !== undefined) pointer.endedAt ??= at;
      landing = pointer;
      return;
    case "keydown": {
      const pressed = event as KeyboardEvent;
      if (pressed.repeat || !PRESS_KEYS.has(pressed.key)) return;
      // Another key pressed while one is held begins nothing later. The same one again was let go
      // unheard, as macOS lets go of a key held with Command.
      const held = key !== undefined && key.endedAt === undefined && key.key !== pressed.key;
      if (!held) key = { at, key: pressed.key };
      landing = key;
      return;
    }
    case "keyup":
      if (!PRESS_KEYS.has((event as KeyboardEvent).key)) return;
      if (key !== undefined) key.endedAt ??= at;
      landing = key;
      return;
    case "click":
      if (landing === undefined || !lands(landing, event, at)) landing = { at, endedAt: at };
      landing.clicked = true;
      // It was let go by now, heard or not: a later click is none of it.
      landing.endedAt ??= at;
      return;
    case "pointercancel":
      if (landing === pointer) landing = undefined;
      pointer = undefined;
      return;
    default:
      // The window lost the keyboard: an element's own blur, heard here too as a press moves the
      // keyboard to it, ends nothing.
      if (event.target === event.currentTarget) landing = pointer = key = undefined;
  }
}

const HEARD = [
  "pointerdown",
  "pointerup",
  "pointercancel",
  "keydown",
  "keyup",
  "click",
  "blur",
] as const;

if (typeof window !== "undefined") {
  for (const type of HEARD) {
    window.addEventListener(type, heard, { capture: true, passive: true });
  }
}

/** **When the press landing now began**, on `performance.now()`'s clock: `-Infinity` where its
 *  event does not say, and now where none was heard. */
export function pressBegan(): number {
  return landing?.at ?? performance.now();
}
