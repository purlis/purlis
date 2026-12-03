// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { Terminal } from "@xterm/xterm";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as Bench from "./bench";

/**
 * **The bench's `next pane`, pressed on the strip's `+`** (#7737). Since #4758 a press on `New
 * tab` opens a tab of one empty pane and starts nothing, so a job that pressed it and waited for
 * a terminal waited out its 30 seconds on the benchmark Mac: "next pane: no pane opened", in
 * both arms, on every attempt. The window below is drawn the way the real one answers.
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

function aTerminal(): Terminal {
  const element = document.createElement("div");
  return {
    element,
    onRender: () => ({ dispose: () => undefined }),
  } as unknown as Terminal;
}

function aButton(words: string, pressed: () => void, label?: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.textContent = words;
  if (label !== undefined) button.setAttribute("aria-label", label);
  button.addEventListener("click", pressed);
  return button;
}

/** An empty pane as `EmptyPane` draws it, shown or not: jsdom lays nothing out. */
function anEmptyPane(shown: boolean, newShell: () => void): HTMLElement {
  const pane = document.createElement("div");
  pane.setAttribute("data-testid", "empty-pane");
  pane.getBoundingClientRect = () => ({ width: shown ? 600 : 0 }) as DOMRect;
  pane.append(
    aButton("New chat", () => {
      throw new Error("New chat opens the picker, which the benchmark cannot answer");
    }),
    aButton("New shell", newShell),
  );
  return pane;
}

/**
 * The strip's `+`: a press draws a new tab's empty pane a render later, and its New shell opens
 * session `session` there. `hidden` is an empty pane of a tab not in front, already drawn.
 */
function aStrip(session: number, { hidden = false } = {}): void {
  if (hidden)
    document.body.append(
      anEmptyPane(false, () => {
        throw new Error("the shell was opened in a tab that is not in front");
      }),
    );
  const plus = aButton(
    "+",
    () =>
      setTimeout(() => {
        document.body.append(anEmptyPane(true, () => bench.paneOpened(session, aTerminal(), "/p")));
      }, 50),
    "New tab",
  );
  document.body.append(plus);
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

it("opens a shell in the empty pane that New tab drew, and answers with its session", async () => {
  aStrip(7);

  const state = await finished({ kind: "next pane", press: "New tab" });

  expect(state?.trouble).toBeUndefined();
  expect(state).toMatchObject({ running: false, result: { session: 7 } });
  expect((window.charterBench as Bench.Bench).subject()).toBe(7);
});

it("presses New shell in the tab in front, not in an empty pane of a tab behind it", async () => {
  aStrip(8, { hidden: true });

  const state = await finished({ kind: "next pane", press: "New tab" });

  expect(state?.trouble).toBeUndefined();
  expect(state).toMatchObject({ running: false, result: { session: 8 } });
});
