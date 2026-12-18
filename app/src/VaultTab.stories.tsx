// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A vault's tab with linked entries** (#5069): a key that reads another entry's value names
 * that entry under its own name, and deleting an entry other keys link to says how many links
 * break. The core is faked at its command boundary; no value is ever drawn.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { VaultContents, VaultSecret } from "./bindings";
import { VaultTab } from "./VaultTab";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

function secret(key: string, over: Partial<VaultSecret> = {}): VaultSecret {
  return {
    key,
    size: "16–31 bytes",
    updated: "2026-09-24T11:32:17Z",
    link: null,
    linked_by: 0,
    no_seed: false,
    ...over,
  };
}

const LINKED: VaultContents = {
  name: "ops",
  provider: "keyring",
  count: 3,
  health: { ok: true, detail: "3 secrets in the system keyring" },
  secrets: [
    secret("API_TOKEN", { linked_by: 2 }),
    secret("STRIPE_KEY", { link: { vault: "team", key: "STRIPE" }, size: null, updated: null }),
    secret("WEBHOOK", { link: { vault: "ops", key: "API_TOKEN" }, size: null, updated: null }),
  ],
  refused: null,
  identity_unset_elsewhere: [],
  identity: [],
  identity_in_app_env: [],
  left_behind: [],
};

function answers() {
  mockIPC((cmd) => (cmd === "vault_open" ? LINKED : new Promise(() => {})));
}

/** A key that may be remembered for `shop`, which names no vault (#5240). */
function answersWithPersonas() {
  mockIPC((cmd) => {
    if (cmd === "vault_open") return LINKED;
    if (cmd === "secret_need_personas")
      return [
        {
          persona: "shop",
          file: "personas/shop/persona.md",
          declares: [],
          names_no_vault: true,
        },
      ];
    return new Promise(() => {});
  });
}

const meta: Meta<typeof VaultTab> = {
  title: "Views/Vault secrets",
  component: VaultTab,
  args: { plane: "p", vault: "ops", onChanged: () => {} },
};
export default meta;
type Story = StoryObj<typeof VaultTab>;

export const LinkedEntries: Story = {
  beforeEach: answers,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await page.findByText("Linked to STRIPE in team");
  },
};

/** The rows from the keyboard to a linked-to entry's menu, and its Delete… asking first. */
export const DeleteALinkedToEntry: Story = {
  beforeEach: answers,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const row = await page.findByRole("row", { name: /^API_TOKEN/ });
    row.focus();
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    const body = within(document.body);
    const menu = await body.findByRole("menu", { name: "API_TOKEN" });
    expectFocusInSight();
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Delete…" }));
    const asking = await body.findByRole("alertdialog", { name: "Delete API_TOKEN from ops?" });
    await expect(asking).toHaveTextContent("2 linked entries read it.");
    await expect(within(asking).getByRole("button", { name: "Cancel" })).toHaveFocus();
    expectFocusInSight();
  },
};

/** Deleting a link says the entry it reads keeps its value; Escape keeps both. */
export const DeleteALink: Story = {
  beforeEach: answers,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const row = await page.findByRole("row", { name: /^STRIPE_KEY/ });
    row.focus();
    await userEvent.keyboard("{Enter}");
    const body = within(document.body);
    const menu = await body.findByRole("menu", { name: "STRIPE_KEY" });
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Delete…" }));
    const asking = await body.findByRole("alertdialog", { name: "Delete STRIPE_KEY from ops?" });
    await expect(asking).toHaveTextContent("Only the link goes. STRIPE in team keeps its value.");
    expectFocusInSight();
    await userEvent.keyboard("{Escape}");
    await expect(body.queryByRole("alertdialog")).toBeNull();
  },
};

const HELD: VaultContents = {
  ...LINKED,
  secrets: [secret("APP_PASSWORD"), secret("MAIL_PASSWORD", { no_seed: true })],
  count: 2,
};

function holding() {
  mockIPC((cmd) => {
    if (cmd === "vault_open") return HELD;
    if (cmd === "vault_secret_mark_no_seed")
      throw "APP_PASSWORD holds an authenticator app's address, which carries a 2FA seed, so purlis didn't mark it";
    return new Promise(() => {});
  });
}

/** A key's row, from the keyboard, to its Mark as no 2FA seed…. */
async function askToMark(canvasElement: HTMLElement) {
  const page = within(canvasElement);
  const row = await page.findByRole("row", { name: /^APP_PASSWORD/ });
  row.focus();
  expectFocusInSight();
  await userEvent.keyboard("{Enter}");
  const body = within(document.body);
  await body.findByRole("menu", { name: "APP_PASSWORD" });
  expectFocusInSight();
  await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}{Enter}");
  return body.findByRole("alertdialog", { name: "Mark APP_PASSWORD as no 2FA seed?" });
}

/** A key the person marked says so on its row, and its menu takes the mark off. */
export const MarkedAsNoSeed: Story = {
  beforeEach: holding,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await page.findByText("Marked as no 2FA seed. Fills as a plain value.");
    const row = await page.findByRole("row", { name: /^MAIL_PASSWORD/ });
    row.focus();
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    const menu = await within(document.body).findByRole("menu", { name: "MAIL_PASSWORD" });
    expectFocusInSight();
    await within(menu).findByRole("menuitem", { name: "Remove the no-seed mark" });
    await userEvent.keyboard("{Escape}");
  },
};

