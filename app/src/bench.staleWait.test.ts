// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { Terminal } from "@xterm/xterm";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as Bench from "./bench";

/**
 * **A job's wait that has run out is no later job's** (main's budget run, job 144880330642).
 * A `switch` that its pane answered left its 30-second give-up running, and when it went off it
 * cleared whichever job was waiting for a pane then: the burst bench's `next pane` 30 seconds
 * after the first case's switches, whose shell opened (its tab in front) and was never heard,
 * "next pane: no pane opened (in front: shell 12)".
 */

let bench: typeof Bench;

beforeEach(async () => {
  vi.useFakeTimers({
    toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame", "performance"],
  });
  vi.stubEnv("VITE_E2E", "1");
  vi.resetModules();
  bench = await import("./bench");
  bench.attach();
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllEnvs();
  document.body.replaceChildren();
});

function aTerminal(): Terminal {
  const element = document.createElement("div");
  document.body.append(element);
  return { element, onRender: () => ({ dispose: () => undefined }) } as unknown as Terminal;
}

function aButton(words: string, pressed: () => void, label?: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.textContent = words;
  if (label !== undefined) button.setAttribute("aria-label", label);
  button.addEventListener("click", pressed);
  return button;
}

/** A tab on the strip, called `name`, whose press shows session `session`'s kept terminal again. */
function aTab(name: string, session: number): void {
  const kept = aTerminal();
  bench.paneOpened(session, kept, "/p");
  // Kept off the window while its tab is behind (`keptTerminals.ts`).
  kept.element?.remove();
  const strip = document.querySelector('[data-strip="Tabs"]') ?? document.createElement("div");
  strip.setAttribute("data-strip", "Tabs");
  document.body.append(strip);
  const tab = aButton(name, () => {
    if (kept.element) document.body.append(kept.element);
    bench.paneShownAgain(session, kept);
  });
  tab.setAttribute("role", "tab");
  strip.append(tab);
}

/** The strip's `+`, whose new tab's New shell opens session `session` `afterMs` later. */
function aPlus(session: number, afterMs: number): void {
  const plus = aButton(
    "+",
    () => {
      const pane = document.createElement("div");
      pane.setAttribute("data-testid", "empty-pane");
      pane.getBoundingClientRect = () => ({ width: 600 }) as DOMRect;
      pane.append(
        aButton("New shell", () =>
          setTimeout(() => bench.paneOpened(session, aTerminal(), "/p"), afterMs),
        ),
      );
      document.body.append(pane);
    },
    "New tab",
  );
  document.body.append(plus);
}

async function finished(plan: Bench.Plan, stepMs = 100, withinMs = 60_000) {
  const seam = window.charterBench as Bench.Bench;
  seam.begin(plan);
  for (let waited = 0; waited <= withinMs; waited += stepMs) {
    const state = seam.poll();
    if (!state.running) return state;
    await vi.advanceTimersByTimeAsync(stepMs);
  }
  return undefined;
}

it("hears the pane a next pane opened, whatever an earlier switch had waited for", async () => {
  aTab("light", 3);
  const switched = await finished({ kind: "switch", tab: "light", sentinel: "LIGHT" });
  expect(switched?.trouble).toBeUndefined();

  // Most of the switch's 30 seconds go by, then a next pane whose shell opens as they run out.
  await vi.advanceTimersByTimeAsync(29_500);
  aPlus(12, 1_000);
  const state = await finished({ kind: "next pane", press: "New tab" });

  expect(state?.trouble).toBeUndefined();
  expect(state).toMatchObject({ running: false, result: { session: 12 } });
});
