// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The keyboard in a pane's path, when the pane is too narrow for it** (#10941, WCAG 2.4.7): each
 * way in the path is a tab stop, and one the path had cut away is on screen, ring and all, while it
 * has the keyboard. What the path says is `PaneCrumbs.test.tsx`'s, and how it gives way in the
 * window `pane-crumbs.e2e.ts`'s. No picture: what is held is where each stop is, measured here.
 */
import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, waitFor } from "storybook/test";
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
 *  asked for the task on screen. As in the window, a press on a name makes it the one shown where
 *  the line `follows`. */
function Line({
  width,
  byYou = false,
  follows = false,
  onShow = () => undefined,
}: {
  width: number;
  byYou?: boolean;
  follows?: boolean;
  onShow?: (session: number) => void;
}) {
  const [shown, setShown] = useState(PATH[2].session);
  const whole = byYou ? [...PATH.slice(0, -1), { ...PATH[2], byYou }] : PATH;
  const path = whole.slice(0, whole.findIndex((on) => on.session === shown) + 1);
  return (
    <div className="pane-chips" style={{ inlineSize: width }}>
      <PaneCrumbs
        crumbs={{ path, elsewhere: null }}
        onShow={(session) => {
          onShow(session);
          if (follows) setShown(session);
        }}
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
 * Presses `name` with the engine's own pointer, and says where its left edge was as the pointer went
 * down and where it is after; nothing in Storybook's own page, which has no such pointer. **From the
 * pointer going down**, since the test's pointer scrolls a half-cut name into sight on its way.
 */
async function pressed(name: HTMLElement): Promise<{ down: number; after: number } | undefined> {
  let down = Number.NaN;
  const note = () => (down = name.getBoundingClientRect().left);
  name.addEventListener("pointerdown", note, { capture: true, once: true });
  if (!(await pressWithTheEnginesPointer(name))) return undefined;
  await untilFocused(() => name, "the press puts the focus on the name");
  // Past the frame a name the keyboard reached would be scrolled in on.
  await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  return { down, after: name.getBoundingClientRect().left };
}

/** Makes the line as narrow as leaves `name` with `cut` px of it cut, in any font and density. */
function cutBy(line: HTMLElement, name: HTMLElement, cut: number): void {
  for (let width = 180; width < 400; width += 1) {
    line.style.inlineSize = `${width}px`;
    if (name.getBoundingClientRect().left >= clipOf(name).left - cut) return;
  }
  throw new Error("no width of the line leaves the name that much of itself");
}

/** **A press moves no name from under the pointer**: only the keyboard brings a cut one in. */
const pressedAt =
  (cut: number): Story["play"] =>
  async ({ canvas, canvasElement, args }) => {
    const own = canvas.getByRole("button", { name: "release steward" });
    const between = canvas.getByRole("button", { name: "fix the login page" });
    cutBy(canvasElement.querySelector(".pane-chips") as HTMLElement, between, cut);
    // The premise: the name before the one pressed is cut, so the keyboard would move them both.
    await expect(own.getBoundingClientRect().left).toBeLessThan(clipOf(own).left - 1);

    const at = await pressed(between);
    if (at === undefined) return;
    await expect(at.after).toBeCloseTo(at.down, 0);
    await expect(args.onShow).toHaveBeenCalledTimes(1);
    await expect(args.onShow).toHaveBeenCalledWith(9);
  };

export const PressedWhole: Story = { args: { width: 230, onShow: fn() }, play: pressedAt(0) };
export const PressedHalfCut: Story = { args: { width: 230, onShow: fn() }, play: pressedAt(6) };

/** **A name the keyboard brought in stays under a press on it**, and the press is heard. */
export const TabbedThenPressed: Story = {
  args: { width: 170, onShow: fn() },
  play: async ({ canvas, userEvent, args }) => {
    const own = canvas.getByRole("button", { name: "release steward" });
    await expect(widthShown(own)).toBeLessThan(1);
    await userEvent.tab();
    await untilFocused(() => own, "Tab reaches the session's own chat");
    await waitFor(() => expectRingShown(own));

    const at = await pressed(own);
    if (at === undefined) return;
    await expect(at.after).toBeCloseTo(at.down, 0);
    await expect(args.onShow).toHaveBeenCalledTimes(1);
    await expect(args.onShow).toHaveBeenCalledWith(4);
  },
};

/** **A name the keyboard reached and a press made the one shown is no way any more**, so the path is
 *  at rest again: its end is on screen, and what gives way is its start. */
const shownBy =
  (press: "Enter" | "pointer"): Story["play"] =>
  async ({ canvas, userEvent }) => {
    const own = canvas.getByRole("button", { name: "release steward" });
    const between = canvas.getByRole("button", { name: "fix the login page" });
    await userEvent.tab();
    await untilFocused(() => own, "Tab reaches the session's own chat");
    await userEvent.tab();
    await untilFocused(() => between, "Tab reaches the chat between");
    await waitFor(() => expectRingShown(between));

    if (press === "Enter") await userEvent.keyboard("{Enter}");
    else if (!(await pressWithTheEnginesPointer(between))) return;

    const shown = await canvas.findByText("fix the login page", { selector: ".crumb.shown" });
    await expect(between.isConnected, "the pressed name's button is gone").toBe(false);
    await waitFor(() =>
      expect(shown.getBoundingClientRect().right).toBeLessThanOrEqual(clipOf(shown).right + 0.5),
    );
    // The premise: the path is still too long for the line, so its start is what is cut.
    await expect(own.getBoundingClientRect().left).toBeLessThan(clipOf(own).left - 1);
  };

export const TabbedThenShownByEnter: Story = {
  args: { width: 170, follows: true },
  play: shownBy("Enter"),
};
export const TabbedThenShownByPointer: Story = {
  args: { width: 170, follows: true },
  play: shownBy("pointer"),
};
