// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A pool's older runners, one by one** (#10184): each with how it stands and Remove…, the ask
 * before one that runs goes, with the work found only there, and the second ask where its home
 * holds conversations. Each is drawn, held to axe, walked by the keyboard, and pictured in every
 * pictured theme cell (`docs/component-stories.md`). The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { OlderRemoval, PoolOlder } from "../bindings";
import { expectFocusInSight, pictureNow, tabInto, untilFocused } from "../stories.testkit";
import { OlderRunners } from "./OlderRunners";

/** An older runner in each state. */
const EACH: PoolOlder[] = [
  {
    runner: "builds-0a1b2c3d",
    standing: { state: "draining", chats: 2 },
    left: [],
  },
  {
    runner: "builds-1b2c3d4e",
    standing: { state: "draining", chats: 0 },
    left: ["a stash in alpha: WIP on main", "a clone only on the runner: scratch"],
  },
  { runner: "builds-2c3d4e5f", standing: { state: "stopped" }, left: [] },
  { runner: "builds-3d4e5f6a", standing: { state: "held" }, left: [] },
  {
    runner: "builds-4e5f6a7b",
    standing: { state: "not_checked", left: "home_only" },
    left: [],
  },
  { runner: "builds-5f6a7b8c", standing: { state: "not_read" }, left: [] },
];

const meta = {
  component: OlderRunners,
  args: { pool: "builds", older: EACH },
  // What removing one comes to: a story's `parameters.came`, why it is `refused`, or `never` an
  // answer; removed by default.
  beforeEach: ({ parameters }) => {
    const came = (parameters.came as OlderRemoval | undefined) ?? { state: "removed", left: null };
    const { refused, never } = parameters as { refused?: string; never?: boolean };
    mockIPC((cmd) => {
      if (cmd !== "docker_pool_remove_older_runner") return null;
      if (never === true) return new Promise(() => {});
      // The core refuses in a sentence, as a rejected command does.
      if (refused !== undefined) return Promise.reject(refused as unknown as Error);
      return structuredClone(came);
    });
    return () => clearMocks();
  },
} satisfies Meta<typeof OlderRunners>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Each state an older runner has**: → goes from a runner's row to its Remove…. */
export const EachState: Story = {
  play: async ({ canvas, userEvent }) => {
    const list = await canvas.findByRole("grid", { name: "Older runners of pool builds" });
    await expect(within(list).getAllByRole("row")).toHaveLength(EACH.length);
    await tabInto(() => within(list).getByRole("row", { name: "builds-0a1b2c3d" }));
    await userEvent.keyboard("{ArrowRight}");
    await untilFocused(
      () => within(list).getByRole("button", { name: "Remove runner builds-0a1b2c3d" }),
      "→ reaches the runner's Remove",
    );
    expectFocusInSight();
  },
};

/** **The ask names the work that is only there**, and opens on Cancel. Esc removes nothing and
 *  leaves the keyboard on the runner's Remove…. */
export const AsksFirst: Story = {
  parameters: { screenshot: "page" },
  play: async ({ canvas, userEvent }) => {
    const remove = await canvas.findByRole("button", { name: "Remove runner builds-1b2c3d4e" });
    await userEvent.click(remove);
    const page = within(document.body);
    const asked = await page.findByRole("alertdialog", { name: "Remove runner builds-1b2c3d4e?" });
    await expect(asked).toHaveAccessibleDescription(/a stash in alpha: WIP on main/);
    await untilFocused(
      () => within(asked).getByRole("button", { name: "Cancel" }),
      "The ask opens on Cancel",
    );
    expectFocusInSight();
    await pictureNow();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(page.queryByRole("alertdialog")).toBeNull());
    await untilFocused(() => remove, "Esc goes back to the runner's Remove");
    expectFocusInSight();
  },
};

