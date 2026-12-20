// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, rootOf, settled, type Answers } from "../projectSwitch.testkit";
import { SKILL_STUDIO_IN } from "../skillStudio";
import { forgetRailMode } from "../railMode";
import { forgetEntering } from "./entering";
import {
  askProfileSignIn,
  askProfileSignOut,
  askSettingsAction,
  askThemeChat,
  forgetGroups,
  OPEN_EXTENSIONS,
  openVault,
  PICK_VAULT,
  PROFILE_SIGN_IN,
  PROFILE_SIGN_OUT,
  SETTINGS_ACTION,
  THEME_CHAT,
} from "./links";
import { levelShown } from "./levels.testkit";
import { stripNamed } from "../test-strips";
import { offeredIn, pickIn, selectNamed } from "../ui/select/select.testkit";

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
  // The Skill studio is on, so its row is offered.
  skill_studio_on: () => true,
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

/** The project's committed file holding `[persona] default = "steward"`. A view opened is
 *  answered as gone: what it draws is not this test's. */
const WITH_A_DEFAULT_PERSONA: Answers = {
  ...SETTINGS,
  open_view: () => ({ kind: "gone", why: "Not read in this test." }),
  project_settings: () => ({
    shared: {
      ...FILE("shared"),
      fields: [
        {
          path: [{ key: "persona" }, { key: "default" }],
          value: { kind: "text", value: "steward" },
        },
      ],
    },
    local: FILE("local"),
  }),
};

/** The work's tabs, by their words. */
const tabsNow = () =>
  within(stripNamed("Tabs"))
    .queryAllByRole("tab")
    .map((tab) => tab.textContent ?? "");
const frontTab = () =>
  within(stripNamed("Tabs"))
    .queryAllByRole("tab")
    .find((tab) => tab.getAttribute("aria-selected") === "true")?.textContent;

describe("the asks table: a dialog over Settings", () => {
  for (const [entry, picker] of [
    ["New persona", "Default persona"],
    ["New workspace", "Default workspace"],
  ] as const)
    it(`${entry}… from a picker shows its dialog over Settings, which stays`, async () => {
      const { asked } = await atProject();
      const before = covering();
      await waitFor(async () => expect(await offeredIn(selectNamed(picker))).toContain(`${entry}…`));

      await pickIn(selectNamed(picker), `${entry}…`);
      await settled(asked);

      expect(await screen.findByRole("dialog", { name: entry })).toBeInTheDocument();
      // Under the dialog, which hides the rest of the window from the screen reader.
      expect(screen.queryByRole("region", { name: "Settings", hidden: true })).toBe(before);
    }, 60_000);
});

describe("the asks table: leaves", () => {
  it("a persona closes Settings, then shows the persona", async () => {
    const { asked } = await aWindow(SHAPE, WITH_A_DEFAULT_PERSONA);
    const tabs = tabsNow();
    await palette("Project settings…");
    await settled(asked);

    await userEvent.click(await within(covering()).findByRole("button", { name: "Show steward" }));
    await settled(asked);

    expect(cover()).toBeNull();
    await waitFor(() => expect(tabsNow()).toHaveLength(tabs.length + 1));
    expect(frontTab()).toMatch(/steward/);
  }, 60_000);
});

/**
 * **Every other ask that opens work**, by the ask Settings' control makes: each control's own
 * test shows it makes that ask (`GrantedList`, `skillsSummary`, `profiles`, `PoolProfiles`,
 * `themeGallery`); here the window shows that Settings closes first and the ask reaches the
 * project only then. "Open the chat log" on a refused row is `ChatLogEntryPoints`' Blocked log
 * case, and the persona's is above, from its own control.
 */
describe("the asks table: leaves, by the ask each control makes", () => {
  const WITH_A_VAULT: Answers = {
    ...SETTINGS,
    open_view: () => ({ kind: "gone", why: "Not read in this test." }),
    skill_studio: () => ({ on: false }),
    // What each opens is not this test's: the theme chat's start is refused.
    theme_chat: () => {
      throw new Error("Not started in this test.");
    },
    vault_list: () => [
      { name: "team", provider: "local", count: 1, health: "ok", reads_on_open: false },
    ],
  };
  const rows: [string, string, (plane: string) => void][] = [
    ["a vault", SETTINGS_ACTION, (plane) => askSettingsAction(plane, openVault("team"))],
    ["the vault picker", SETTINGS_ACTION, (plane) => askSettingsAction(plane, PICK_VAULT)],
    ["Skill studio", SETTINGS_ACTION, (plane) => askSettingsAction(plane, `${SKILL_STUDIO_IN}w0`)],
    ["Go to Extensions…", SETTINGS_ACTION, (plane) => askSettingsAction(plane, OPEN_EXTENSIONS)],
    ["a profile's sign-in shell", PROFILE_SIGN_IN, (plane) => askProfileSignIn(plane, "work")],
    [
      "a profile's sign-out shell",
      PROFILE_SIGN_OUT,
      (plane) => askProfileSignOut(plane, "work", "docker"),
    ],
    [
      "the theme chat",
      THEME_CHAT,
      (plane) => askThemeChat({ plane, workspace: "w0", theme: null, from: null }),
    ],
  ];
  for (const [row, event, ask] of rows)
    it(`${row} closes Settings, then is asked of the project`, async () => {
      const { asked } = await atProject(WITH_A_VAULT);
      const heard: { covered: boolean; plane: unknown }[] = [];
      const hear = (said: Event) =>
        heard.push({
          covered: cover() !== null,
          plane: ((said as CustomEvent).detail as { plane?: unknown }).plane,
        });
      window.addEventListener(event, hear);
      try {
        act(() => ask(rootOf(0)));
        await settled(asked);

        expect(cover()).toBeNull();
        await waitFor(() => expect(heard).toEqual([{ covered: false, plane: rootOf(0) }]));
      } finally {
        window.removeEventListener(event, hear);
      }
    }, 60_000);
});
