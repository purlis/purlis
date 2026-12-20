// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, settled, type Answers } from "../projectSwitch.testkit";
import { forgetRailMode } from "../railMode";
import { forgetEntering } from "./entering";
import { forgetGroups } from "./links";
import { levelShown } from "./levels.testkit";

/**
 * **What each ask out of Settings does** (#10001, spec #9987 § The asks table, stories 46–50):
 * a link to another group stays in Settings; a dialog Settings opens itself is drawn over it; an
 * ask that opens work closes Settings first, then opens it. And **the palette under Settings**
 * lists the window's rows and the settings rows: a settings row changes what Settings shows,
 * any other closes Settings first, then runs.
 */

vi.mock("../SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane" tabIndex={-1} aria-label={`chat ${session}`} />
  ),
}));

beforeEach(() => {
  forgetEntering();
  forgetGroups();
});
afterEach(() => {
  cleanup();
  clearMocks();
  forgetRailMode();
});

const FILE = (which: "shared" | "local") => ({
  which,
  file: which === "shared" ? "charter.toml" : "charter.local.toml",
  exists: which === "shared",
  text: "",
  refusals: [],
  parsed: true,
  fields: [],
});

/** What a project's and a workspace's settings are read as: empty files. */
const SETTINGS: Answers = {
  plane_readiness: () => ({ state: "notChecked", why: "No forge." }),
  project_settings: () => ({ shared: FILE("shared"), local: FILE("local") }),
  workspace_settings: (given) => ({
    workspace: given.workspace,
    file: `workspaces/${String(given.workspace)}/workspace.json`,
    exists: true,
    text: "{}\n",
    refusals: [],
    parsed: true,
    fields: [],
    live: false,
  }),
};

const SHAPE = { projects: 2, chats: 1, workspaces: 2 };

/** Settings, as the window shows it: a region named so. */
const cover = () => screen.queryByRole("region", { name: "Settings" });
const covering = () => {
  const found = cover();
  if (found === null) throw new Error("Settings is not shown");
  return found;
};
/** The group Settings shows, by its heading. */
const groupShown = (label: string) =>
  within(covering()).queryByRole("heading", { level: 2, name: label });

const openPalette = async () => {
  await userEvent.keyboard("{F2}");
  return screen.findByRole("dialog", { name: "Command palette" });
};
/** The rows the palette lists for what is typed into it. */
const rowsFor = async (typed: string) => {
  const dialog = await openPalette();
  await userEvent.keyboard(typed);
  return within(dialog)
    .queryAllByRole("option")
    .map((row) => row.getAttribute("aria-label") ?? row.textContent ?? "");
};
async function palette(row: string) {
  await openPalette();
  await userEvent.keyboard(row);
  await userEvent.keyboard("{Enter}");
}

/** The window, with Settings shown over its first project at the Project level. */
async function atProject(answers: Answers = SETTINGS) {
  const core = await aWindow(SHAPE, answers);
  await palette("Project settings…");
  await settled(core.asked);
  await waitFor(() => expect(levelShown()).toBe("project"));
  return core;
}

describe("the palette under Settings", () => {
  it("lists the window's rows and the target's settings group rows", async () => {
    await atProject();

    const rows = await rowsFor("settings");
    expect(rows.some((row) => row.includes("Project settings: Saving"))).toBe(true);
    expect(rows.some((row) => row.includes("Your settings: Text"))).toBe(true);
    await userEvent.keyboard("{Escape}");

    expect((await rowsFor("Extensions")).some((row) => row.includes("Extensions…"))).toBe(true);
  }, 60_000);

  it("lists each setting, once typed", async () => {
    await atProject();

    const rows = await rowsFor("Saving › Mode");
    expect(rows.some((row) => row.includes("Project settings: Saving › Mode"))).toBe(true);
  }, 60_000);

  it("a settings group row changes what Settings shows, which stays", async () => {
    const { asked } = await atProject();

    await palette("Project settings: Saving");
    await settled(asked);

    expect(cover()).not.toBeNull();
    await waitFor(() => expect(groupShown("Saving")).not.toBeNull());
  }, 60_000);

  it("a Your settings group row changes the level, and Settings stays", async () => {
    const { asked } = await atProject();

    await palette("Your settings: Text");
    await settled(asked);

    expect(cover()).not.toBeNull();
    await waitFor(() => expect(levelShown()).toBe("you"));
    await waitFor(() => expect(groupShown("Text")).not.toBeNull());
  }, 60_000);

  it("a work row closes Settings, then runs", async () => {
    const { asked } = await atProject();

    await palette("Extensions…");
    await settled(asked);

    expect(cover()).toBeNull();
    expect(await screen.findByRole("dialog", { name: /Extensions/ })).toBeInTheDocument();
  }, 60_000);
});

describe("the asks table: stays", () => {
  it("a link to another group stays in Settings and shows that group", async () => {
    const { asked } = await atProject();
    fireEvent.click(
      within(within(covering()).getByRole("navigation", { name: "Groups" })).getByRole("button", {
        name: "Dispatch",
      }),
    );
    await settled(asked);
    const before = covering();

    await userEvent.click(within(covering()).getByRole("button", { name: "Go to Attention…" }));
    await settled(asked);

    // The same Settings, never closed and shown again.
    expect(cover()).toBe(before);
    await waitFor(() => expect(levelShown()).toBe("you"));
    await waitFor(() => expect(groupShown("Attention")).not.toBeNull());
  }, 60_000);
});
