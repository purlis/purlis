// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The tab bar** (#10099): the phone's two places, Inbox with its count and Chats, at a phone's
 * width, walked by the keyboard, held to axe in Chromium and WebKit in every cell, and measured:
 * each tab is a finger's target, choosing one moves none, and the count is heard after the name.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState, type CSSProperties } from "react";
import { expect, waitFor, within } from "storybook/test";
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
    <div style={{ inlineSize: 360 }}>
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

/**
 * **A pressed tab fills its button** (#10128), over a home indicator's safe area as an iPhone has
 * one: its ground reaches the bar's edges and the other tab, with nothing of the bar around it,
 * and its icon and words stay clear of the safe area. Drawn with the Inbox held down.
 */
export const PressedOverASafeArea: Story = {
  args: { waiting: 3 },
  decorators: [
    (Story) => (
      <div style={{ "--tab-bar-safe-area": "calc(var(--space-6) * 3)" } as CSSProperties}>
        <Story />
      </div>
    ),
  ],
  play: async ({ canvas, userEvent }) => {
    const bar = canvas.getByRole("navigation", { name: "Places" });
    const inbox = canvas.getByRole("link", { name: "Inbox" });
    const chats = canvas.getByRole("link", { name: "Chats" });
    const inside = bar.getBoundingClientRect();
    const first = inbox.getBoundingClientRect();
    const second = chats.getBoundingClientRect();
    await expect(first.left).toBeCloseTo(inside.left, 0);
    await expect(second.left).toBeCloseTo(first.right, 0);
    await expect(second.right).toBeCloseTo(inside.right, 0);
    for (const one of [first, second]) {
      // Under the bar's own hairline, down to the screen's edge.
      await expect(one.top).toBeCloseTo(inside.top + bar.clientTop, 0);
      await expect(one.bottom).toBeCloseTo(inside.bottom, 0);
    }
    const words = within(inbox).getByText("Inbox").getBoundingClientRect();
    const clear = parseFloat(getComputedStyle(inbox).paddingBlockEnd);
    await expect(clear).toBeGreaterThan(20);
    await expect(words.bottom).toBeLessThanOrEqual(inside.bottom - clear + 1);
    await userEvent.tab();
    await untilFocused(() => inbox, "Tab lands on the Inbox");
    expectFocusInSight();
    // A finger held on it, of a finger's size: one with none is taken for a screen reader's press.
    inbox.dispatchEvent(
      new PointerEvent("pointerdown", {
        bubbles: true,
        cancelable: true,
        pointerId: 7,
        pointerType: "touch",
        width: 20,
        height: 20,
      }),
    );
    await waitFor(() => expect(inbox).toHaveAttribute("data-pressed"));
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
