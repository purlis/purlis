// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **How far the clock events are dated on is from the page's** (#11194): what turns an event's
 * `timeStamp` into a time on `performance.now()`'s clock. The two are one clock by the standard, but
 * in WebKit they are reported to drift apart on a page open for long (WebKit bug 217099). Dates
 * ahead of the page's clock, or far behind it, would make every press too early for good, and its
 * answer impossible.
 *
 * What is seen of an event is its **lag**: when the page came to it, less when it says it was made.
 * That is how far the clocks are apart, and what the event waited in the queue, which is never less
 * than nothing. So:
 *
 * - **a lag less than what is known is taken at once**: the clocks are no further apart than that;
 * - **a greater one is a page held up, until it has held still for {@link STEADY_MS}**, and then it
 *   is the clocks'. What one hold kept waiting lags less the later it was made, so it never holds
 *   still; a page that handles its events as they come does, drifted or not.
 *
 * **No span of time is kept**, which a long hold, or a person who was away, would outlast: what is
 * known stands until events say otherwise. So a slow drift is followed as the pointer moves, and a
 * jump over a sleep at the first event, or a second later where the events fell behind.
 *
 * **Where nothing was heard yet** the clocks are taken to agree, as the standard has them, and a
 * page held up at its first event is read right. Where they moved apart with no event since, the
 * first one cannot tell a hold from a drift: dated ahead, it is taken as made when the page came to
 * it, and dated behind, as older than it is, until the next a second later.
 */
export type EventClock = {
  /** An event that said `stamp` (`undefined` for none) was come to at `now`. */
  hears: (stamp: number | undefined, now: number) => void;
  /** When, on the page's clock, an event that said `stamp` was made. */
  onThePage: (stamp: number) => number;
  /** Whether the last event heard said no time, as where the engine gives none. */
  silent: () => boolean;
};

/** How long, on the events' clock, a lag holds still before it is the clocks', not a hold's. */
const STEADY_MS = 1000;

/** What lags may differ by and be held still: a page with a little to do between its events. */
const STILL_WITHIN_MS = 250;

export function eventClock(): EventClock {
  let apart = 0;
  let silent = false;
  /** The greater lags heard one after another, near each other: since when, and their bounds. */
  let run: { since: number; least: number; most: number } | undefined;
  return {
    hears(stamp, now) {
      silent = stamp === undefined;
      if (stamp === undefined) return;
      const lag = now - stamp;
      if (lag <= apart) {
        apart = lag;
        run = undefined;
        return;
      }
      const least = Math.min(lag, run?.least ?? lag);
      const most = Math.max(lag, run?.most ?? lag);
      if (run === undefined || most - least > STILL_WITHIN_MS) {
        run = { since: stamp, least: lag, most: lag };
        return;
      }
      run = { since: run.since, least, most };
      if (stamp - run.since < STEADY_MS) return;
      apart = least;
      run = undefined;
    },
    onThePage: (stamp) => stamp + apart,
    silent: () => silent,
  };
}
