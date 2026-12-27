// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { commands, type TypingHop } from "./bindings";
import { listen, thisWindow, untilStopped } from "./here";
import { isTyped } from "./noEcho";
import { causes, type Causes } from "./slowLog";

/**
 * **How long a key typed in a chat takes to reach the screen, and where the time goes**: a probe,
 * off until Settings › You › Diagnostics' *Time typing* turns it on, and off again once the person
 * closes the window or quits (`docs/spec.md`, L1: key to screen in 50 ms at most). Closing the main
 * window only hides it, with this page still there, so the core says when it was closed
 * ({@link TYPING_NOT_TIMED}).
 *
 * Each key is stamped at four points of its way through the window:
 *
 * - **echo**: from xterm handing the key over (`onData`) to the first output the chat's view is
 *   sent after it. The core's whole half is in it, which the core times itself (`core entry`,
 *   `core lane` and `core host`, `purlis_core::slowlog::keys`) and adds as it writes the line;
 * - **parse**: from there until the terminal has parsed that output (its write's callback), the
 *   wait for the frame that writes it included;
 * - **frame**: from there to the next frame, the one xterm draws it in;
 * - **all**: the three together. Nothing here sees the paint itself, nor the time before xterm is
 *   handed the key.
 *
 * Once a key takes {@link SLOW_KEY_MS} or longer, one `typing` line goes to the slow log
 * (`slowLog.ts`) with the median and 99th percentile of each, over every key since the last line,
 * and what the window's thread did while the slowest key waited. At most one line every
 * {@link LINE_EVERY_MS}, so the probe's own writing is never in the keys it times.
 *
 * **Never what was typed, nor in which chat**: times and counts alone.
 *
 * What it cannot tell: whether the output after a key is that key's echo. A key typed while the
 * chat was already being written to may read as too quick, so those are counted (`streaming`). A
 * key a program answers with nothing (a password) is let go of after {@link GIVEN_UP_MS}.
 */

/** A key this long or longer on its way to the screen is written down: the core's threshold for a
 *  typing line, twice L1. */
export const SLOW_KEY_MS = 100;

/** The least time between two lines. */
export const LINE_EVERY_MS = 10_000;

/** How long a key is waited for: past it, what comes is not its echo. */
export const GIVEN_UP_MS = 10_000;

/** Output this soon before a key says the chat was being written to as it was typed. */
export const STREAMING_MS = 50;

/** The most keys one line is made of, the newest: as many as the core keeps. */
const MOST_KEYS = 512;

/** A key drawn: how long each step took. */
type Drawn = { echo: number; parse: number; frame: number; all: number; streaming: boolean };

/** A key on its way: when it was typed, and when output came after it. */
type Waiting = { at: number; streaming: boolean; output?: number };

/** The event the core sends this window as it is closed (`typingtimed.rs`). */
const TYPING_NOT_TIMED = "typing-not-timed";

let on = false;

/** Stops listening for the window's close: there while typing is timed. */
let stopListening: (() => void) | undefined;

/** Who is told each time {@link typingIsTimed} answers anew. */
const following = new Set<() => void>();

/** The keys drawn since the last line, from when the first of them was typed. */
let drawn: Drawn[] = [];
let since: number | undefined;

/** The slowest of them, and what the window's thread did while it waited. */
let slowest: { ms: number; did: Causes } | undefined;

/** When the last line was written, and the timer of one put off until it may be. */
let writtenAt = -Infinity;
let putOff: ReturnType<typeof setTimeout> | undefined;

/** What the window's thread has done since the key that waits was typed, while one waits. */
let doing: (() => Causes) | undefined;

/** Whether typing is being timed in this window. */
export function typingIsTimed(): boolean {
  return on;
}

/** Calls `told` each time typing starts or stops being timed, until the answer is called. */
export function onTypingTimed(told: () => void): () => void {
  following.add(told);
  return () => void following.delete(told);
}

/** Starts timing typing in this window, from nothing, or stops: what is still owed is written. The
 *  core is told, which times its half of each key only meanwhile. */
export function timeTyping(turnedOn: boolean): void {
  if (on === turnedOn) return;
  if (on && slowest !== undefined && slowest.ms >= SLOW_KEY_MS) writeLine();
  on = turnedOn;
  // A core that cannot be told leaves its half out of the line, and nothing else.
  void commands.timeTyping(turnedOn).catch(() => {});
  stopListening?.();
  stopListening = turnedOn
    ? untilStopped(listen(TYPING_NOT_TIMED, () => timeTyping(false)))
    : undefined;
  clearTimeout(putOff);
  putOff = undefined;
  doing?.();
  doing = undefined;
  startLineAgain();
  writtenAt = -Infinity;
  for (const told of following) told();
}

