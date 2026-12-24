// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The tab bar** (#10099): the phone's two places, Inbox with its count and Chats, at an iPhone's
 * width, walked by the keyboard, held to axe in Chromium and WebKit in every cell, and measured:
 * each tab is a finger's target, choosing one moves none, and the count is heard after the name.
 */
import type { Decorator, Meta, StoryObj } from "@storybook/react-vite";
import { useState, type CSSProperties } from "react";
import { expect, waitFor } from "storybook/test";
import { Inbox, MessagesSquare } from "lucide-react";
import {
  atAPhonesTextSize,
  expectFocusInSight,
  PHONE_BODIES,
  untilFocused,
} from "../../stories.testkit";
import { TabBar } from "./TabBar";

function Places({ waiting }: { waiting: number }) {
  const [place, setPlace] = useState("inbox");
  const [pressed, setPressed] = useState(0);
  return (
    <div style={{ inlineSize: 393 }}>
      <p role="status">{`${place}, pressed ${pressed} times`}</p>
      <TabBar
        label="Places"
        tabs={[
          {
            id: "inbox",
            label: "Inbox",
            icon: <Inbox aria-hidden strokeWidth={1.75} />,
            count: waiting,
            countSaid: waiting === 1 ? "1 ask waits for you" : `${waiting} asks wait for you`,
          },
          { id: "chats", label: "Chats", icon: <MessagesSquare aria-hidden strokeWidth={1.75} /> },
        ]}
        selected={place}
        onSelect={(id) => {
          setPlace(id);
          setPressed((was) => was + 1);
        }}
      />
    </div>
  );
}

const meta = {
  component: Places,
  decorators: [atAPhonesTextSize(PHONE_BODIES.default)],
} satisfies Meta<typeof Places>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Each tab's box, rounded, to tell that none moved. */
function boxes(root: HTMLElement): string {
  return [...root.querySelectorAll('[data-part="tab"]')]
    .map((one) => {
      const box = one.getBoundingClientRect();
      return `${Math.round(box.left)} ${Math.round(box.width)} ${Math.round(box.height)}`;
    })
    .join(", ");
}

/** **Two places, the Inbox counting what waits**: a Tab stop each, Enter goes, nothing moves. */
export const TwoPlaces: Story = {
  args: { waiting: 3 },
  play: async ({ canvas, canvasElement, userEvent }) => {
    const before = boxes(canvasElement);
    const inbox = canvas.getByRole("link", { name: "Inbox" });
    const chats = canvas.getByRole("link", { name: "Chats" });
    await expect(inbox).toHaveAttribute("aria-current", "page");
    await expect(inbox).toHaveAccessibleDescription("3 asks wait for you");
    for (const one of [inbox, chats]) {
      const box = one.getBoundingClientRect();
      await expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(44);
    }
    await userEvent.tab();
    await untilFocused(() => inbox, "Tab lands on the Inbox");
    await userEvent.tab();
    await untilFocused(() => chats, "then on Chats");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(chats).toHaveAttribute("aria-current", "page"));
    await expect(inbox).not.toHaveAttribute("aria-current");
    await expect(boxes(canvasElement)).toBe(before);
    // Pressing the place you are in is said too: its owner takes it back to its first screen.
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(canvas.getByRole("status")).toHaveTextContent("chats, pressed 2 times"),
    );
  },
};

/** The bar's working area, whatever the text size and the safe area under it. */
const WORKING_AREA = 49;

/** What draws a ground in a tab, its count left out: the tab's own element and what it holds. */
function fillsIn(tab: HTMLElement): HTMLElement[] {
  return [tab, ...tab.querySelectorAll<HTMLElement>("*")].filter(
    (one) =>
      one.dataset.part !== "count" &&
      !/^(?:transparent|rgba\(.*, 0\))$/.test(getComputedStyle(one).backgroundColor),
  );
}

/**
 * **A tab's fill is one capsule about its icon and words**, inside the bar's 49 px: it never
 * reaches the safe area under them, nor the bar's edges or the other tab.
 */
async function expectACapsule(tab: HTMLElement) {
  const bar = tab.closest("nav");
  const icon = tab.querySelector("svg");
  const words = tab.querySelector('[data-part="label"]');
  if (!bar || !icon || !words) throw new Error("the tab has no bar, no icon or no words");
  const fills = fillsIn(tab);
  await expect(fills).toHaveLength(1);
  const fill = fills[0].getBoundingClientRect();
  const top = bar.getBoundingClientRect().top + bar.clientTop;
  await expect(fill.top).toBeGreaterThan(top);
  await expect(fill.bottom).toBeLessThan(top + WORKING_AREA);
  await expect(fill.width).toBeGreaterThanOrEqual(64);
  await expect(fill.width).toBeLessThan(tab.getBoundingClientRect().width / 2);
  for (const held of [icon, words]) {
    const box = held.getBoundingClientRect();
    await expect(box.top).toBeGreaterThanOrEqual(fill.top - 0.5);
    await expect(box.bottom).toBeLessThanOrEqual(fill.bottom + 0.5);
  }
}

