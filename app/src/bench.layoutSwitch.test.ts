// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { Terminal } from "@xterm/xterm";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as Bench from "./bench";

/**
 * **The bench's `layout switch`** (L2, #8795): a tab holds a layout (#4758), not one chat, so a
 * switch to it is over once the whole layout is back: every pane it holds laid out with what it
 * shows. The window below is drawn the way the real one answers a press on a tab: the strip marks
 * it at once, and its panes come a render later. jsdom lays nothing out, so each element says
 * its own size.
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

/** Says it is `width` wide, as a laid-out element would. */
function sized<T extends HTMLElement>(element: T, width = 600): T {
  element.getBoundingClientRect = () => ({ width, height: width ? 400 : 0 }) as DOMRect;
  return element;
}

/** A pane's frame of tab `tab`, as `LayoutPanes` marks it, holding `inside`. */
function aFrame(tab: number, pane: number, ...inside: HTMLElement[]): HTMLElement {
  const frame = sized(document.createElement("div"));
  frame.className = "pane-frame";
  frame.setAttribute("data-drop-tab", String(tab));
  frame.setAttribute("data-drop-pane", String(pane));
  frame.append(...inside);
  return frame;
}

function anEmptyPane(): HTMLElement {
  const pane = sized(document.createElement("div"));
  pane.setAttribute("data-testid", "empty-pane");
  return pane;
}

/**
 * The strip with tab `name` (id `tab`) on it: a press marks it chosen, and `layout` is drawn
 * `afterMs` later in the panes' room, as the window draws the tab in front alone.
 */
