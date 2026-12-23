// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import App from "../App";
import type { LaidOut, OpenChat, SettingsInHolder } from "../bindings";
import { aWindow, rootOf, settled, type Answers } from "../projectSwitch.testkit";
import { stripNamed } from "../test-strips";
import { forgetEntering, PATIENCE } from "./entering";
import { forgetGroups } from "./links";
import { showSettingsLink } from "./show";
import { levelShown } from "./levels.testkit";

/**
 * **Settings is shown in one place per project** (#10012, spec #9987 § Windows, stories 66–67):
 * a tab window shows no Settings of its own. Its ⌘, and every settings link in it ask the window
 * holding the project (`ask_settings_in_holder`), which comes to the front and shows Settings at
 * what was asked: once nothing is open over that window, and never closing it if it shows. Back
 * from a chat in a tab window raises that tab window (T10).
 */

vi.mock("../SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

beforeEach(() => {
  forgetEntering();
  forgetGroups();
});
afterEach(() => {
  cleanup();
  clearMocks();
});

const ONE = "/home/dev/one";

function chat(session: number): OpenChat {
  return {
    session,
    name: String(session),
    cwd: null,
    harness: null,
    in_front: false,
    resumed: null,
    fresh: null,
    profile: null,
    persona: null,
    unreported: null,
    card: null,
    guessed: null,
    pinned: false,
    label: null,
    from: null,
  };
}

/** Tab window 1 of {@link ONE}, holding chat 2's tab; the project window holds chat 1's. */
const LAYOUT: LaidOut = {
  strip: null,
  tabs: [1, 2].map((session) => ({
    workspace: null,
    pinned: false,
    window: session - 1,
    front: true,
    focused: "",
    tree: { kind: "chat" as const, chat: session },
  })),
};

/** A tab window of {@link ONE}, as the core draws it, and what it asked. */
async function aTabWindow(holder: () => unknown = () => "main") {
  mockWindows("window-1");
  const asked: { cmd: string; args: Record<string, unknown> }[] = [];
  const listeners = new Map<string, number[]>();
  mockIPC((cmd, args) => {
    const given = (args ?? {}) as Record<string, unknown>;
    asked.push({ cmd, args: given });
    if (cmd === "plugin:event|listen") {
      const { event, handler } = given as unknown as { event: string; handler: number };
      listeners.set(event, [...(listeners.get(event) ?? []), handler]);
      return handler;
    }
    if (cmd === "plane_at_launch") return { plane: ONE, from: ONE, why: null };
    if (cmd === "planes_to_restore") return { windows: [], dropped: [] };
    if (cmd === "tab_window_handed") return { plane: ONE, number: 1 };
    if (cmd === "charter_windows") return ["main", "window-1"];
    if (cmd === "plane_sidebar")
      return {
        root: ONE,
        workspaces: [],
        personas: [],
        persona: null,
        unfiled: [1, 2].map(chat),
      };
    if (cmd === "opened_chats") return [1, 2].map(chat);
    if (cmd === "reopened_layout") return LAYOUT;
    if (cmd === "chat_states") return [];
    if (cmd === "chats_that_would_not_start") return [];
    if (cmd === "recent_planes") return { planes: [], dropped: [], forgetful: null };
    if (cmd === "extensions_on") return [];
    if (cmd === "ask_settings_in_holder") return holder();
    return null;
  });
  render(<App />);
  await screen.findByText("session 2");
  const say = (event: string, payload: unknown = null) =>
    act(() => {
      for (const handler of listeners.get(event) ?? [])
        window.__TAURI_INTERNALS__.runCallback(handler, { event, id: 1, payload });
    });
  const holderAsked = () =>
    asked
      .filter((one) => one.cmd === "ask_settings_in_holder")
      .map((one) => one.args.at as SettingsInHolder);
  return { say, holderAsked };
}

declare global {
  interface Window {
    __TAURI_INTERNALS__: { runCallback: (id: number, payload: unknown) => void };
  }
}

/** The command that shows a chat in the window of its project holding it, and raises that
 *  window: for a chat in a tab window, the tab window. */
const RAISE = "press_elsewhere";

const cover = () => screen.queryByRole("region", { name: "Settings" });

/** The project in front, by its name on the rail: the one Settings shows. */
const inFront = () =>
  within(stripNamed("Projects"))
    .getAllByRole("tab")
    .find((tab) => tab.getAttribute("aria-selected") === "true")
    ?.getAttribute("aria-label");

describe("in a tab window", () => {
  it("says so when the holder could not be asked", async () => {
    const { say } = await aTabWindow(() => {
      throw new Error("No window holds that project.");
    });

    say("settings-asked");

    // Said aloud, and kept with the window's results (#3344).
    await waitFor(() =>
      expect(screen.getByTestId("said-aloud")).toHaveTextContent("No window holds that project."),
    );
    expect(cover()).toBeNull();
  });

  it("⌘, asks the window holding the project, and shows no Settings here", async () => {
    const { say, holderAsked } = await aTabWindow();

    say("settings-asked");

    await waitFor(() =>
      expect(holderAsked()).toEqual([
        { level: "project", plane: ONE, workspace: null, link: null, origin: null },
      ]),
    );
    expect(cover()).toBeNull();
    expect(stripNamed("Tabs")).toBeInTheDocument();
  });

  it("a settings link asks the holder at its group, with the chat it came from in this window", async () => {
    const { holderAsked } = await aTabWindow();

    act(() => showSettingsLink({ group: "project.sandbox" }, ONE, { plane: ONE, chat: 2 }));

    await waitFor(() =>
      expect(holderAsked()).toEqual([
        {
          level: "project",
          plane: ONE,
          workspace: null,
          link: { group: "project.sandbox", workspace: null, setting: null, control: null },
          origin: { plane: ONE, chat: 2, window: 1 },
        },
      ]),
    );
    expect(cover()).toBeNull();
  });
});

describe("in the window holding the project", () => {
  const SETTINGS: Answers = {
    plane_readiness: () => ({ state: "notChecked", why: "No forge." }),
    project_settings: () => ({
      shared: {
        which: "shared",
        file: "charter.toml",
        exists: true,
        text: "",
        refusals: [],
        parsed: true,
        fields: [],
      },
      local: {
        which: "local",
        file: "charter.local.toml",
        exists: false,
        text: "",
        refusals: [],
        parsed: true,
        fields: [],
      },
    }),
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

  it("shows Settings at the level a tab window asked", async () => {
    const core = await aWindow({ projects: 2, chats: 1, workspaces: 2 }, SETTINGS);

    await core.say("settings-asked-here", {
      level: "workspace",
      plane: rootOf(1),
      workspace: "w1",
      link: null,
      origin: null,
    } satisfies SettingsInHolder);
    await settled(core.asked);

    await waitFor(() => expect(cover()).not.toBeNull());
    expect(levelShown(cover() as HTMLElement)).toBe("workspace");
    expect(inFront()).toBe("project-1");
  }, 60_000);

  it("with something open over it, Settings shows once it is closed", async () => {
    const core = await aWindow({ projects: 1, chats: 1, workspaces: 1 }, SETTINGS);
    // A project's menu on the rail, open over the window.
    fireEvent.contextMenu(within(stripNamed("Projects")).getAllByRole("tab")[0] as HTMLElement);
    await screen.findByRole("menuitem", { name: "Settings…" });

    await core.say("settings-asked-here", {
      level: "project",
      plane: rootOf(0),
      workspace: null,
      link: null,
      origin: null,
    } satisfies SettingsInHolder);
    // Longer than a way in made here waits (`PATIENCE`): the person is still in the menu.
    await new Promise((done) => setTimeout(done, PATIENCE + 200));
    expect(cover()).toBeNull();
    expect(screen.getByRole("menu")).toBeInTheDocument();

    fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(levelShown(cover() as HTMLElement)).toBe("project");
  }, 60_000);

  /** What ⌘, in a tab window of project `n` asks. */
  const plainAsk = (n: number): SettingsInHolder => ({
    level: "project",
    plane: rootOf(n),
    workspace: null,
    link: null,
    origin: null,
  });

  /** What a way in that waits for something open over the window says. */
  const waits = () => screen.queryByText("Settings opens once this closes.");

  it("says it waits while something is open over it, and stops as Settings shows", async () => {
    const core = await aWindow({ projects: 1, chats: 1, workspaces: 1 }, SETTINGS);
    fireEvent.contextMenu(within(stripNamed("Projects")).getAllByRole("tab")[0] as HTMLElement);
    await screen.findByRole("menuitem", { name: "Settings…" });
    expect(waits()).toBeNull();

    await core.say("settings-asked-here", plainAsk(0));

    await waitFor(() => expect(waits()).not.toBeNull());
    expect(waits()?.closest('[role="status"]')).not.toBeNull();
    expect(cover()).toBeNull();
    // The menu is still the person's: the line took neither it nor the keyboard.
    expect(screen.getByRole("menu").contains(document.activeElement)).toBe(true);

    fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(waits()).toBeNull();
  }, 60_000);

  it("a hidden menu or dialog holds nothing up", async () => {
    // jsdom lays nothing out, so it is told what is hidden.
    Object.defineProperty(HTMLElement.prototype, "checkVisibility", {
      configurable: true,
      value(this: HTMLElement) {
        return this.closest("[data-hidden-here]") === null;
      },
    });
    const hidden = document.body.appendChild(document.createElement("div"));
    hidden.dataset.hiddenHere = "";
    for (const role of ["menu", "listbox", "dialog"])
      hidden.appendChild(document.createElement("div")).setAttribute("role", role);
    try {
      const core = await aWindow({ projects: 1, chats: 1, workspaces: 1 }, SETTINGS);

      await core.say("settings-asked-here", plainAsk(0));
      await settled(core.asked);

      await waitFor(() => expect(cover()).not.toBeNull());
      expect(waits()).toBeNull();
      // Nor does it keep a second ⌘, from leaving Settings.
      await core.say("settings-asked");
      await waitFor(() => expect(cover()).toBeNull());
    } finally {
      hidden.remove();
      delete (HTMLElement.prototype as Partial<HTMLElement>).checkVisibility;
    }
  }, 60_000);

  it("⌘, from a tab window while Settings shows keeps it shown", async () => {
    const core = await aWindow({ projects: 1, chats: 1, workspaces: 1 }, SETTINGS);
    const asked: SettingsInHolder = {
      level: "project",
      plane: rootOf(0),
      workspace: null,
      link: null,
      origin: null,
    };
    await core.say("settings-asked-here", asked);
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    const shown = cover();

    // A second ⌘, there: the tab window asks again, and Settings stays, never closed and shown
    // again (the same region, not a new one).
    await core.say("settings-asked-here", asked);
    await settled(core.asked);
    await new Promise((done) => setTimeout(done, 100));

    expect(cover()).toBe(shown);
    expect(levelShown(cover() as HTMLElement)).toBe("project");
  }, 60_000);

  it("⌘, from another project's tab window shows that project's Settings", async () => {
    const core = await aWindow({ projects: 2, chats: 1, workspaces: 1 }, SETTINGS);
    await core.say("settings-asked-here", plainAsk(0));
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(inFront()).toBe("project-0");

    await core.say("settings-asked-here", plainAsk(1));
    expect(cover()).not.toBeNull();
    await settled(core.asked);

    await waitFor(() => expect(inFront()).toBe("project-1"));
    expect(cover()).not.toBeNull();
    expect(levelShown(cover() as HTMLElement)).toBe("project");
  }, 60_000);

  it("⌘, from a tab window is read against the project Settings shows now, not the one it opened on", async () => {
    const core = await aWindow({ projects: 2, chats: 1, workspaces: 1 }, SETTINGS);
    await core.say("settings-asked-here", plainAsk(0));
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    // The rail moves Settings to the other project.
    fireEvent.click(within(stripNamed("Projects")).getByRole("tab", { name: "project-1" }));
    await settled(core.asked);
    expect(inFront()).toBe("project-1");
    expect(cover()).not.toBeNull();

    await core.say("settings-asked-here", plainAsk(0));
    await settled(core.asked);

    await waitFor(() => expect(inFront()).toBe("project-0"));
    expect(cover()).not.toBeNull();
  }, 60_000);

  it("⌘, from a tab window while Settings shows for a chat keeps Back to it", async () => {
    const core = await aWindow(
      { projects: 1, chats: 2, workspaces: 1, tabWindowed: [2] },
      SETTINGS,
    );
    await core.say("settings-asked-here", {
      level: "project",
      plane: rootOf(0),
      workspace: null,
      link: { group: "project.general", workspace: null, setting: null, control: null },
      origin: { plane: rootOf(0), chat: 2, window: 1 },
    } satisfies SettingsInHolder);
    await settled(core.asked);
    const backTo = () =>
      within(cover() as HTMLElement).queryByRole("button", { name: /^Back to / });
    await waitFor(() => expect(backTo()).not.toBeNull());

    await core.say("settings-asked-here", {
      level: "workspace",
      plane: rootOf(0),
      workspace: "w0",
      link: null,
      origin: null,
    } satisfies SettingsInHolder);
    await settled(core.asked);
    await new Promise((done) => setTimeout(done, 100));

    expect(backTo()).not.toBeNull();
    expect(levelShown(cover() as HTMLElement)).toBe("project");
  }, 60_000);

  it("Back closes Settings and raises the tab window the chat is in", async () => {
    const sent: { cmd: string; args: Record<string, unknown> }[] = [];
    const keep = (cmd: string) => (args: Record<string, unknown>) => {
      sent.push({ cmd, args });
      return null;
    };
    const core = await aWindow(
      { projects: 1, chats: 2, workspaces: 1, tabWindowed: [2] },
      { ...SETTINGS, [RAISE]: keep(RAISE) },
    );
    await core.say("settings-asked-here", {
      level: "project",
      plane: rootOf(0),
      workspace: null,
      link: { group: "project.general", workspace: null, setting: null, control: null },
      origin: { plane: rootOf(0), chat: 2, window: 1 },
    } satisfies SettingsInHolder);
    await settled(core.asked);
    const press = await waitFor(() => {
      const found = within(cover() as HTMLElement).queryByRole("button", { name: /^Back to / });
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });

    fireEvent.click(press);
    await settled(core.asked);

    expect(cover()).toBeNull();
    await waitFor(() =>
      expect(sent).toEqual([{ cmd: RAISE, args: { plane: rootOf(0), chat: 2 } }]),
    );
  }, 60_000);
});
