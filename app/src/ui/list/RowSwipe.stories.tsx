// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A row's actions, by a swipe and in its menu** (#10100): the phone's Inbox rows, whose swipe
 * left marks a row seen and whose swipe right snoozes an ask. The same actions are in each row's
 * menu, which the keyboard opens (Shift+F10) and a long press opens; a finger's swipe past its
 * point runs one, short of it runs nothing, and neither opens the row. Each story is walked by
 * the keyboard, held to axe and compared with its baseline in Chromium and WebKit
 * (`docs/component-stories.md`).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, fireEvent, screen, waitFor, within } from "storybook/test";
import { AlarmClock, CircleDashed, Eye } from "lucide-react";
import { expectFocusInSight, tabInto, untilFocused } from "../../stories.testkit";
import { List, ListRow } from "./List";
import { RowBelow, RowLabel, RowLead, RowTrail } from "./Row";
import { SWIPE_POINT, type RowAction } from "./RowSwipe";

/** Two Inbox rows as the phone lists them, with what was last done said under them. */
function InboxRows() {
  const [said, setSaid] = useState("Nothing done");
  const actions = (name: string, asks: boolean): RowAction[] => [
    {
      id: "seen",
      label: "Mark seen",
      icon: <Eye aria-hidden="true" />,
      swipe: "end",
      onAction: () => setSaid(`Marked ${name} seen`),
    },
    ...(asks
      ? [
          {
            id: "snooze",
            label: "Snooze",
            icon: <AlarmClock aria-hidden="true" />,
            swipe: "start" as const,
            onAction: () => setSaid(`Snoozed ${name}`),
          },
        ]
      : []),
  ];
  return (
    <div style={{ inlineSize: "22rem" }}>
      <List aria-label="Inbox" size="touch" onAction={(key) => setSaid(`Opened ${String(key)}`)}>
        <ListRow id="order" textValue="Order page asks" menuActions={actions("Order page", true)}>
          <RowLead>
            <CircleDashed aria-hidden="true" />
          </RowLead>
          <RowLabel>Order page</RowLabel>
          <RowTrail>2m</RowTrail>
          <RowBelow clamp={2}>Run npm install in the shop folder</RowBelow>
        </ListRow>
        <ListRow
          id="hours"
          textValue="Opening hours finished"
          menuActions={actions("Opening hours", false)}
        >
          <RowLead>
            <CircleDashed aria-hidden="true" />
          </RowLead>
          <RowLabel>Opening hours</RowLabel>
          <RowTrail>1h</RowTrail>
        </ListRow>
      </List>
      <p role="status">{said}</p>
    </div>
  );
}

const meta = {
  component: InboxRows,
} satisfies Meta<typeof InboxRows>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A finger on `row`: down at its middle, carried `share` of its width across, and let go. */
async function swipe(row: HTMLElement, share: number, { lift = true } = {}) {
  const box = row.getBoundingClientRect();
  const y = box.top + box.height / 2;
  const from = box.left + box.width / 2;
  const touch = { pointerId: 7, pointerType: "touch", isPrimary: true, button: 0 };
  fireEvent.pointerDown(row, { ...touch, clientX: from, clientY: y });
  // A few steps, as a finger moves: the first decides it is a swipe and not a scroll.
  for (const step of [0.25, 0.5, 0.75, 1])
    fireEvent.pointerMove(row, { ...touch, clientX: from + box.width * share * step, clientY: y });
  if (lift) fireEvent.pointerUp(row, { ...touch, clientX: from + box.width * share, clientY: y });
}

/**
 * **The keyboard reaches what a swipe runs**: Shift+F10 on a row opens its menu, made from its
 * actions in their order, on its first; ↓ and Enter run the next and give the keyboard back to
 * the row; Escape closes the menu and runs nothing. A row with one action has only that one.
 */
