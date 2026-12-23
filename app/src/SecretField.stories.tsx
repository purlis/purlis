// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A field that names a vault entry** (`SecretField.tsx`, #3186): its list open with New secret…
 * last, a pasted literal refused with the link to the vault, and the dialog a new entry is made
 * in. Every vault and key is a stand-in.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, screen, waitFor, within } from "storybook/test";
import { mockIPC } from "@tauri-apps/api/mocks";
import { useState } from "react";
import { SecretField } from "./SecretField";
import { ENTRIES } from "./secretAsk.testkit";
import { SettingRow } from "./settings/components";
import {
  expectFocusInSight,
  pictureNow,
  untilFocused,
  untilFocusWithin,
  untilSeenInDialog,
} from "./stories.testkit";
import type { VaultEntry } from "./VaultEntryPicker";

function InARow({ start }: { start?: VaultEntry }) {
  const [picked, setPicked] = useState(start);
  return (
    <SettingRow
      label="Signs in with"
      help="For a private repository: the vault entry that holds its token."
      grouped
      control={(ids) => <SecretField ids={ids} plane="p" picked={picked} onPick={setPicked} />}
    />
  );
}

const meta: Meta<typeof InARow> = {
  title: "Views/Secret field",
  component: InARow,
  beforeEach: () => {
    mockIPC((cmd) => (cmd === "vault_entries" ? ENTRIES : new Promise(() => {})));
  },
};
export default meta;
type Story = StoryObj<typeof InARow>;

const theField = () => screen.getByRole("button", { name: /Signs in with/ });

/** The list from the keyboard: the entries by vault, New secret… last whatever is filtered;
 *  Escape leaves the entry as it was. */
export const Open: Story = {
  // No picture of the list, as the Secret ask's ThePickerOpen has none: its popover is not stable
  // to draw. What is pictured is the field holding an entry.
  args: { start: { vault: "team", key: "GITHUB_TOKEN" } },
  play: async ({ userEvent }) => {
    await userEvent.tab();
    await untilFocused(theField, "Open: Tab onto the field");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    const filter = await screen.findByRole("textbox", { name: "Filter" });
    await untilFocused(() => filter, "Open: the filter takes the keyboard");
    await screen.findByRole("option", { name: "SENTRY_DSN" });
    await userEvent.keyboard("sentry");
    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(2));
    await expect(screen.getByRole("option", { name: "New secret…" })).toBeVisible();
    await userEvent.keyboard("{ArrowDown}");
    expectFocusInSight();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull(), { timeout: 5000 });
    await untilFocused(theField, "Open: Escape goes back to the field");
    await expect(theField()).toHaveTextContent("GITHUB_TOKEN");
  },
};

/** A pasted literal: refused, never said back, with the way to the vault. */
export const PastedLiteral: Story = {
  play: async ({ canvas, userEvent }) => {
    await userEvent.tab();
    await untilFocused(theField, "PastedLiteral: Tab onto the field");
    // At what has the keyboard, its clipboard whole: `fireEvent.paste` copies only a
    // DataTransfer's own properties, which a browser's has none of, so it pastes nothing.
    await userEvent.paste("stand-in-literal");
    await expect(await canvas.findByRole("alert")).toHaveTextContent(/never holds a secret itself/);
    const way = await canvas.findByRole("button", { name: "Open vault…" });
    await userEvent.tab();
    await untilFocused(() => way, "PastedLiteral: Tab onto the way to the vault");
    expectFocusInSight();
  },
};

/** New secret…: the vault it is kept in, its name and its value; Escape keeps nothing. */
export const NewSecret: Story = {
  parameters: { screenshot: "page" },
  play: async ({ userEvent }) => {
    await userEvent.tab();
    await untilFocused(theField, "NewSecret: Tab onto the field");
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("option", { name: "SENTRY_DSN" });
    await userEvent.keyboard("new secret");
    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
    await userEvent.keyboard("{ArrowDown}{Enter}");
    const dialog = await screen.findByRole("dialog", { name: "New secret" });
    await untilFocusWithin(() => dialog, "NewSecret: the dialog takes the keyboard");
    expectFocusInSight();
    await untilSeenInDialog(within(dialog).getByText("Name"));
    await pictureNow();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull(), { timeout: 5000 });
    await expect(theField()).toHaveTextContent("Pick an entry from your vaults");
  },
};
