// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What stands where a part of the window broke** (#10944): what hit the error, that what runs
 * goes on, and Show it again. Drawn in every cell of the theme matrix.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn } from "storybook/test";
import { DialogEdge } from "./DialogEdges";
import { DrawingBroke } from "./DrawingBoundary";
import { expectFocusInSight, untilFocused } from "./stories.testkit";
import { Button } from "./ui/button/Button";

function Pane(props: Parameters<typeof DrawingBroke>[0]) {
  return (
    <div style={{ inlineSize: 640, blockSize: 360, display: "grid" }}>
      <DrawingBroke {...props} />
    </div>
  );
}

const meta = {
  component: Pane,
  args: { what: "pane", onAgain: fn() },
} satisfies Meta<typeof Pane>;

export default meta;
type Story = StoryObj<typeof meta>;

const close = fn();

/** **One pane of a split**: Show it again, then Close this pane, each reached and pressed by the
 *  keyboard. */
export const OnePane: Story = {
  args: { also: <Button onPress={() => close()}>Close this pane</Button> },
  play: async ({ canvas, args, userEvent }) => {
    close.mockClear();
    await expect(canvas.getByRole("status")).toHaveTextContent("This pane hit an error");
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Show it again" }),
      "Tab to Show it again",
    );
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(args.onAgain).toHaveBeenCalledOnce();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Close this pane" }),
      "Tab to Close this pane",
    );
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(close).toHaveBeenCalledOnce();
    // Off both, so the picture holds no ring.
    await userEvent.tab({ shift: true });
    await userEvent.tab({ shift: true });
    await expect(canvas.getByRole("button", { name: "Close this pane" })).not.toHaveFocus();
    await expect(canvas.getByRole("button", { name: "Show it again" })).not.toHaveFocus();
  },
};

/** Show it again reached and pressed by the keyboard, where it is the one way on. */
const pressedAlone: Story["play"] = async ({ canvas, args, userEvent }) => {
  await userEvent.tab();
  const again = () => canvas.getByRole("button", { name: "Show it again" });
  await untilFocused(again, "Tab to Show it again");
  expectFocusInSight();
  await userEvent.keyboard("{Enter}");
  await expect(args.onAgain).toHaveBeenCalledOnce();
  await userEvent.tab({ shift: true });
  await expect(again()).not.toHaveFocus();
};

/** **A tab's split**, whose panes are all gone with it. */
export const TheSplit: Story = { args: { what: "split" }, play: pressedAlone };

/** **The window**: the last resort, for an error in no pane and no split. */
export const TheWindow: Story = { args: { what: "window" }, play: pressedAlone };

/** **A side view**, in a column as narrow as it may be. */
export const ASideView: Story = {
  args: { what: "view" },
  render: (args) => (
    <div style={{ inlineSize: 220, blockSize: 360, display: "grid" }}>
      <DrawingBroke {...args} />
    </div>
  ),
  play: pressedAlone,
};

function Fails(): never {
  throw new Error("the list of branches has no first row");
}

/** **A dialog**: one that says so in its place, on its Close. */
export const ADialog: Story = {
  parameters: { screenshot: "page" },
  render: () => (
    <DialogEdge>
      <Fails />
    </DialogEdge>
  ),
  play: async () => {
    await untilFocused(
      () => document.querySelector('[data-dialog-action="cancel"]'),
      "the dialog opens on Close",
    );
    expectFocusInSight();
  },
};