/** **One that does not run goes unchecked**, and the ask says so. */
export const AsksOfOneNotChecked: Story = {
  parameters: { screenshot: "page" },
  play: async ({ canvas, userEvent }) => {
    const remove = await canvas.findByRole("button", { name: "Remove runner builds-4e5f6a7b" });
    await userEvent.click(remove);
    const page = within(document.body);
    const asked = await page.findByRole("alertdialog", { name: "Remove runner builds-4e5f6a7b?" });
    await expect(asked).toHaveAccessibleDescription(/any work only it holds is lost with it/);
    await untilFocused(
      () => within(asked).getByRole("button", { name: "Cancel" }),
      "The ask opens on Cancel",
    );
    expectFocusInSight();
    await pictureNow();
    await userEvent.keyboard("{Escape}");
    await untilFocused(() => remove, "Esc goes back to the runner's Remove");
    expectFocusInSight();
  },
};

/** **Its home holds conversations**: nothing went, and a second ask says how to keep them. */
export const AsksAgain: Story = {
  parameters: {
    screenshot: "page",
    came: { state: "holds_conversations", unread: null } satisfies OlderRemoval,
  },
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(
      await canvas.findByRole("button", { name: "Remove runner builds-1b2c3d4e" }),
    );
    const page = within(document.body);
    const first = await page.findByRole("alertdialog", { name: "Remove runner builds-1b2c3d4e?" });
    await userEvent.click(within(first).getByRole("button", { name: "Remove runner" }));
    const again = await page.findByRole("alertdialog", {
      name: "Discard runner builds-1b2c3d4e's conversations?",
    });
    await untilFocused(
      () => within(again).getByRole("button", { name: "Cancel" }),
      "The second ask opens on Cancel",
    );
    expectFocusInSight();
    await pictureNow();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(page.queryByRole("alertdialog")).toBeNull());
    await untilFocused(
      () => canvas.getByRole("button", { name: "Remove runner builds-1b2c3d4e" }),
      "Esc goes back to the runner's Remove",
    );
    expectFocusInSight();
  },
};

/** **Its home could not be read**: the second ask says why, and that what it holds is lost. */
export const AsksAgainOfOneNotRead: Story = {
  parameters: {
    screenshot: "page",
    came: {
      state: "holds_conversations",
      unread: "docker: no space left on device",
    } satisfies OlderRemoval,
  },
  play: async ({ canvas, userEvent }) => {
    const remove = await canvas.findByRole("button", { name: "Remove runner builds-1b2c3d4e" });
    await userEvent.click(remove);
    const page = within(document.body);
    const first = await page.findByRole("alertdialog", { name: "Remove runner builds-1b2c3d4e?" });
    await userEvent.click(within(first).getByRole("button", { name: "Remove runner" }));
    const again = await page.findByRole("alertdialog", {
      name: "Remove runner builds-1b2c3d4e unread?",
    });
    await untilFocused(
      () => within(again).getByRole("button", { name: "Cancel" }),
      "The second ask opens on Cancel",
    );
    expectFocusInSight();
    await pictureNow();
    await userEvent.keyboard("{Escape}");
    await untilFocused(() => remove, "Esc goes back to the runner's Remove");
    expectFocusInSight();
  },
};

/** **It stays**: why is said under the list, and the keyboard is on its Remove… again. */
export const Stays: Story = {
  parameters: {
    refused: "1 chat still runs on runner builds-0a1b2c3d, so it stays until it ends.",
  },
  play: async ({ canvas, userEvent }) => {
    const remove = await canvas.findByRole("button", { name: "Remove runner builds-0a1b2c3d" });
    await userEvent.click(remove);
    const asked = await within(document.body).findByRole("alertdialog");
    await userEvent.click(within(asked).getByRole("button", { name: "Remove runner" }));
    await canvas.findByText(/1 chat still runs on runner builds-0a1b2c3d/);
    await untilFocused(() => remove, "It stays, so the keyboard is on its Remove");
    expectFocusInSight();
  },
};

/** **While it is removed**, its row says so and no other can be. */
export const Removing: Story = {
  parameters: { never: true },
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(
      await canvas.findByRole("button", { name: "Remove runner builds-0a1b2c3d" }),
    );
    const asked = await within(document.body).findByRole("alertdialog");
    await userEvent.click(within(asked).getByRole("button", { name: "Remove runner" }));
    await expect(
      await canvas.findByRole("button", { name: "Remove runner builds-0a1b2c3d Working…" }),
    ).toHaveAttribute("aria-disabled", "true");
    await waitFor(() => expect(within(document.body).queryByRole("alertdialog")).toBeNull());
  },
};
