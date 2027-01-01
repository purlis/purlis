// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { composeStories } from "@storybook/react-vite";
import { cleanup, render, screen, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_THEME, drawIn } from "../theme/theme";
import * as stories from "./CoverTheme.stories";

/**
 * **The story of your theme over the window, walked in jsdom** as `npm run test:stories` walks it
 * in a browser, so a page its core cannot draw is seen where no browser runs. The picture, and
 * whether the focus is in sight, are the browsers'.
 */
vi.mock("../stories.testkit", async (real) => ({
  ...(await real<typeof import("../stories.testkit")>()),
  pictureNow: () => Promise.resolve(),
  expectFocusInSight: () => undefined,
}));

const { UnderAProjectsOwnTheme: Story } = composeStories(stories);

afterEach(cleanup);

describe("the story of your theme over the window (#10007)", () => {
  it("draws the project's settings page in the cell's theme, and Done leaves", async () => {
    drawIn(DEFAULT_THEME);
    await Story.load();
    const { container } = render(<Story />);
    // The page, not only the cover round it: what the picture is of.
    expect(await screen.findByText("Default persona")).toBeInTheDocument();
    await Story.play?.({
      canvasElement: container,
      canvas: within(container),
      userEvent: userEvent.setup(),
      args: Story.args,
    } as unknown as Parameters<NonNullable<typeof Story.play>>[0]);
  });
});