/** iOS's icon in a tab bar, in px as it is drawn: what the eye sees, not the box around it. */
const ICON = 25;

/** **Each icon is drawn as large as iOS's** (#10128), measured by its strokes: the box they
 *  stand in is larger. */
async function expectNativeIcons(bar: HTMLElement) {
  for (const icon of bar.querySelectorAll("svg")) {
    const drawn =
      icon.getBBox().width * (icon.getBoundingClientRect().width / icon.viewBox.baseVal.width);
    await expect(drawn).toBeCloseTo(ICON, 0);
  }
}

/** Each tab is pressed over its whole share of the bar's 49 px, and none of the room under it. */
async function expectTabsShareTheBar(bar: HTMLElement, tabs: readonly HTMLElement[]) {
  const inside = bar.getBoundingClientRect();
  const top = inside.top + bar.clientTop;
  for (const [at, one] of tabs.entries()) {
    const box = one.getBoundingClientRect();
    await expect(box.width).toBeCloseTo(inside.width / tabs.length, 0);
    await expect(box.left).toBeCloseTo(inside.left + at * box.width, 0);
    await expect(box.top).toBeCloseTo(top, 0);
    await expect(box.height).toBeCloseTo(WORKING_AREA, 0);
  }
  await expect(inside.bottom - top - WORKING_AREA).toBeGreaterThan(20);
}

/** A bar over a home indicator's safe area, as an iPhone has one. */
const overASafeArea: Decorator = (Story) => (
  <div style={{ "--tab-bar-safe-area": "calc(var(--space-6) * 2)" } as CSSProperties}>
    <Story />
  </div>
);

/**
 * **A pressed tab dims its capsule alone** (#10128), over a home indicator's safe area: the
 * chosen tab's fill and the pressed one's stay about the icon and words, and the room under them
 * is the bar's, empty. Drawn with Chats held down and the Inbox chosen.
 */
export const PressedOverASafeArea: Story = {
  args: { waiting: 3 },
  decorators: [overASafeArea],
  play: async ({ canvas, userEvent }) => {
    const bar = canvas.getByRole("navigation", { name: "Places" });
    const inbox = canvas.getByRole("link", { name: "Inbox" });
    const chats = canvas.getByRole("link", { name: "Chats" });
    await expectTabsShareTheBar(bar, [inbox, chats]);
    await expectNativeIcons(bar);
    await expectACapsule(inbox);
    await expect(fillsIn(chats)).toHaveLength(0);
    await userEvent.tab();
    await untilFocused(() => inbox, "Tab lands on the Inbox");
    expectFocusInSight();
    // A finger held on it, of a finger's size: one with none is taken for a screen reader's press.
    chats.dispatchEvent(
      new PointerEvent("pointerdown", {
        bubbles: true,
        cancelable: true,
        pointerId: 7,
        pointerType: "touch",
        width: 20,
        height: 20,
      }),
    );
    await waitFor(() => expect(chats).toHaveAttribute("data-pressed"));
    await expectACapsule(chats);
  },
};

/** **The bar does not grow with the text**: at the accessibility sizes it is 49 px still, and the
 *  chosen tab's fill holds its icon and words inside them. */
export const AtAnAccessibilityText: Story = {
  args: { waiting: 3 },
  decorators: [overASafeArea, atAPhonesTextSize(PHONE_BODIES.accessibility)],
  play: async ({ canvas, userEvent }) => {
    const bar = canvas.getByRole("navigation", { name: "Places" });
    const inbox = canvas.getByRole("link", { name: "Inbox" });
    const chats = canvas.getByRole("link", { name: "Chats" });
    await expectTabsShareTheBar(bar, [inbox, chats]);
    await expectACapsule(inbox);
    await userEvent.tab();
    await userEvent.tab();
    await untilFocused(() => chats, "Tab lands on Chats");
    expectFocusInSight();
  },
};

/** **Nothing waits**: no count is drawn, and the Inbox is heard by its name alone. */
export const NothingWaits: Story = {
  args: { waiting: 0 },
  play: async ({ canvas, canvasElement, userEvent }) => {
    const inbox = canvas.getByRole("link", { name: "Inbox" });
    await expect(inbox).not.toHaveAttribute("aria-describedby");
    await expect(canvasElement.querySelector('[data-part="count"]')).toBeNull();
    await userEvent.tab();
    await untilFocused(() => inbox, "Tab lands on the Inbox");
    expectFocusInSight();
  },
};

/** **More than 99 wait**: the count says 99+, and is heard whole. */
export const ManyWait: Story = {
  args: { waiting: 120 },
  play: async ({ canvas, userEvent }) => {
    const inbox = canvas.getByRole("link", { name: "Inbox" });
    await expect(inbox).toHaveTextContent("99+");
    await expect(inbox).toHaveAccessibleDescription("120 asks wait for you");
    await userEvent.tab();
    await untilFocused(() => inbox, "Tab lands on the Inbox");
    expectFocusInSight();
  },
};
