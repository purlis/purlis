// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { Terminal } from "@xterm/xterm";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as Bench from "./bench";

/**
 * **The bench's `pane switch`** (#8012 item 1): L2 is "tab or pane switch", and a pane switch is
 * the keyboard moving to another pane of the tab in front, both on screen. A person does it by
 * pressing the pane (`SessionPane`'s `take`, on `mousedown`), and it is over at the frame after
 * the window has marked that pane focused with the keyboard in its terminal. The window below
 * answers the way `LayoutPanes` and `SessionPane` do, a render after the press.
 */

let bench: typeof Bench;

beforeEach(async () => {
  vi.stubEnv("VITE_E2E", "1");
  vi.resetModules();
  bench = await import("./bench");
  bench.attach();
});

afterEach(() => {
  vi.unstubAllEnvs();
  document.body.replaceChildren();
});

/** The frames of the tab in front, one per pane, as `LayoutPanes` draws them. */
const frames: HTMLElement[] = [];

/**
 * A pane of session `session` in the tab in front: its frame, its holder (whose `mousedown` is
 * `take`) and its terminal. `takes` is whether a press gives it the keyboard; `afterMs` is how
 * long the window takes to mark it.
 */
function aPane(session: number, { takes = true, afterMs = 40 } = {}): HTMLElement {
  const frame = document.createElement("div");
  frame.className = "pane-frame pane-headed";
  const holder = document.createElement("div");
  holder.setAttribute("data-testid", "pane");
  const element = document.createElement("div");
  const textarea = document.createElement("textarea");
  element.append(textarea);
  holder.append(element);
  frame.append(holder);
  holder.addEventListener("mousedown", () => {
    if (!takes) return;
    setTimeout(() => {
      for (const other of frames) other.removeAttribute("data-focused");
      frame.setAttribute("data-focused", "true");
      textarea.focus();
    }, afterMs);
  });
  frames.push(frame);
  document.body.append(frame);
  const terminal = {
    element,
    textarea,
    focus: () => textarea.focus(),
    onRender: () => ({ dispose: () => undefined }),
  } as unknown as Terminal;
  bench.paneOpened(session, terminal, "/p");
  return frame;
}

async function finished(plan: Bench.Plan, withinMs = 3_000) {
  const seam = window.charterBench as Bench.Bench;
  seam.begin(plan);
  const until = performance.now() + withinMs;
  while (performance.now() < until) {
    const state = seam.poll();
    if (!state.running) return state;
    await new Promise((next) => setTimeout(next, 20));
  }
  return undefined;
}

afterEach(() => {
  frames.length = 0;
});

it("times a press on the other pane until it is marked focused with the keyboard in it", async () => {
  const light = aPane(1);
  aPane(2);

  const state = await finished({ kind: "pane switch", session: 1 });

  expect(state?.trouble).toBeUndefined();
  expect(state?.result).toMatchObject({ session: 1 });
  expect((state?.result as { ms: number }).ms).toBeGreaterThanOrEqual(35);
  expect(light.hasAttribute("data-focused")).toBe(true);
});

it("switches back and forth between the two panes of a tab", async () => {
  aPane(1);
  const heavy = aPane(2);

  expect((await finished({ kind: "pane switch", session: 1 }))?.trouble).toBeUndefined();
  const back = await finished({ kind: "pane switch", session: 2 });

  expect(back?.trouble).toBeUndefined();
  expect(heavy.hasAttribute("data-focused")).toBe(true);
});

it("says so when the pane never takes the keyboard, rather than timing nothing", async () => {
  aPane(1, { takes: false });
  aPane(2);

  const state = await finished({ kind: "pane switch", session: 1, patienceMs: 200 });

  expect(state?.trouble).toMatch(/the pane of session 1 never took the keyboard/);
});

it("says so when no pane of that session is on screen", async () => {
  aPane(2);

  const state = await finished({ kind: "pane switch", session: 9 });

  expect(state?.trouble).toMatch(/no pane of session 9 is on screen/);
});
