// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type SlowMoment } from "./bindings";
import { forgetWorkOpenings, workChatStarted, workOpened } from "./workStart";

/**
 * **The Work view's outcome bar's one timer** (W8, #737, QA-16): from its tab being drawn to a
 * chat started on an item, written to the slow log, and nothing where no chat was started.
 */

const T0 = 1_793_000_000_000;

let written: SlowMoment[];

beforeEach(() => {
  vi.useFakeTimers({ now: T0 });
  written = [];
  vi.spyOn(commands, "recordSlow").mockImplementation((moment) => {
    written.push(moment);
    return Promise.resolve({ status: "ok", data: null });
  });
});

afterEach(() => {
  forgetWorkOpenings();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("the Work view's timer", () => {
  it("runs from the view being drawn to the chat started on an item", () => {
    workOpened("/p", "alpha");
    vi.advanceTimersByTime(42_000);
    workChatStarted("/p", "alpha");

    expect(written).toEqual([{ kind: "work_start", ms: 42_000, at: T0 + 42_000 }]);
  });

  it("writes nothing when no chat is started", () => {
    workOpened("/p", "alpha");
    vi.advanceTimersByTime(600_000);

    expect(written).toEqual([]);
  });

  it("writes nothing for a start in a workspace whose Work view was not opened", () => {
    workOpened("/p", "alpha");
    workOpened("/q", "beta");
    workChatStarted("/p", "beta");

    expect(written).toEqual([]);
  });

  it("counts an opening once: a second chat from it is not a second sample", () => {
    workOpened("/p", "alpha");
    vi.advanceTimersByTime(10_000);
    workChatStarted("/p", "alpha");
    vi.advanceTimersByTime(90_000);
    workChatStarted("/p", "alpha");

    expect(written).toHaveLength(1);
  });

  it("starts again when the view is opened again", () => {
    workOpened("/p", "alpha");
    vi.advanceTimersByTime(3_600_000);
    workOpened("/p", "alpha");
    vi.advanceTimersByTime(8_000);
    workChatStarted("/p", "alpha");

    expect(written).toEqual([{ kind: "work_start", ms: 8_000, at: T0 + 3_608_000 }]);
  });
});