function aTab(name: string, tab: number, layout: () => HTMLElement[], afterMs = 30): HTMLElement {
  let strip = document.querySelector<HTMLElement>('[data-strip="Tabs"]');
  if (strip === null) {
    strip = document.createElement("div");
    strip.setAttribute("data-strip", "Tabs");
    document.body.append(strip);
  }
  let room = document.querySelector<HTMLElement>(".panes");
  if (room === null) {
    room = document.createElement("div");
    room.className = "panes";
    document.body.append(room);
  }
  // The id is on the tab's cell, around the tab itself (`ChatStrip`'s `TabCell`).
  const cell = document.createElement("div");
  cell.setAttribute("data-drop-tab", String(tab));
  const button = document.createElement("button");
  button.setAttribute("role", "tab");
  button.setAttribute("aria-selected", "false");
  button.textContent = name;
  cell.append(button);
  const panes = room;
  button.addEventListener("click", () => {
    for (const one of document.querySelectorAll('[role="tab"]'))
      one.setAttribute("aria-selected", String(one === button));
    panes.replaceChildren();
    setTimeout(() => panes.replaceChildren(...layout()), afterMs);
  });
  strip.append(cell);
  return button;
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

it("ends a switch to an empty tab at the frame after its empty pane is laid out", async () => {
  aTab("New tab", 4, () => [aFrame(4, 1, anEmptyPane())], 60);

  const state = await finished({ kind: "layout switch", tabId: "4" });

  expect(state?.trouble).toBeUndefined();
  const result = state?.result as { ms: number; panes: number };
  expect(result.panes).toBe(1);
  // Not before the pane was drawn, 60 ms after the press.
  expect(result.ms).toBeGreaterThanOrEqual(60);
});

/** A view tab's pane as `ViewPane` draws it, reading (`aria-busy`) until `readsMs` have passed. */
function aView(title: string, readsMs: number): HTMLElement {
  const section = sized(document.createElement("section"));
  section.className = "view-pane";
  section.setAttribute("aria-label", title);
  const body = document.createElement("div");
  body.setAttribute("aria-busy", "true");
  section.append(body);
  setTimeout(() => {
    body.removeAttribute("aria-busy");
    body.textContent = "No dispatches yet";
  }, readsMs);
  return section;
}

it("ends a switch to a view tab only once its view has finished reading", async () => {
  aTab("Dispatches", 5, () => [aFrame(5, 1, aView("Dispatches", 150))], 10);

  const state = await finished({ kind: "layout switch", tabId: "5" });

  expect(state?.trouble).toBeUndefined();
  expect((state?.result as { ms: number }).ms).toBeGreaterThanOrEqual(160);
});

/**
 * An artifact's tab as `ArtifactTab` draws it: its frame at once, and the page's webview laid over
 * it once the core has opened it, `opensMs` later, which `ArtifactFrame` tells the bench.
 */
function anArtifact(name: string, opensMs: number): HTMLElement {
  const section = sized(document.createElement("section"));
  section.className = "view-pane view-alone artifact-tab";
  section.setAttribute("aria-label", name);
  section.setAttribute("data-testid", "view-pane-artifact");
  const frame = sized(document.createElement("div"));
  frame.setAttribute("data-testid", "artifact-frame");
  section.append(frame);
  setTimeout(() => bench.pageOpened(frame), opensMs);
  return section;
}

it("ends a switch to an artifact's tab only once its page is open over its frame", async () => {
  aTab("Backlog state", 6, () => [aFrame(6, 1, anArtifact("Backlog state", 150))], 10);

  const state = await finished({ kind: "layout switch", tabId: "6" });

  expect(state?.trouble).toBeUndefined();
  expect((state?.result as { ms: number }).ms).toBeGreaterThanOrEqual(160);
});

it("says the artifact's page never opened, when it does not", async () => {
  aTab("Backlog state", 6, () => [aFrame(6, 1, anArtifact("Backlog state", 60_000))], 10);

  const state = await finished({ kind: "layout switch", tabId: "6", patienceMs: 300 });

  expect(state?.trouble).toMatch(/tab 6 never came back whole: pane 1's page is not open/);
});

/** A terminal holding `lines`, as far as the bench reads one: its element and its buffer. */
function aTerminal(lines: string[]): Terminal {
  const element = document.createElement("div");
  return {
    element,
    onRender: () => ({ dispose: () => undefined }),
    buffer: {
      active: {
        length: lines.length,
        getLine: (y: number) => ({ translateToString: () => lines[y] ?? "" }),
      },
    },
  } as unknown as Terminal;
}

/** A pane's frame holding a terminal's holder (`SessionPane`), which `terminal` joins `afterMs`
 *  later and is put back drawn, as a kept terminal is (`keptTerminals.ts`). */
function aTerminalFrame(
  tab: number,
  pane: number,
  session: number,
  terminal: Terminal,
  afterMs: number,
) {
  const holder = sized(document.createElement("div"));
  holder.setAttribute("data-pane-terminal", "");
  setTimeout(() => {
    holder.append(terminal.element as HTMLElement);
    bench.paneShownAgain(session, terminal);
  }, afterMs);
  return aFrame(tab, pane, holder);
}

it("ends a switch to a tab of several panes only once every pane's terminal is back", async () => {
  const heavy = aTerminal(["…", "HEAVY-PANES"]);
  const light = aTerminal(["LIGHT-1"]);
  const late = aTerminal(["LIGHT-2"]);
  bench.paneOpened(1, heavy, "/p");
  bench.paneOpened(2, light, "/p");
  bench.paneOpened(3, late, "/p");
  aTab("steward 1", 7, () => [
    aTerminalFrame(7, 1, 1, heavy, 0),
    aTerminalFrame(7, 2, 2, light, 0),
    aTerminalFrame(7, 3, 3, late, 150),
  ]);

  const state = await finished({ kind: "layout switch", tabId: "7", sentinels: ["HEAVY-PANES"] });

  expect(state?.trouble).toBeUndefined();
  const result = state?.result as { ms: number; panes: number };
  expect(result.panes).toBe(3);
  expect(result.ms).toBeGreaterThanOrEqual(150);
});

it("says which text no pane of the tab shows", async () => {
  const one = aTerminal(["LIGHT-1"]);
  bench.paneOpened(1, one, "/p");
  aTab("steward 1", 7, () => [aTerminalFrame(7, 1, 1, one, 0)]);

  const state = await finished({
    kind: "layout switch",
    tabId: "7",
    sentinels: ["HEAVY-PANES"],
    patienceMs: 300,
  });

  expect(state?.trouble).toMatch(/no pane of it shows HEAVY-PANES/);
});