function startLineAgain(): void {
  drawn = [];
  since = undefined;
  slowest = undefined;
}

/** What a pane tells the probe. */
export interface KeyTimes {
  /** Input went to the program, as xterm's `onData` gave it. */
  typed(data: string): void;
  /** Output arrived for the view the pane draws: what to call once the terminal has parsed it, or
   *  nothing where no key waits for it. */
  output(): (() => void) | undefined;
}

/** Times one pane's keys, while typing is timed. */
export function timeKeys(
  nextFrame: (then: () => void) => unknown = (then) => requestAnimationFrame(then),
): KeyTimes {
  let waiting: Waiting[] = [];
  let lastOutput = -Infinity;
  return {
    typed(data) {
      if (!on || !isTyped(data)) return;
      const at = performance.now();
      waiting = waiting.filter((key) => at - key.at < GIVEN_UP_MS);
      if (waiting.length === 0) {
        doing?.();
        doing = causes();
      }
      since ??= Date.now();
      waiting.push({ at, streaming: at - lastOutput < STREAMING_MS });
    },
    output() {
      if (!on) {
        if (waiting.length > 0) waiting = [];
        return undefined;
      }
      const output = performance.now();
      lastOutput = output;
      const echoed = waiting.filter((key) => key.output === undefined);
      if (echoed.length === 0) return undefined;
      for (const key of echoed) key.output = output;
      return () => {
        const parsed = performance.now();
        nextFrame(() => {
          const frame = performance.now();
          waiting = waiting.filter((key) => !echoed.includes(key));
          if (!on) return;
          const did = (doing ?? causes())();
          doing = waiting.length > 0 ? causes() : undefined;
          for (const key of echoed) {
            // Turned off and on again meanwhile, or its frame withheld from a hidden window.
            if (frame - key.at >= GIVEN_UP_MS) continue;
            keep(
              {
                echo: output - key.at,
                parse: parsed - output,
                frame: frame - parsed,
                all: frame - key.at,
                streaming: key.streaming,
              },
              did,
            );
          }
          writeIfSlow();
        });
      };
    },
  };
}

function keep(key: Drawn, did: Causes): void {
  drawn.push(key);
  if (drawn.length > MOST_KEYS) drawn.shift();
  if (slowest === undefined || key.all > slowest.ms) slowest = { ms: key.all, did };
}

/** Writes the line where a key was slow enough for one, now or once one may be written. */
function writeIfSlow(): void {
  if (slowest === undefined || slowest.ms < SLOW_KEY_MS || putOff !== undefined) return;
  const wait = writtenAt + LINE_EVERY_MS - performance.now();
  if (wait <= 0) writeLine();
  else
    putOff = setTimeout(() => {
      putOff = undefined;
      writeLine();
    }, wait);
}

function writeLine(): void {
  if (slowest === undefined || drawn.length === 0) return;
  const at = Date.now();
  // A log that cannot be written is let go, as a stall's line is.
  void commands
    .recordSlow({
      kind: "typing",
      ms: Math.round(slowest.ms),
      at,
      since: since ?? at,
      window: thisWindow(),
      keys: drawn.length,
      streaming: drawn.filter((key) => key.streaming).length,
      hops: (["echo", "parse", "frame", "all"] as const).map((name) =>
        hop(
          name,
          drawn.map((key) => key[name]),
        ),
      ),
      ...slowest.did,
    })
    .catch(() => {});
  writtenAt = performance.now();
  startLineAgain();
}

function hop(name: string, took: readonly number[]): TypingHop {
  const sorted = [...took].sort((a, b) => a - b);
  return {
    name,
    n: sorted.length,
    p50_ms: Math.round(percentile(sorted, 50)),
    p99_ms: Math.round(percentile(sorted, 99)),
  };
}

/** The smallest of `sorted` that `percent` % of them are no larger than (the nearest rank), or 0
 *  of none: the core's own (`purlis_core::slowlog::keys::percentile`). */
export function percentile(sorted: readonly number[], percent: number): number {
  return sorted[Math.max(1, Math.ceil((sorted.length * percent) / 100)) - 1] ?? 0;
}
