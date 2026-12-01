// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as Bench from "./bench";

/**
 * **The bench's `dialog open`, pressed on the empty pane's New chat** (#8340, row L14). Since
 * #4758 the strip's `+` opens a tab of one empty pane and no dialog, so a job that pressed
 * `New tab` and waited for the new-chat dialog's Harness row waited for something that never
 * came. What opens that dialog now is the empty pane's own New chat (`e2e/opening.ts`'s
 * `openThePicker`). The window below is drawn the way the real one answers.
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

function aButton(words: string, pressed: () => void): HTMLButtonElement {
  const button = document.createElement("button");
  button.textContent = words;
  button.addEventListener("click", pressed);
  return button;
}

/** The new-chat dialog as `StartChat` draws it: a Harness group, labelled, with one row. */
function theNewChatDialog(): HTMLElement {
  const dialog = document.createElement("div");
  dialog.setAttribute("role", "dialog");
  const label = document.createElement("span");
  label.id = "harness-label";
  label.textContent = "Harness";
  const group = document.createElement("div");
  group.setAttribute("role", "radiogroup");
  group.setAttribute("aria-labelledby", "harness-label");
  const row = document.createElement("input");
  row.type = "radio";
  group.append(row);
  dialog.append(label, group);
  return dialog;
}

/** An empty pane as `EmptyPane` draws it, shown or not: jsdom lays nothing out. Its New chat
 *  draws the dialog a render later. */
function anEmptyPane(shown: boolean, newChat: () => void): HTMLElement {
  const pane = document.createElement("div");
  pane.setAttribute("data-testid", "empty-pane");
  pane.getBoundingClientRect = () => ({ width: shown ? 600 : 0 }) as DOMRect;
  pane.append(
    aButton("New chat", newChat),
    aButton("New shell", () => undefined),
  );
  return pane;
}

const drawsTheDialog = () => setTimeout(() => document.body.append(theNewChatDialog()), 30);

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

it("times New chat in the empty pane in front until the dialog's Harness group lists a row", async () => {
  document.body.append(anEmptyPane(true, drawsTheDialog));

  const state = await finished({ kind: "dialog open", press: "New chat" });

  expect(state?.trouble).toBeUndefined();
  const ms = (state?.result as { ms: number }).ms;
  expect(ms).toBeGreaterThanOrEqual(25);
});

it("presses New chat in the pane in front, not in an empty pane of a tab behind it", async () => {
  document.body.append(
    anEmptyPane(false, () => {
      throw new Error("the dialog was opened from a tab that is not in front");
    }),
    anEmptyPane(true, drawsTheDialog),
  );

  const state = await finished({ kind: "dialog open", press: "New chat" });

  expect(state?.trouble).toBeUndefined();
  expect(state?.result).toMatchObject({ ms: expect.any(Number) });
});

it("says so when no empty pane is in front to press New chat in", async () => {
  document.body.append(aButton("New tab", () => undefined));

  const state = await finished({ kind: "dialog open", press: "New chat", patienceMs: 200 });

  expect(state?.trouble).toMatch(/no empty pane in front to press "New chat" in/);
});
