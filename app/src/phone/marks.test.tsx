// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Acted } from "./home";
import { useMarks } from "./marks";
import { INSTALL, SHOWN } from "./sample";

const MADE: Acted = { class: "done", outcome: { done: {} } };

describe("a mark whose page is gone", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  /** A mark sent, and what answers it. */
  const marking = () => {
    let answer: (acted: Acted) => void = () => undefined;
    const sends = () => new Promise<Acted>((done) => (answer = done));
    const { result, unmount } = renderHook(() => useMarks(sends, SHOWN));
    act(() => result.current.mark(INSTALL, { seen: {} }));
    expect(result.current.isMarking(INSTALL)).toBe(true);
    return { answers: () => answer(MADE), unmount };
  };

  // React reads `window` at each state update, so one made after a test file's DOM is taken down
  // throws, and fails the whole run.
  const takeDownTheDom = () => vi.stubGlobal("window", undefined);

  it("leaves no timer behind when it was made before the page went", async () => {
    const { answers, unmount } = marking();
    await act(async () => answers());
    expect(vi.getTimerCount()).toBe(1);

    unmount();
    takeDownTheDom();

    expect(() => vi.advanceTimersByTime(60_000)).not.toThrow();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("starts no timer when its answer comes after the page went", async () => {
    const { answers, unmount } = marking();

    unmount();
    answers();
    await Promise.resolve();

    expect(vi.getTimerCount()).toBe(0);
  });
});
