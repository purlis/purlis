// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { Terminal } from "@xterm/xterm";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as Bench from "./bench";

/**
 * **The bench's moves among the tabs of the L2 layouts** (#8795), as main's budget run first ran
 * them: a tab found by its name once it is split, and an artifact's tab waited for until its page
 * is open. jsdom lays nothing out, so each element says its own size.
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

function sized<T extends HTMLElement>(element: T, width = 600): T {
  element.getBoundingClientRect = () => ({ width, height: width ? 400 : 0 }) as DOMRect;
  return element;
}

/** The strip, made once. */
function theStrip(): HTMLElement {
  let strip = document.querySelector<HTMLElement>('[data-strip="Tabs"]');
  if (strip === null) {
    strip = document.createElement("div");
    strip.setAttribute("data-strip", "Tabs");
    document.body.append(strip);
  }
  return strip;
}

/**
 * A tab on the strip as `ChatRows` draws it: its name in its label part, and, where it is split,
 * the picture's words after it (`TabPicture`), which a screen reader hears and a person never
 * reads as its name.
 */
function aTab(name: string, tab: number, { split }: { split?: number } = {}): HTMLElement {
  const cell = document.createElement("div");
  cell.setAttribute("data-drop-tab", String(tab));
  const button = document.createElement("button");
  button.setAttribute("role", "tab");
  button.setAttribute("aria-selected", "false");
  const label = document.createElement("span");
  label.setAttribute("data-scope", "tabs");
  label.setAttribute("data-part", "label");
  label.textContent = name;
  button.append(label);
  if (split !== undefined) {
    const words = document.createElement("span");
    words.className = "hidden-words";
    words.textContent = `, split, ${split} panes`;
    button.append(words);
  }
  cell.append(button);
  theStrip().append(cell);
  return button;
}

function aTerminal(): Terminal {
  return {
    element: document.createElement("div"),
    onRender: () => ({ dispose: () => undefined }),
  } as unknown as Terminal;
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

it("finds a split tab by its name, not by the words its picture adds", async () => {
  // Main's budget run (job 144264854885): the second shell moved beside the first found no
  // `shell 8`, since the first move had split it and its button read `shell 8, split, 2 panes`.
  const button = aTab("shell 8", 3, { split: 2 });
  button.addEventListener("click", () => {
    button.setAttribute("aria-selected", "true");
    bench.paneOpened(9, aTerminal(), "/p");
  });

  const state = await finished({ kind: "select tab", tab: "shell 8" });

  expect(state?.trouble).toBeUndefined();
  expect((state?.result as { session: number }).session).toBe(9);
});

it("answers the name of a split tab in front as the name it is found by", async () => {
  aTab("shell 8", 3, { split: 2 }).setAttribute("aria-selected", "true");
  setTimeout(() => bench.paneOpened(9, aTerminal(), "/p"), 20);

  const state = await finished({ kind: "next pane" });

  expect(state?.trouble).toBeUndefined();
  expect((state?.result as { tab: string }).tab).toBe("shell 8");
});

/** An artifact's pane of tab `tab`, as `ArtifactTab` draws it: its frame, whose page opens later. */
function anArtifactPane(tab: number): { pane: HTMLElement; frame: HTMLElement } {
  const pane = sized(document.createElement("div"));
  pane.setAttribute("data-drop-tab", String(tab));
  pane.setAttribute("data-drop-pane", "1");
  const view = document.createElement("div");
  view.setAttribute("data-testid", "view-pane-artifact");
  const frame = sized(document.createElement("div"));
  frame.setAttribute("data-testid", "artifact-frame");
  view.append(frame);
  pane.append(view);
  return { pane, frame };
}

it("waits, without pressing it, until an artifact's tab in front has its page open", async () => {
  // Main's budget run: the away tab was opened while the page's first open was still in flight,
  // and the shell started in it never reached a pane. The case waits for the page first.
  const button = aTab("Bench page", 5);
  button.setAttribute("aria-selected", "true");
  let pressed = false;
  button.addEventListener("click", () => {
    pressed = true;
  });
  const { pane, frame } = anArtifactPane(5);
  document.body.append(pane);
  setTimeout(() => bench.pageOpened(frame), 80);
  const from = performance.now();

  const state = await finished({ kind: "layout shown", tabId: "5" });

  expect(state?.trouble).toBeUndefined();
  expect(performance.now() - from).toBeGreaterThanOrEqual(80);
  expect(pressed).toBe(false);
});

it("says what is missing when an artifact's page never opens", async () => {
  aTab("Bench page", 5).setAttribute("aria-selected", "true");
  document.body.append(anArtifactPane(5).pane);

  const state = await finished({ kind: "layout shown", tabId: "5", patienceMs: 100 });

  expect(state?.trouble).toBe("tab 5 was never shown whole: pane 1's page is not open");
});
