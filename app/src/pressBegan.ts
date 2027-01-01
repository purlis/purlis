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
 * It is said on `performance.now()`'s clock, which every hold is kept on (`noticeSettle.ts`): that
 * only goes forward, so a step of the wall clock changes nothing. The events' own clock can drift
 * from it, which `eventClock.ts` follows.
 *
 * **One thing is taken on trust**: that an engine dates a press's click as it is made. Were one
 * dated as the page handles it, over {@link LANDS_WITHIN_MS} after its release, it would count as a
 * press of its own, made then.
 */

import { eventClock, type EventClock } from "./eventClock";

/**
 * How long after its release a press's `click` may be made, on the events' own clock. A click of
 * the same press is made at once, or a little later where a touch waits to be no double tap. One
 * made later is a press of its own, with no pointer and no key: a screen reader's.
 */
const LANDS_WITHIN_MS = 500;

/** The keys that answer: Return and Space press what they are on, Esc a dialog's safe answer. */
const PRESS_KEYS = new Set(["Enter", " ", "Escape"]);

/** The clock the hand's events are dated on, and that of a click no pointer and no key made: the
 *  page may date that one itself, so the one says nothing of the other. */
const HAND = eventClock();
const ALONE = eventClock();

/** A press. Its times are as its events said them, `undefined` where one said none. */
type Press = {
  on: EventClock;
  /** When it began, and when the page came to that. */
  stamp: number | undefined;
  came: number;
  /** The key that made it, where one did. */
  key?: string;
  /** When it was let go, once it was. */
  ended?: { stamp: number | undefined };
  clicked?: boolean;
};

/** Each pointer's press under way, and the keyboard's last. Kept apart, so a release that was never
 *  heard of one says nothing of another. */
const pointers = new Map<number, Press>();
let key: Press | undefined;
/** The press of them, or the screen reader's, that was heard last: the one landing now. */
let landing: Press | undefined;

/** When `event` says it was made, or `undefined` where it says no time. */
const stampOf = (event: Event) => (event.timeStamp > 0 ? event.timeStamp : undefined);

/** Whether a `click` whose event said `stamp` is `press`'s own. */
function lands(press: Press, event: Event, stamp: number | undefined): boolean {
  if (press.ended === undefined) return true;
  // React Aria clicks by itself where a long touch brought no click: that one is the touch's,
  // however late the page came to it.
  if (press.key === undefined && press.clicked !== true && !event.isTrusted) return true;
  // Nothing says how long after its release this is, and a press has one click.
  if (press.ended.stamp === undefined || stamp === undefined) return press.clicked !== true;
  const after = stamp - press.ended.stamp;
  return after >= 0 && after <= LANDS_WITHIN_MS;
}

/** Each press's start, its end and its click, heard before anything acts on them. */
function heard(event: Event) {
  const now = performance.now();
  const stamp = stampOf(event);
  /** A press that begins with `event`. One whose event alone says no time was made before anything
   *  stood, so it waits; where the engine gives none, it was made as the page came to it. */
  const begins = (on: EventClock): Press => ({
    on,
    stamp,
    came: stamp === undefined && !on.silent() ? -Infinity : now,
  });
  const pointer = (event as PointerEvent).pointerId;
  switch (event.type) {
    case "pointerdown":
      // A new one: the last of this pointer was let go, if only where the window could not hear it.
      landing = begins(HAND);
      pointers.set(pointer, landing);
      break;
    case "pointerup":
      landing = pointers.get(pointer);
      if (landing !== undefined) landing.ended ??= { stamp };
      pointers.delete(pointer);
      break;
    case "pointercancel":
      if (landing !== undefined && landing === pointers.get(pointer)) landing = undefined;
      pointers.delete(pointer);
      break;
    case "keydown": {
      const pressed = event as KeyboardEvent;
      if (pressed.repeat || !PRESS_KEYS.has(pressed.key)) break;
      // Another key pressed while one is held begins nothing later. The same one again was let go
      // unheard.
      const held = key !== undefined && key.ended === undefined && key.key !== pressed.key;
      if (key === undefined || !held) key = { ...begins(HAND), key: pressed.key };
      // macOS never says that a key pressed with Command is let go: it counts as let go at once.
      if (pressed.metaKey) key.ended ??= { stamp };
      landing = key;
      break;
    }
    case "keyup":
      if (!PRESS_KEYS.has((event as KeyboardEvent).key)) break;
      if (key !== undefined) key.ended ??= { stamp };
      landing = key;
      break;
    case "click":
      if (landing === undefined || !lands(landing, event, stamp)) {
        landing = { ...begins(ALONE), ended: { stamp } };
        ALONE.hears(stamp, now);
      }
      landing.clicked = true;
      // It was let go by now, heard or not: a later click is none of it.
      landing.ended ??= { stamp };
      return;
    case "blur":
      // The window lost the keyboard: an element's own blur, heard here too as a press moves the
      // keyboard to it, ends nothing.
      if (event.target === event.currentTarget) {
        landing = key = undefined;
        pointers.clear();
      }
      return;
  }
  HAND.hears(stamp, now);
}

const HEARD = [
  // No press, but what comes before most of them: it says how far apart the clocks are.
  "pointermove",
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

/** **When the press landing now began**, on `performance.now()`'s clock and never later than the page
 *  came to it: `-Infinity` where its event alone says no time, and now where none was heard. */
export function pressBegan(): number {
  if (landing === undefined) return performance.now();
  const { on, stamp, came } = landing;
  return stamp === undefined ? came : Math.min(came, on.onThePage(stamp));
}
