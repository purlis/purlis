// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The keyboard in a pane's path, when the pane is too narrow for it** (#10941, WCAG 2.4.7): each
 * way in the path is a tab stop, and one the path had cut away is on screen, ring and all, while it
 * has the keyboard. What the path says is `PaneCrumbs.test.tsx`'s, and how it gives way in the
 * window `pane-crumbs.e2e.ts`'s. No picture: what is held is where each stop is, measured here.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect } from "storybook/test";
import type { ListedChat } from "./chatsTree";
import { PaneCrumbs } from "./PaneCrumbs";
import { untilFocused } from "./stories.testkit";

function chat(session: number, name: string, parent: number | null): ListedChat {
  return {
    session,
    name,
    persona: "steward",
    workspace: "alpha",
    shell: false,
    parent,
    mode: parent === null ? null : "task",
    from: null,
    tab: parent === null,
    branch: null,
    report: null,
    outcome: null,
    asking: null,
    harness: "Claude Code",
  };
}

const PATH = [
  chat(4, "release steward", null),
  chat(9, "fix the login page", 4),
  chat(12, "check the redirect", 9),
];

/** The line of a pane `width` px wide, with the longest state a task has. */
function Line({ width }: { width: number }) {
  return (
    <div className="pane-chips" style={{ inlineSize: width }}>
      <PaneCrumbs
        crumbs={{ path: PATH, elsewhere: null }}
        onShow={() => undefined}
        state={
          <span className="shown-state">
            <span className="word">ended without a report</span>
          </span>
        }
      />
    </div>
  );
}

const meta = {
  component: Line,
  parameters: { screenshot: false },
} satisfies Meta<typeof Line>;

export default meta;
type Story = StoryObj<typeof meta>;

/** What of `element` shows: its box, cut by every box above it that clips. */
function shownOf(element: Element): { left: number; right: number; top: number; bottom: number } {
  const { left, right, top, bottom } = element.getBoundingClientRect();
  const shown = { left, right, top, bottom };
  for (let over = element.parentElement; over !== null; over = over.parentElement) {
    if (getComputedStyle(over).overflowX === "visible") continue;
    const clip = over.getBoundingClientRect();
    shown.left = Math.max(shown.left, clip.left);
    shown.right = Math.min(shown.right, clip.right);
    shown.top = Math.max(shown.top, clip.top);
    shown.bottom = Math.min(shown.bottom, clip.bottom);
  }
  return shown;
}

/** `way` has the focus, and it and its ring are inside everything that clips it. */
function expectRingShown(way: HTMLElement): void {
  const box = way.getBoundingClientRect();
  const style = getComputedStyle(way);
  expect(style.outlineStyle).toBe("solid");
  const width = Number.parseFloat(style.outlineWidth);
  expect(width).toBeGreaterThan(0);
  // How far past its box the ring is drawn: nothing, for one drawn inside it.
  const past = Math.max(0, width + Number.parseFloat(style.outlineOffset));
  const shown = shownOf(way);
  // Within half a pixel: a box in a row of words is seldom on a whole one.
  expect(shown.right - shown.left).toBeGreaterThanOrEqual(box.width - 0.5);
  expect(shown.bottom - shown.top).toBeGreaterThanOrEqual(box.height - 0.5);
  expect(past).toBe(0);
  // Room for the ring's two sides and something between them.
  expect(box.width).toBeGreaterThan(width * 2 + 4);
}

/** Walks the path's two ways with Tab and back, each in sight with its ring. */
const walk =
  (cut: boolean): Story["play"] =>
  async ({ canvas, userEvent }) => {
    const own = canvas.getByRole("button", { name: "release steward" });
    const between = canvas.getByRole("button", { name: "fix the login page" });
    const atRest = () => {
      const shown = shownOf(own);
      return shown.right - shown.left;
    };
    // The premise: at rest the first way is cut away in a narrow pane, and whole in a wide one.
    if (cut) await expect(atRest()).toBeLessThan(1);
    else await expect(atRest()).toBeGreaterThan(20);

    await userEvent.tab();
    await untilFocused(() => own, "Tab reaches the session's own chat");
    expectRingShown(own);
    await userEvent.tab();
    await untilFocused(() => between, "Tab reaches the chat between");
    expectRingShown(between);
    await userEvent.tab({ shift: true });
    await untilFocused(() => own, "Shift+Tab goes back");
    expectRingShown(own);

    // Without the keyboard the path is as it was: its end shown, its start cut.
    own.blur();
    if (cut) await expect(atRest()).toBeLessThan(1);
  };

/** A pane with room for the whole path. */
export const Wide: Story = { args: { width: 640 }, play: walk(false) };

/** A pane a third of a 1440 px window: the names are at their least, and the first is cut away. */
export const Narrow: Story = { args: { width: 170 }, play: walk(true) };

/** Narrower than the state word alone. */
export const Narrowest: Story = { args: { width: 120 }, play: walk(true) };
