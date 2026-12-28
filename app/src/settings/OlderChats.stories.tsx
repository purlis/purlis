// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The chats a phone is shown the conversation of only** (#10585): each with the press that lets
 * phones be shown it whole, and the list once one was pressed. The core is faked at its command
 * boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { expect, userEvent, waitFor, within } from "storybook/test";
import type { ChatFromBefore } from "../bindings";
import { expectFocusInSight, pictureNow, untilFocused } from "../stories.testkit";
import { olderChats } from "./olderChats";

const chat = (session: number, name: string, project: string): ChatFromBefore => ({
  plane: `/p/${project}`,
  session,
  chat: `chat-${session}`,
  name,
  project,
});

let chats: ChatFromBefore[] = [];

/** The row's control under its help, on a page of Settings at the width it has in the window. */
function OlderChats() {
  const { control } = olderChats.useControl();
  return (
    <div className="ui-settings-page" style={{ inlineSize: "min(40rem, 100vw - 3rem)" }}>
      <h2 id="older-chats">{olderChats.label}</h2>
      <p id="older-chats-help" className="ui-setting-help ui-text-secondary">
        {olderChats.help}
      </p>
      {typeof control === "function"
        ? control({
            id: "older",
            labelledBy: "older-chats",
            describedBy: "older-chats-help",
          } as never)
        : control}
    </div>
  );
}

const meta = {
  component: OlderChats,
  parameters: { screenshot: "page" },
  beforeEach: () => {
    chats = [
      chat(3, "Footer links", "website"),
      chat(7, "Release notes for the winter update", "website"),
      chat(2, "steward 2", "infrastructure"),
    ];
    mockIPC((cmd, args) => {
      if (cmd === "chats_from_before") return structuredClone(chats);
      if (cmd === "show_chat_on_phones") {
        const named = (args as { chat: string }).chat;
        chats = chats.filter((one) => one.chat !== named);
      }
      return null;
    });
    return () => clearMocks();
  },
} satisfies Meta<typeof OlderChats>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Every open chat from before, each with its press, which Tab reaches in order. */
export const Listed: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const press = (name: string) =>
      canvas.findByRole("button", { name: `Show on phones: ${name}` });
    const first = await press("Footer links");
    await userEvent.tab();
    await untilFocused(() => first, "The first chat's press");
    expectFocusInSight();
    const second = await press("Release notes for the winter update");
    await userEvent.tab();
    await untilFocused(() => second, "The second chat's press");
    expectFocusInSight();
    await pictureNow();
  },
};

/** One pressed: its row is gone, the list says so, and the keyboard stays in the list. */
export const OneShown: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const first = await canvas.findByRole("button", { name: "Show on phones: Footer links" });
    await userEvent.tab();
    await untilFocused(() => first, "The first chat's press");
    await userEvent.keyboard("{Enter}");
    await expect(await canvas.findByText("Phones are now shown Footer links.")).toBeVisible();
    // The line is there first, and the row goes once the list is read again.
    await waitFor(() =>
      expect(canvas.queryByRole("button", { name: "Show on phones: Footer links" })).toBeNull(),
    );
    const group = canvas.getByRole("group", { name: "Older chats" });
    await untilFocused(() => group, "The list keeps the keyboard");
    await userEvent.tab();
    const next = canvas.getByRole("button", {
      name: "Show on phones: Release notes for the winter update",
    });
    await untilFocused(() => next, "Tab goes on to the next chat");
    expectFocusInSight();
    await pictureNow();
  },
};
