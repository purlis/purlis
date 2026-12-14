// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it } from "vitest";
import { SETTINGS_LINK, type SettingsLinkAsk } from "./settings/links";
import type { GitlabShown } from "./bindings";
import { GitLabAccessTab } from "./GitLabAccessTab";

const NONE: GitlabShown = {
  rows: [{ host: "git.acme.internal", personas: [], by_hand: [] }],
};
const SET_UP: GitlabShown = {
  rows: [{ host: "git.acme.internal", personas: ["steward"], by_hand: [] }],
};

function fake(answers: Record<string, unknown>) {
  const asked: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd, args) => {
    asked.push({ cmd, args: args as Record<string, unknown> });
    if (cmd in answers) {
      const said = answers[cmd];
      if (said instanceof Error) throw said;
      return said;
    }
    throw new Error(`nothing fakes ${cmd}`);
  });
  return asked;
}

afterEach(() => {
  cleanup();
  clearMocks();
});

describe("GitLab access", () => {
  it("sets nothing up: no token box and no Set up button", async () => {
    fake({ gitlab_access_list: NONE });
    render(<GitLabAccessTab plane="p" />);
    expect(await screen.findByRole("heading", { name: "git.acme.internal" })).toBeTruthy();
    expect(screen.getByText("This host has no token set up.")).toBeTruthy();
    expect(screen.queryByLabelText(/GitLab token/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Set up GitLab access" })).toBeNull();
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it("removes a token set up before, only after asking", async () => {
    const asked = fake({ gitlab_access_list: SET_UP, gitlab_access_remove: null });
    render(<GitLabAccessTab plane="p" />);
    expect(await screen.findByText(/set up before is kept for steward/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(asked.some((one) => one.cmd === "gitlab_access_remove")).toBe(false);
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
    expect(await screen.findByText(/stays valid on GitLab until you revoke it/)).toBeTruthy();
    expect(asked.find((one) => one.cmd === "gitlab_access_remove")?.args).toMatchObject({
      host: "git.acme.internal",
    });
  });
});

describe("The one sign-in", () => {
  it("says the sign-in replaces it, a pool's chats included, and points to Accounts", async () => {
    fake({ gitlab_access_list: NONE });
    const heard: SettingsLinkAsk[] = [];
    const hear = (event: Event) => heard.push((event as CustomEvent<SettingsLinkAsk>).detail);
    window.addEventListener(SETTINGS_LINK, hear);
    render(<GitLabAccessTab plane="p" />);
    expect(await screen.findByText("Your sign-in replaces this")).toBeTruthy();
    expect(screen.queryByText(/keeps working until then/)).toBeNull();
    // #8288: a chat on a pool's glab goes through the same sign-in, as Pool setup says of gh.
    expect(screen.getByText(/A chat on a pool uses your sign-in too/)).toBeTruthy();
    expect(screen.queryByText(/runner's token connection/)).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Open accounts" }));
    window.removeEventListener(SETTINGS_LINK, hear);
    expect(heard).toEqual([{ plane: "p", link: { group: "you.accounts" } }]);
  });
});
