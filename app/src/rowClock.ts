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
 * **Pins the window's now at `ms`, or clears the pin** with `undefined`, and redraws every row
 * that reads it. For the story kit alone (`pinnedNow`, `advance`): the window never pins it.
 */
export function pinClock(ms: number | undefined): void {
  pinnedMs = ms;
  if (tickers.size > 0) tick();
  else nowRead = false;
}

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
