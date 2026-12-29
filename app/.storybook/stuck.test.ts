// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ASKED_EVERY, STACKS, STUCK_AFTER, watchForStuck, type PageDebugger } from "./stuck";

/** A page that answers, or not, as the test says, and pauses where `at` says it is. */
function aPage() {
  const state = { answers: true, open: true, lastFrame: 0, at: "scrollAgain" as string | null };
  const sent: string[] = [];
  let heard: Parameters<PageDebugger["on"]>[1] = () => undefined;
  let answerNow = () => {};
  const page: PageDebugger = {
    on: (_, listener) => (heard = listener),
    send: async (method) => {
      if (!state.open) throw new Error("Target closed");
      sent.push(method);
      if (method === "Runtime.evaluate") {
        if (!state.answers) await new Promise<void>((done) => (answerNow = done));
        return { result: { value: state.lastFrame } };
      }
      if (method === "Debugger.pause" && state.at !== null)
        heard({
          callFrames: [
            {
              functionName: state.at,
              url: "http://localhost:1/src/ui/list/List.tsx?v=2",
              location: { lineNumber: 6, columnNumber: 2 },
            },
          ],
        });
      return {};
    },
  };
  return { page, state, sent, answer: () => answerNow() };
}

describe("a story page that stops answering (#10979)", () => {
  const said: string[] = [];
  const watch = (page: PageDebugger) =>
    void watchForStuck(
      page,
      () => "Fold in dark",
      (line) => said.push(line),
    );

  beforeEach(() => {
    said.length = 0;
    vi.useFakeTimers();
  });
  afterEach(() => vi.useRealTimers());

  it("prints its stack, each time where the page is, and lets it go on", async () => {
    const { page, state, sent } = aPage();
    state.answers = false;
    watch(page);
    await vi.advanceTimersByTimeAsync(STUCK_AFTER - 1);
    expect(said).toEqual([]);
    await vi.advanceTimersByTimeAsync(20_000);
    expect(said[0]).toBe("Fold in dark: the page has not answered for 30 s. Its stack:");
    expect(said).toHaveLength(1 + STACKS);
    expect(said[1]).toContain("at scrollAgain (/src/ui/list/List.tsx:7:3)");
    expect(sent.filter((one) => one === "Debugger.resume")).toHaveLength(STACKS);
  });

  it("says so when no script runs in it", async () => {
    const { page, state } = aPage();
    state.answers = false;
    state.at = null;
    watch(page);
    await vi.advanceTimersByTimeAsync(STUCK_AFTER + STACKS * 6_000);
    expect(said).toHaveLength(1 + STACKS);
    expect(said[1]).toContain("inside the browser's own code");
  });

  it("says when it answers again, and is asked on", async () => {
    const { page, state, sent, answer } = aPage();
    state.answers = false;
    watch(page);
    await vi.advanceTimersByTimeAsync(STUCK_AFTER + 20_000);
    state.answers = true;
    // It drew nothing while it was blocked, which is not a second thing to say.
    state.lastFrame = STUCK_AFTER + 1;
    answer();
    await vi.advanceTimersByTimeAsync(1);
    state.lastFrame = 0;
    await vi.advanceTimersByTimeAsync(ASKED_EVERY);
    expect(said.at(-1)).toBe("Fold in dark: the page answers again, after 50 s");
    expect(sent.filter((one) => one === "Runtime.evaluate")).toHaveLength(2);
  });

  it("is told from one that answers and draws nothing, said once", async () => {
    const { page, state } = aPage();
    state.lastFrame = STUCK_AFTER + 1;
    watch(page);
    await vi.advanceTimersByTimeAsync(ASKED_EVERY * 3);
    expect(said).toEqual(["Fold in dark: the page answers, but has drawn no frame for 30 s"]);
  });

  it("is not a page that answers, nor one that closed", async () => {
    const { page, state, sent } = aPage();
    watch(page);
    await vi.advanceTimersByTimeAsync(ASKED_EVERY * 5);
    state.open = false;
    await vi.advanceTimersByTimeAsync(ASKED_EVERY * 5);
    expect(said).toEqual([]);
    expect(sent.filter((one) => one === "Runtime.evaluate")).toHaveLength(6);
  });
});