/**
 * The rows from the keyboard to Mark as no 2FA seed…, which says what it is for and starts on
 * Cancel, since the mark widens what a chat can fill. The grant is reached on purpose, and Escape
 * marks nothing.
 */
export const MarkAsNoSeedAsksFirst: Story = {
  beforeEach: holding,
  play: async ({ canvasElement }) => {
    const asking = await askToMark(canvasElement);
    await expect(asking).toHaveTextContent("a 16-letter app password");
    await expect(within(asking).getByRole("button", { name: "Cancel" })).toHaveFocus();
    expectFocusInSight();
    await userEvent.tab();
    await expect(within(asking).getByRole("button", { name: "Mark as no 2FA seed" })).toHaveFocus();
    expectFocusInSight();
    await userEvent.keyboard("{Escape}");
    await waitFor(() =>
      expect(within(document.body).queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
  },
};

/** The core's refusal, in the dialog beside the question. */
export const MarkAsNoSeedRefused: Story = {
  beforeEach: holding,
  play: async ({ canvasElement }) => {
    const asking = await askToMark(canvasElement);
    await userEvent.click(within(asking).getByRole("button", { name: "Mark as no 2FA seed" }));
    await within(asking).findByRole("alert");
  },
};

/**
 * #5240: *Offer as a Secret need ▸* opens the exact line, its purpose to type and the `vault:`
 * line, reached and added by the keyboard alone.
 */
export const OfferAsASecretNeed: Story = {
  parameters: { screenshot: "page" },
  beforeEach: () => answersWithPersonas(),
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    const more = await page.findByRole("button", { name: "More for API_TOKEN" });
    more.focus();
    await userEvent.keyboard("{Enter}");
    (await page.findByRole("menuitem", { name: "Offer as a Secret need" })).focus();
    await userEvent.keyboard("{Enter}");
    (await page.findByRole("menuitem", { name: "shop" })).focus();
    await userEvent.keyboard("{Enter}");
    const dialog = await page.findByRole("dialog", { name: "Remember API_TOKEN for shop" });
    // Once the dialog has come in.
    await waitFor(() => expect(within(dialog).getByText("secret-need.API_TOKEN:")).toBeVisible());
    await expect(within(dialog).getByText("vault: ops")).toBeVisible();
    const add = within(dialog).getByRole("button", { name: "Add the line" });
    await expect(add).toBeDisabled();
    const purpose = within(dialog).getByRole("textbox", { name: "What API_TOKEN is for" });
    purpose.focus();
    await userEvent.keyboard("reach the API");
    await expect(add).toBeEnabled();
    expectFocusInSight();
  },
};

/** A 1Password vault read through two variables, its tokens held as told (#1528). */
function twoVariables(
  first: "unset" | "environment" | "keyring",
  second: "unset" | "environment" | "keyring",
): VaultContents {
  const read = first !== "unset" && second !== "unset";
  return {
    ...LINKED,
    provider: "1password",
    count: read ? 1 : 0,
    health: { ok: read, detail: read ? "1 secret in 1Password" : "No token yet" },
    secrets: read ? [secret("DEPLOY", { size: null, updated: null })] : [],
    refused: read
      ? null
      : { why: "vault 'ops' is read through $OP_CONNECT_TOKEN, which is unset.", kind: "no-token" },
    identity: [
      { variable: "OP_TEAM_TOKEN", held: first, kept: false },
      { variable: "OP_CONNECT_TOKEN", held: second, kept: false },
    ],
    identity_in_app_env: [],
  };
}

const opens = (contents: VaultContents) => () => {
  mockIPC((cmd) => (cmd === "vault_open" ? contents : new Promise(() => {})));
};

/** No token yet for either: Store is off until a box holds something. */
export const TwoVariablesNoToken: Story = {
  beforeEach: opens(twoVariables("unset", "unset")),
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const box = await page.findByLabelText("Token for $OP_TEAM_TOKEN");
    const store = page.getByRole("button", { name: "Store the token for $OP_TEAM_TOKEN" });
    await expect(store).toBeDisabled();
    box.focus();
    expectFocusInSight();
    await userEvent.keyboard("ops_example");
    await expect(store).toBeEnabled();
    await userEvent.tab();
    await expect(store).toHaveFocus();
    expectFocusInSight();
  },
};

/** One kept and one in purlis's environment: Change opens the kept one's box, Escape closes it. */
export const TwoVariablesKeptAndInEnvironment: Story = {
  beforeEach: opens(twoVariables("keyring", "environment")),
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const change = await page.findByRole("button", {
      name: "Change the token for $OP_TEAM_TOKEN",
    });
    change.focus();
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    const box = await page.findByLabelText("Token for $OP_TEAM_TOKEN");
    await untilFocused(() => box, "Change puts the keyboard on the token's box");
    await userEvent.keyboard("{Escape}");
    await untilFocused(
      () => page.getByRole("button", { name: "Change the token for $OP_TEAM_TOKEN" }),
      "Escape returns to Change",
    );
  },
};

/** An old token a store could not remove: said until it is removed. */
export const AnItemLeftBehind: Story = {
  beforeEach: opens({
    ...LINKED,
    left_behind: [
      {
        service: "purlis/@identity/0123456789abcdef",
        account: "OP_TEAM_TOKEN",
        why: "the keychain refused",
      },
    ],
  }),
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const remove = await page.findByRole("button", { name: "Remove it again" });
    remove.focus();
    expectFocusInSight();
    await userEvent.tab();
    await expect(page.getByRole("button", { name: "Copy service and account" })).toHaveFocus();
    expectFocusInSight();
  },
};
