// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useMemo, useSyncExternalStore } from "react";
import { everyWhileShown } from "./whileShown";

/**
 * **The window's one clock for what a row says in minutes** (#4564, #3032): a chat row's time
 * in its state (`stateClock.ts`), an Inbox row's or a Notice's age (`InboxRow.tsx`). It imports
 * nothing of the person's state or the core, so a part that draws an age with no window around
 * it (the theme specimen) can use it.
 */

/** How often a row's time is read again. A row says minutes, so half of one is enough. It is
 *  read on the window's one beat (`whileShown.ts`): not while the window is hidden, and at once
 *  when it is shown again, so a row is never drawn with the minutes it had when the window went. */
const TICK_MS = 30_000;
let nowMs = 0;
/** Whether `nowMs` was read since the clock last stopped: a row drawn before the clock starts
 *  draws the time it starts with, and is not drawn again for the start. */
let nowRead = false;
let stopTicking: (() => void) | undefined;
const tickers = new Set<() => void>();

/** The time a story has pinned (`stories.testkit.ts`'s `pinnedNow`), or nothing: the window's. */
let pinnedMs: number | undefined;

/**
 * **The window's now** (#8114, R-607): `Date.now()`, unless a story has pinned it. Every read of
 * the time behind an age the window draws goes through it (`useNow`, Your hosts, a skill
 * source's last check), so a story's picture says the same age on any day.
 */
export function clockNow(): number {
  return pinnedMs ?? Date.now();
}

/**
 * **Pins the window's now at `ms`, or clears the pin** with `undefined`. For the story kit alone
 * (`pinnedNow`, `advance`): the window never pins it. With `redraw`, every row that reads the
 * clock is drawn again; without, as a story's first render pins it, the rows read the pin the
 * next time they read the clock, and no other part is updated during that render.
 */
export function pinClock(ms: number | undefined, redraw = true): void {
  pinnedMs = ms;
  // A clock that ticked holds the time it just read; one that did not reads it when next asked.
  const ticked = redraw && tickers.size > 0;
  if (ticked) tick();
  nowRead = ticked;
}

/** Whether a story has pinned the window's now. */
export const clockPinned = (): boolean => pinnedMs !== undefined;

function tick(): void {
  nowMs = clockNow();
  for (const one of [...tickers]) one();
}

/** The clock's time, read once when it is first asked for after the clock stopped. */
function nowAsRead(): number {
  if (!nowRead) {
    nowMs = clockNow();
    nowRead = true;
  }
  return nowMs;
}

function everyTick(listener: () => void): () => void {
  tickers.add(listener);
  if (stopTicking === undefined) {
    nowAsRead();
    stopTicking = everyWhileShown(TICK_MS, tick);
  }
  return () => {
    tickers.delete(listener);
    if (tickers.size === 0) {
      stopTicking?.();
      stopTicking = undefined;
      nowRead = false;
    }
  };
}

/**
 * **The row's clock, now** (#4564): the same one beat every row's time is read on, twice a
 * minute, so what a row says in minutes changes at most once a minute.
 */
export function useNow(): number {
  return useSyncExternalStore(everyTick, nowAsRead, nowAsRead);
}

/** **The row's clock, now, as a `Date`**: `useNow`'s, the same object until the clock moves. */
export function useNowDate(): Date {
  const now = useNow();
  return useMemo(() => new Date(now), [now]);
}
