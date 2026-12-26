// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type SlowMoment } from "./bindings";
import { countsHotChats, eventHandled, frontTabIs } from "./slowLog";
import { GIVEN_UP_MS, LINE_EVERY_MS, percentile, timeKeys, timeTyping } from "./typingTimes";

/**
 * **The typing probe times a key from the terminal to the frame its echo is drawn in, and writes
 * a line only once one was slow** (`typingTimes.ts`), with no word of what was typed.
 */

type Typing = Extract<SlowMoment, { kind: "typing" }>;

let written: Typing[];
let frame: (() => void) | undefined;

beforeEach(() => {
  vi.useFakeTimers({ now: 1_793_000_000_000 });
  written = [];
  frame = undefined;
  vi.spyOn(commands, "recordSlow").mockImplementation((moment) => {
    if (moment.kind === "typing") written.push(moment);
    return Promise.resolve({ status: "ok", data: null });
  });
});

afterEach(() => {
  timeTyping(false);
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const pane = () => timeKeys((then) => (frame = then));

/** One key typed in `keys`, echoed, parsed and drawn after so long each. */
function key(keys: ReturnType<typeof pane>, echo: number, parse: number, drawnIn: number) {
  keys.typed("a");
  vi.advanceTimersByTime(echo);
  const parsed = keys.output();
  vi.advanceTimersByTime(parse);
  parsed?.();
  vi.advanceTimersByTime(drawnIn);
  frame?.();
  // Between two keys, so the next is not typed into a chat being written to.
  vi.advanceTimersByTime(60);
}

describe("a percentile", () => {
  it("is the nearest rank", () => {
    const hundred = Array.from({ length: 100 }, (_, n) => n + 1);
    expect(percentile(hundred, 50)).toBe(50);
    expect(percentile(hundred, 99)).toBe(99);
    expect(percentile([7, 8, 9], 50)).toBe(8);
    expect(percentile([7, 8, 9], 99)).toBe(9);
    expect(percentile([7], 50)).toBe(7);
    expect(percentile([], 99)).toBe(0);
  });
});

describe("the typing probe", () => {
  it("writes nothing while it is off, however slow the key", () => {
    key(pane(), 900, 1, 1);
    expect(written).toEqual([]);
  });

  it("writes nothing while every key is quick", () => {
    timeTyping(true);
    const keys = pane();
    key(keys, 20, 8, 16);
    key(keys, 30, 8, 16);
    expect(written).toEqual([]);
  });

  it("writes each step's percentiles over every key since the last line once one was slow", () => {
    timeTyping(true);
    const keys = pane();
    key(keys, 10, 4, 16);
    key(keys, 20, 5, 16);
    key(keys, 300, 6, 40);

    expect(written).toHaveLength(1);
    expect(written[0]).toMatchObject({
      kind: "typing",
      ms: 346,
      since: 1_793_000_000_000,
      keys: 3,
      streaming: 0,
      hops: [
        { name: "echo", n: 3, p50_ms: 20, p99_ms: 300 },
        { name: "parse", n: 3, p50_ms: 5, p99_ms: 6 },
        { name: "frame", n: 3, p50_ms: 16, p99_ms: 40 },
        { name: "all", n: 3, p50_ms: 41, p99_ms: 346 },
      ],
    });
  });

  it("says what the window's thread did while the slowest key waited, and not before", () => {
    const hot = countsHotChats(() => 7);
    const front = frontTabIs("steward 3");
    timeTyping(true);
    const keys = pane();
    eventHandled("before-the-key");
    keys.typed("a");
    eventHandled("plane-changed");
    vi.advanceTimersByTime(200);
    keys.output()?.();
    frame?.();
    front();
    hot();

    expect(written[0]).toMatchObject({
      hot: 7,
      front: "steward 3",
      events: [{ name: "plane-changed", n: 1 }],
    });
  });

  it("puts a second line off until ten seconds after the first, with every key between", () => {
    timeTyping(true);
    const keys = pane();
    key(keys, 200, 1, 1);
    key(keys, 200, 1, 1);
    key(keys, 200, 1, 1);
    expect(written).toHaveLength(1);

    vi.advanceTimersByTime(LINE_EVERY_MS);

    expect(written.map((line) => line.keys)).toEqual([1, 2]);
  });

  it("does not take output parsed before the key's own for its echo", () => {
    timeTyping(true);
    const keys = pane();
    const earlier = keys.output();
    keys.typed("a");
    vi.advanceTimersByTime(150);
    earlier?.();
    frame?.();
    expect(written).toEqual([]);

    keys.output()?.();
    frame?.();

    expect(written[0]).toMatchObject({ keys: 1, ms: 150 });
  });

  it("counts a key typed while the chat was being written to", () => {
    timeTyping(true);
    const keys = pane();
    keys.output();
    vi.advanceTimersByTime(10);
    key(keys, 200, 1, 1);
    expect(written[0]).toMatchObject({ keys: 1, streaming: 1 });
  });

  it("does not time a report of the terminal's own, nor a key never echoed", () => {
    timeTyping(true);
    const keys = pane();
    keys.typed("\x1b[I");
    vi.advanceTimersByTime(200);
    expect(keys.output()).toBeUndefined();

    keys.typed("a");
    vi.advanceTimersByTime(GIVEN_UP_MS);
    keys.output()?.();
    frame?.();

    expect(written).toEqual([]);
  });

  it("writes what it owes as it is turned off", () => {
    timeTyping(true);
    const keys = pane();
    key(keys, 200, 1, 1);
    key(keys, 300, 1, 1);

    timeTyping(false);

    expect(written.map((line) => line.ms)).toEqual([202, 302]);
  });

  it("holds nothing of what was typed", () => {
    timeTyping(true);
    const keys = pane();
    keys.typed("hunter2");
    vi.advanceTimersByTime(200);
    keys.output()?.();
    frame?.();

    expect(written).toHaveLength(1);
    expect(JSON.stringify(written)).not.toContain("hunter2");
  });
});
