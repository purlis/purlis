// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it } from "vitest";
import { SETTINGS_LINK, type SettingsLinkAsk } from "./settings/links";
import type { IdentitiesShown, IdentityRow, IdentityStand } from "./bindings";
import { AgentIdentityTab } from "./AgentIdentityTab";

const NONE: IdentitiesShown = {
  rows: [],
  pending: [],
  owners: [{ name: "acme", personal: false }],
  personas: ["steward", "reviewer"],
};

const ROW: IdentityRow = {
  host: "github.com",
  app: "Iv23li",
  personas: ["steward"],
  acts_as: "acme-purlis-agent",
  repos: 12,
  settings_page: "https://github.com/organizations/acme/settings/apps/acme-purlis-agent",
  trouble: null,
  by_hand: false,
};

const STAND: IdentityStand = {
  acts_as: "acme-purlis-agent",
  owner: "acme",
  installed: true,
  workflows: false,
  install_page: "https://github.com/apps/acme-purlis-agent/installations/new",
  settings_page: "https://github.com/organizations/acme/settings/apps/acme-purlis-agent",
};

/** The commands, each answered from `answers`, with what each was asked. */
function fake(answers: Record<string, unknown>) {
  const asked: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd, args) => {
    asked.push({ cmd, args: args as Record<string, unknown> });
    if (cmd in answers) {
      const said = answers[cmd];
      return typeof said === "function" ? (said as () => unknown)() : said;
    }
    throw new Error(`nothing fakes ${cmd}`);
  });
  return asked;
}

afterEach(() => {
  cleanup();
  clearMocks();
});

/** The commands that set an identity up, which the core refuses since One login (#8244). */
const SETTING_UP = /^agent_identity_(create|finish|lines|stand|reopen)/;

describe("Agent identity", () => {
  it("sets nothing up: no Create the GitHub App, and nothing to tick", async () => {
    const asked = fake({ agent_identities: { ...NONE, rows: [ROW] } });
    render(<AgentIdentityTab plane="p" />);
    await screen.findByRole("region", { name: "github.com" });
    expect(screen.queryByRole("button", { name: "Create the GitHub App" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Set up for another owner" })).toBeNull();
    expect(screen.queryByRole("checkbox")).toBeNull();
    expect(asked.filter((one) => SETTING_UP.test(one.cmd))).toEqual([]);
  });

  it("says nothing is set up where nothing is", async () => {
    fake({ agent_identities: NONE });
    render(<AgentIdentityTab plane="p" />);
    expect(await screen.findByText("Nothing is set up here")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Create the GitHub App" })).toBeNull();
  });

  it("shows what a row acts as, on how many repos and for whom", async () => {
    fake({ agent_identities: { ...NONE, rows: [ROW] } });
    render(<AgentIdentityTab plane="p" />);
    const row = await screen.findByRole("region", { name: "github.com" });
    expect(within(row).getByText("acme-purlis-agent on 12 repos")).toBeTruthy();
    expect(within(row).getByText("steward")).toBeTruthy();
  });

  it("asks before removing, then says what remains on GitHub", async () => {
    const asked = fake({
      agent_identities: { ...NONE, rows: [ROW] },
      agent_identity_remove: { settings_page: ROW.settings_page },
    });
    render(<AgentIdentityTab plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Remove" }));
    expect(asked.some((one) => one.cmd === "agent_identity_remove")).toBe(false);
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
    expect(await screen.findByText(/The App itself stays on GitHub/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Delete it on GitHub" })).toBeTruthy();
  });

  it("offers an App made and never finished for removal alone", async () => {
    const asked = fake({
      agent_identities: { ...NONE, pending: [{ app: "Iv23li", stand: STAND, trouble: null }] },
      agent_identity_remove: { settings_page: ROW.settings_page },
    });
    render(<AgentIdentityTab plane="p" />);
    const row = await screen.findByRole("region", { name: "App Iv23li" });
    expect(within(row).queryByRole("button", { name: "Finish" })).toBeNull();
    await userEvent.click(within(row).getByRole("button", { name: "Remove" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
    expect(await screen.findByText(/The App itself stays on GitHub/)).toBeTruthy();
    expect(asked.find((one) => one.cmd === "agent_identity_remove")?.args).toMatchObject({
      app: "Iv23li",
    });
    expect(asked.filter((one) => SETTING_UP.test(one.cmd))).toEqual([]);
  });

  it("reads again from where a read failed", async () => {
    let tries = 0;
    fake({
      agent_identities: () => (++tries === 1 ? Promise.reject("It didn't read.") : NONE),
    });
    render(<AgentIdentityTab plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Read again" }));
    expect(await screen.findByText("Nothing is set up here")).toBeTruthy();
  });

  it("offers no Remove on a line written by hand", async () => {
    fake({
      agent_identities: {
        ...NONE,
        rows: [{ ...ROW, by_hand: true, acts_as: null, repos: null, settings_page: null }],
      },
    });
    render(<AgentIdentityTab plane="p" />);
    expect(await screen.findByText(/written by hand/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Remove" })).toBeNull();
    expect(screen.queryByText("Set up")).toBeNull();
  });
});

describe("The one sign-in", () => {
  it("says the sign-in replaces it, what a pool uses today, and points to Accounts", async () => {
    fake({ agent_identities: NONE });
    const heard: SettingsLinkAsk[] = [];
    const hear = (event: Event) => heard.push((event as CustomEvent<SettingsLinkAsk>).detail);
    window.addEventListener(SETTINGS_LINK, hear);
    render(<AgentIdentityTab plane="p" />);
    expect(await screen.findByText("Your sign-in replaces this")).toBeTruthy();
    expect(screen.queryByText(/keeps working until then/)).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Open accounts" }));
    window.removeEventListener(SETTINGS_LINK, hear);
    expect(heard).toEqual([{ plane: "p", link: { group: "you.accounts" } }]);
  });
});