export const InItsMenu: Story = {
  play: async ({ canvas, userEvent }) => {
    const list = canvas.getByRole("grid", { name: "Inbox" });
    const order = within(list).getByRole("row", { name: "Order page asks" });
    await userEvent.tab();
    await untilFocused(() => order, "In its menu: Tab lands on the first row");
    await userEvent.keyboard("{Shift>}{F10}{/Shift}");
    const menu = await screen.findByRole("menu", { name: "Order page asks" });
    await expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((one) => one.textContent),
    ).toEqual(["Mark seen", "Snooze"]);
    await untilFocused(
      () => within(menu).getByRole("menuitem", { name: "Mark seen" }),
      "In its menu: Shift+F10 opens it on the first action",
    );
    expectFocusInSight();
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(
      () => within(menu).getByRole("menuitem", { name: "Snooze" }),
      "In its menu: Down moves to the next action",
    );
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.getByRole("status")).toHaveTextContent("Snoozed Order page"));
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull(), { timeout: 3_000 });
    await untilFocused(() => order, "In its menu: the keyboard goes back to the row");
    await userEvent.keyboard("{ArrowDown}");
    const hours = within(list).getByRole("row", { name: "Opening hours finished" });
    await untilFocused(() => hours, "In its menu: Down moves to the next row");
    await userEvent.keyboard("{Shift>}{F10}{/Shift}");
    const only = await screen.findByRole("menu", { name: "Opening hours finished" });
    await expect(
      within(only)
        .getAllByRole("menuitem")
        .map((one) => one.textContent),
    ).toEqual(["Mark seen"]);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull(), { timeout: 3_000 });
    await untilFocused(() => hours, "In its menu: Escape gives the keyboard back to the row");
    await expect(canvas.getByRole("status")).toHaveTextContent("Snoozed Order page");
  },
};

/**
 * **A finger's swipe**: carried left past its point, the row shows Mark seen on its end and
 * runs it as the finger lifts; carried right, Snooze on its start; carried short of the point,
 * nothing; and a side with no action does not move. None of them opens the row, and Enter still
 * does.
 */
export const BySwiping: Story = {
  play: async ({ canvas, userEvent }) => {
    const list = canvas.getByRole("grid", { name: "Inbox" });
    const order = within(list).getByRole("row", { name: "Order page asks" });
    const hours = within(list).getByRole("row", { name: "Opening hours finished" });
    const status = canvas.getByRole("status");
    // Held mid-swipe: the action's ground on the side the row left, past its point, kept from a
    // reader.
    await swipe(order, -(SWIPE_POINT + 0.1), { lift: false });
    const ground = await waitFor(() => {
      const found = order.querySelector('[data-part="swipe"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    await expect(ground).toHaveAttribute("data-side", "end");
    await expect(ground).toHaveAttribute("data-armed");
    await expect(ground).toHaveAttribute("aria-hidden", "true");
    await expect(ground).toHaveTextContent("Mark seen");
    const box = order.getBoundingClientRect();
    fireEvent.pointerUp(order, {
      pointerId: 7,
      pointerType: "touch",
      isPrimary: true,
      button: 0,
      clientX: box.left,
      clientY: box.top + box.height / 2,
    });
    await waitFor(() => expect(status).toHaveTextContent("Marked Order page seen"));
    await waitFor(() => expect(order.querySelector('[data-part="swipe"]')).toBeNull());
    // Right, past its point: Snooze, on its start.
    await swipe(order, SWIPE_POINT + 0.1);
    await waitFor(() => expect(status).toHaveTextContent("Snoozed Order page"));
    // Short of its point: nothing runs, and the row is back where it was.
    await swipe(hours, -(SWIPE_POINT / 2));
    await waitFor(() => expect(hours.querySelector('[data-part="swipe"]')).toBeNull());
    await expect(status).toHaveTextContent("Snoozed Order page");
    // A side with no action does not move.
    await swipe(hours, SWIPE_POINT + 0.1, { lift: false });
    await expect(hours.querySelector('[data-part="swipe"]')).toBeNull();
    await expect(hours).not.toHaveAttribute("data-swiping");
    fireEvent.pointerCancel(hours, { pointerId: 7, pointerType: "touch" });
    await expect(status).toHaveTextContent("Snoozed Order page");
    // The keyboard still opens a row: into the list, wherever a finger left it, then Home.
    await tabInto(() => list);
    await userEvent.keyboard("{Home}");
    await untilFocused(() => order, "By swiping: Home moves to the first row");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(status).toHaveTextContent("Opened order"));
  },
};
