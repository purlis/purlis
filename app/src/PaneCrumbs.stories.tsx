// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The keyboard in a pane's path, when the pane is too narrow for it** (#10941, WCAG 2.4.7): each
 * way in the path is a tab stop, and one the path had cut away is on screen, ring and all, while it
 * has the keyboard. What the path says is `PaneCrumbs.test.tsx`'s, and how it gives way in the
 * window `pane-crumbs.e2e.ts`'s. No picture: what is held is where each stop is, measured here.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor } from "storybook/test";
import type { ListedChat } from "./chatsTree";
import { PaneCrumbs } from "./PaneCrumbs";
import { pressWithTheEnginesPointer, untilFocused } from "./stories.testkit";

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

/** The line of a pane `width` px wide, with the longest state a task has; `byYou` where the person
 *  asked for the task on screen. */
function Line({ width, byYou = false }: { width: number; byYou?: boolean }) {
  const path = byYou ? [...PATH.slice(0, -1), { ...PATH[2], byYou }] : PATH;
  return (
    <div className="pane-chips" style={{ inlineSize: width }}>
      <PaneCrumbs
        crumbs={{ path, elsewhere: null }}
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

/** The room `element` is drawn in: what every box above it that clips leaves. */
function clipOf(element: Element): { left: number; right: number; top: number; bottom: number } {
  const shown = { left: -Infinity, right: Infinity, top: -Infinity, bottom: Infinity };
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

/** `stop` has the focus, and it and its ring are inside everything that clips it. */
function expectRingShown(stop: HTMLElement): void {
  const box = stop.getBoundingClientRect();
  const style = getComputedStyle(stop);
  expect(style.outlineStyle).toBe("solid");
  const width = Number.parseFloat(style.outlineWidth);
  expect(width).toBeGreaterThan(0);
  // How far past its box the ring is drawn: nothing, for one drawn inside it.
  const past = Math.max(0, width + Number.parseFloat(style.outlineOffset));
  const clip = clipOf(stop);
  // Within half a pixel: a box in a row of words is seldom on a whole one.
  expect(clip.left).toBeLessThanOrEqual(box.left - past + 0.5);
  expect(clip.right).toBeGreaterThanOrEqual(box.right + past - 0.5);
  expect(clip.top).toBeLessThanOrEqual(box.top - past + 0.5);
  expect(clip.bottom).toBeGreaterThanOrEqual(box.bottom + past - 0.5);
  // Room for the ring's two sides and something between them.
  expect(box.width).toBeGreaterThan(width * 2 + 4);
}

/** How much of `element`'s width shows; less than none where it is wholly past an edge. */
function widthShown(element: Element): number {
  const box = element.getBoundingClientRect();
  const clip = clipOf(element);
  return Math.min(box.right, clip.right) - Math.max(box.left, clip.left);
}

/** Walks the path's two ways with Tab and back, each in sight with its ring. */
const walk =
  (cut: boolean): Story["play"] =>
  async ({ canvas, userEvent }) => {
    const own = canvas.getByRole("button", { name: "release steward" });
    const between = canvas.getByRole("button", { name: "fix the login page" });
    const atRest = () => widthShown(own);
    // The premise: at rest the first way is cut away in a narrow pane, and whole in a wide one.
    if (cut) await expect(atRest()).toBeLessThan(1);
    else await expect(atRest()).toBeGreaterThan(20);

    await userEvent.tab();
    await untilFocused(() => own, "Tab reaches the session's own chat");
    await waitFor(() => expectRingShown(own));
    await userEvent.tab();
    await untilFocused(() => between, "Tab reaches the chat between");
    await waitFor(() => expectRingShown(between));
    await userEvent.tab({ shift: true });
    await untilFocused(() => own, "Shift+Tab goes back");
    await waitFor(() => expectRingShown(own));

    // Without the keyboard the path is as it was: its end shown, its start cut.
    own.blur();
    if (cut) await waitFor(() => expect(atRest()).toBeLessThan(1));
  };

/** A pane with room for the whole path. */
export const Wide: Story = { args: { width: 640 }, play: walk(false) };

/** A pane a third of a 1440 px window: the names are at their least, and the first is cut away. */
export const Narrow: Story = { args: { width: 170 }, play: walk(true) };

/** Narrower than the state word alone. */
export const Narrowest: Story = { args: { width: 120 }, play: walk(true) };

/** Tab goes on from the path to `asked by you`, whose hint makes it a stop: its words are whole. */
const toWhoAsked =
  (cut: boolean): Story["play"] =>
  async ({ canvas, userEvent }) => {
    const asked = canvas.getByText("asked by you", { exact: false, selector: ".crumb-by" });
    // The premise: at rest a narrow pane has no room for the words, and a wide one has.
    if (cut) await expect(widthShown(asked)).toBeLessThan(1);
    else await expect(widthShown(asked)).toBeGreaterThan(40);

    canvas.getByRole("button", { name: "fix the login page" }).focus();
    await userEvent.tab();
    await untilFocused(() => asked, "Tab goes on to who asked");
    await waitFor(() => expectRingShown(asked));
    await expect(asked.scrollWidth, "the words are whole").toBeLessThanOrEqual(asked.clientWidth);
    asked.blur();
    if (cut) await expect(widthShown(asked)).toBeLessThan(1);
  };

export const WhoAskedWide: Story = { args: { width: 640, byYou: true }, play: toWhoAsked(false) };
export const WhoAskedNarrow: Story = { args: { width: 170, byYou: true }, play: toWhoAsked(true) };
export const WhoAskedNarrowest: Story = {
  args: { width: 120, byYou: true },
  play: toWhoAsked(true),
};

/**
 * **A press moves no name from under the pointer**: only the keyboard brings a cut one in. The name
 * pressed is whole: the test's pointer scrolls one that is cut into sight before it presses.
 */
export const PressedNarrow: Story = {
  args: { width: 230 },
  play: async ({ canvas, canvasElement }) => {
    const own = canvas.getByRole("button", { name: "release steward" });
    const between = canvas.getByRole("button", { name: "fix the login page" });
    // As narrow as leaves the name pressed whole, whatever the theme's font and density.
    const line = canvasElement.querySelector<HTMLElement>(".pane-chips");
    const isWhole = () => between.getBoundingClientRect().left >= clipOf(between).left;
    for (let width = 180; line !== null && width < 400; width += 2) {
      line.style.inlineSize = `${width}px`;
      if (isWhole()) break;
    }
    // The premise: the name pressed is whole, and the one before it is cut away.
    await expect(isWhole()).toBe(true);
    await expect(own.getBoundingClientRect().left).toBeLessThan(clipOf(own).left - 1);
    const before = between.getBoundingClientRect().left;

    if (!(await pressWithTheEnginesPointer(between))) return;
    await untilFocused(() => between, "the press puts the focus on the name");
    // Past the frame a name the keyboard reached would be scrolled in on.
    await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    await expect(between.getBoundingClientRect().left).toBeCloseTo(before, 0);
  },
};
