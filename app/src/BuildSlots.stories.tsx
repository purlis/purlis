// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The machine's build slots, on the status bar** (#9561): the Builds item, `3 of 3 · 2
 * waiting`, opened from the keyboard into its list of who holds a slot and who waits, each by
 * its chat, workspace and project, its build and how long. A row of this project's goes to its
 * chat; a build of any other project, one the window holds too among them, is listed by its
 * build and time alone, and opens nothing.
 * Held to axe, walked by the keyboard and compared with its baseline
 * (`docs/component-stories.md`). The list draws outside its frame, so the pictures are the
 * page's.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, screen, waitFor, within } from "storybook/test";
import type { BuildSlotsShown } from "./bindings";
import { StatusLine } from "./StatusLine";
import { untilFocused, untilFocusWithin } from "./stories.testkit";

const PLANE = "/p/purlis-demo";

/** Three slots held, two waiting, one of each pair another project's, as this project's line has
 *  them: the host names no other project's chat to it. */
const SLOTS: BuildSlotsShown = {
  slots: 3,
  builds: [
    {
      id: 1,
      chat: 4,
      name: "steward",
      workspace: "smart-ide",
      label: "cargo test",
      standing: "held",
      place: null,
      for_secs: 754,
    },
    {
      id: 2,
      chat: 9,
      name: "slice 3: build slots",
      workspace: "smart-ide",
      label: "cargo clippy",
      standing: "held",
      place: null,
      for_secs: 95,
    },
    {
      id: 3,
      chat: null,
      name: null,
      workspace: null,
      label: "cargo build",
      standing: "held",
      place: null,
      for_secs: 41,
    },
    {
      id: 4,
      chat: 12,
      name: "reviewer",
      workspace: "docs",
      label: "cargo test",
      standing: "waiting",
      place: 1,
      for_secs: 320,
    },
    {
      id: 5,
      chat: null,
      name: null,
      workspace: null,
      label: "a build",
      standing: "waiting",
      place: 2,
      for_secs: 12,
    },
  ],
};

function TheWindow() {
  const [said, setSaid] = useState("No chat opened");
  return (
    <div style={{ display: "grid", inlineSize: "48rem" }}>
      <div
        style={{
          display: "flex",
          alignItems: "flex-end",
          blockSize: 360,
          padding: "var(--space-4)",
          background: "var(--surface-base)",
        }}
      >
        <p role="status" data-testid="opened" style={{ margin: 0 }}>
          {said}
        </p>
      </div>
      <StatusLine
        plane={PLANE}
        read
        where="smart-ide"
        workspaces={4}
        state={{ pieces: {}, piecesRefused: {}, reading: false }}
        alerts={{ count: 0, open: () => undefined }}
        buildSlots={SLOTS}
        onOpenChat={(session) => setSaid(`Opened chat ${session}`)}
      />
    </div>
  );
}

const meta = {
  component: TheWindow,
  parameters: { screenshot: "page" },
} satisfies Meta<typeof TheWindow>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * **Who holds and who waits, from the keyboard**: Tab reaches the Builds item, Enter opens its
 * list in its places, ↓ walks the rows, Enter on one of this project's goes to its chat and
 * closes the list, and Escape closes it again once reopened, handing the keyboard back.
 */
export const WhoHoldsAndWhoWaits: Story = {
  play: async ({ canvas, userEvent }) => {
    const item = canvas.getByTestId("status-builds");
    await expect(item).toHaveAccessibleName("Builds: 3 of 3 · 2 waiting");
    await expect(item).toHaveTextContent("Builds");
    await expect(item).toHaveTextContent("3 of 3 · 2 waiting");
    item.focus();
    await untilFocused(() => item, "the Builds item");
    await userEvent.keyboard("{Enter}");
    const list = await screen.findByRole("grid", {
      name: "Builds holding or waiting for a slot",
    });
    const rows = within(list).getAllByRole("row");
    await expect(rows).toHaveLength(5);
    await expect(rows[0]).toHaveTextContent("steward");
    await expect(rows[0]).toHaveTextContent("smart-ide · purlis-demo · Building for 12m");
    await expect(rows[0]).toHaveTextContent("cargo test");
    await expect(rows[2]).toHaveTextContent("A chat in another project");
    await expect(rows[3]).toHaveTextContent("1st in line, waiting for 5m");
    await expect(rows[4]).toHaveTextContent("2nd in line, waiting for 12s");
    // The keyboard lands on the dialog; Tab takes it into the list, on its first row, and ↓
    // moves to the next.
    const dialog = screen.getByRole("dialog", { name: "Build slots" });
    await untilFocused(() => dialog, "the list, opened");
    await userEvent.tab();
    await untilFocusWithin(() => list, "the list, tabbed into");
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(() => rows[1], "the second row");
    // Enter on a row of this project's goes to its chat, and the list closes.
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.getByTestId("opened")).toHaveTextContent("Opened chat 9"));
    await waitFor(() => expect(screen.queryByRole("grid")).toBeNull());
    // Opened again and put away with Escape, the keyboard is back on the item.
    item.focus();
    await untilFocused(() => item, "the Builds item, again");
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("grid", { name: "Builds holding or waiting for a slot" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("grid")).toBeNull());
    await untilFocused(() => item, "the Builds item, handed back");
    // Opened once more for its picture.
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("grid", { name: "Builds holding or waiting for a slot" });
  },
};
