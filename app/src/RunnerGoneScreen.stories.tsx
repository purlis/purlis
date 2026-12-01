// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A chat a launch put back ended with its pool's runner, in its pane** (#8486, #8471): the
 * ended band with Clear pane alone, over what the pane says in place of a terminal. In Chromium
 * and WebKit, in every cell of the theme matrix, with axe. Its keyboard path reaches Clear pane,
 * and no Resume.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, within } from "storybook/test";
import { EndedBand } from "./EndedBand";
import { RUNNER_GONE_BODY, RunnerGoneScreen, leftBehindBody } from "./RunnerGoneScreen";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

function Pane({
  onClear,
  width = 960,
  leftBehindIn,
}: {
  onClear: () => void;
  width?: number;
  /** Given for a chat whose runner was left behind on another engine (#8509). */
  leftBehindIn?: string | null;
}) {
  return (
    <div style={{ inlineSize: width }}>
      <EndedBand session={4} name="steward 4" resume={undefined} onClear={onClear} />
      <RunnerGoneScreen name="steward 4" leftBehindIn={leftBehindIn} />
    </div>
  );
}

const meta = {
  title: "Chats/Chat ended with its runner",
  component: Pane,
  args: { onClear: fn() },
  parameters: { screenshot: "page" },
} satisfies Meta<typeof Pane>;
export default meta;
type Story = StoryObj<typeof meta>;

/** **Put back at a launch**: how it ended, where its terminal would be, and Clear pane. */
export const PutBackAtALaunch: Story = {
  play: async ({ canvasElement, args, userEvent }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("steward 4 ended with its pool's runner")).toBeVisible();
    await expect(canvas.getByText(RUNNER_GONE_BODY)).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Resume" })).toBeNull();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Clear pane" }),
      "Tab to Clear pane",
    );
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(args.onClear).toHaveBeenCalled();
  },
};

/** **In a narrow split pane** (#8486): the band and the words wrap, and nothing is cut. */
export const InANarrowPane: Story = {
  args: { width: 320 },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("steward 4 ended with its pool's runner")).toBeVisible();
    await expect(canvas.getByRole("button", { name: "Clear pane" })).toBeVisible();
  },
};

/** **Put back with its runner left behind** (#8509): where its conversation still is, the home
 *  volume named, and Clear pane, with no Resume. */
export const LeftBehindAtALaunch: Story = {
  args: { leftBehindIn: "purlis-runner-builds-home" },
  play: async ({ canvasElement, args, userEvent }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("steward 4's runner was left behind")).toBeVisible();
    await expect(canvas.getByText(leftBehindBody("purlis-runner-builds-home"))).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Resume" })).toBeNull();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Clear pane" }),
      "Tab to Clear pane",
    );
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(args.onClear).toHaveBeenCalled();
  },
};

/** **Left behind, in a narrow split pane** (#8509): the volume's long name wraps, and nothing is
 *  cut. */
export const LeftBehindInANarrowPane: Story = {
  args: { width: 320, leftBehindIn: "purlis-runner-builds-0a1b2c3d-home" },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("steward 4's runner was left behind")).toBeVisible();
    await expect(canvas.getByRole("button", { name: "Clear pane" })).toBeVisible();
  },
};
