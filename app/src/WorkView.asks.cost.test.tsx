// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { WorkModel } from "./bindings";
import { forgetShown, windowShown } from "./test-shown";
import { WorkView } from "./WorkView";
import { SOME_WORK } from "./workRows.fixtures";

/**
 * **The Work view asks once for one return to the window** (W6): the window shown again, its
 * focus and the watcher's sweep each say "ask again" at once, and each ask of the Work model
 * starts git three times per clone of the workspace. A reason to ask that comes while an ask is
 * in flight is answered by that ask.
 */

afterEach(() => {
  cleanup();
  clearMocks();
  forgetShown();
});

const PLANE = "/home/dev/plane";

/** A core whose `work_model` answers only when the test lets it. */
function core() {
  let asks = 0;
  const waiting: (() => void)[] = [];
  mockIPC((cmd) => {
    if (cmd !== "work_model") return null;
    asks += 1;
    return new Promise<WorkModel>((answer) => waiting.push(() => answer(SOME_WORK)));
  });
  return {
    asks: () => asks,
    /** Answers every ask in flight. */
    answer: () => act(() => waiting.splice(0).forEach((one) => one())),
  };
}

const view = (changed: number) => (
  <StrictMode>
    <WorkView plane={PLANE} workspace="alpha" changed={changed} onShowChat={() => {}} />
  </StrictMode>
);

const settle = () => act(() => new Promise((done) => setTimeout(done, 30)));

describe("the Work view's asks", () => {
  it("asks once when it opens, even drawn twice in strict mode", async () => {
    const { asks, answer } = core();
    render(view(0));
    await settle();
    expect(asks()).toBe(1);
    await answer();
    await screen.findByText("Port the picker");
  });

  it("asks once for a return to the window that its focus and the watcher also say", async () => {
    const { asks, answer } = core();
    const { rerender } = render(view(0));
    await settle();
    await answer();
    await screen.findByText("Port the picker");
    const first = asks();

    // Back to the window: shown again, then its focus, then the watcher's sweep of the plane.
    act(() => windowShown(false));
    act(() => windowShown(true));
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    rerender(view(1));
    await settle();
    expect(asks()).toBe(first + 1);

    // Once it is answered, the next reason asks again.
    await answer();
    rerender(view(2));
    await waitFor(() => expect(asks()).toBe(first + 2));
    await answer();
  });
});
