// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, nameOf, rootOf, settled, type Answers } from "../projectSwitch.testkit";
import { forgetRailMode } from "../railMode";
import { askWayOut } from "../saving";
import { ASKS_CHANGED } from "../permissionAsks";
import { onAMac } from "../tabKeys";
import { stripNamed } from "../test-strips";
import { allSelects } from "../ui/select/select.testkit";
import { forgetEntering } from "./entering";
import { forgetGroups, PICK_VAULT } from "./links";
import { LEAVING_PATIENCE, leaveSettingsFor } from "./leaving";
import { showSettings, showSettingsLink } from "./show";
import { levelShown } from "./levels.testkit";

/**
 * **Settings covers the window** (#10011, spec #9987 T1): every way in shows Settings over
 * everything but the title bar and the project rail, and adds no tab; the work underneath stays
 * as it was, still running, and comes back unchanged on Done. The terminal stand-in writes as
 * xterm does, straight into its element, so a view built again is told from one kept by the
 * element itself (the shape of the spike's test, #9994).
 */

const terminals = vi.hoisted(() => ({
  started: 0,
  stopped: 0,
}));

vi.mock("../SessionPane", () => ({
  SessionPane: function TerminalStandIn({ session }: { session: number }) {
    const screenOf = useRef<HTMLDivElement>(null);
    useEffect(() => {
      terminals.started += 1;
      return () => {
        terminals.stopped += 1;
      };
    }, [session]);
    return <div data-testid="pane" ref={screenOf} tabIndex={-1} aria-label={`chat ${session}`} />;
  },
}));

beforeEach(() => {
  forgetEntering();
  forgetGroups();
});
afterEach(() => {
  cleanup();
  clearMocks();
  forgetRailMode();
  Object.assign(terminals, { started: 0, stopped: 0 });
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
  // Searched at every level, the project's readiness is read too.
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
/** Where Settings says the hand's count aloud: the live region in its head, which has no name
 *  of its own, so a screen reader reads out the count and not a label. */
const handNews = () => {
  const found = covering().querySelector<HTMLElement>('[data-part="hand-news"]');
  if (found === null) throw new Error("Settings has no live region for the hand");
  return found;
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
const projectTab = (n: number) => {
  const tab = within(stripNamed("Projects"))
    .getAllByRole("tab")
    .find((one) => one.getAttribute("aria-label") === nameOf(n));
  if (tab === undefined) throw new Error(`no tab for ${nameOf(n)}`);
  return tab;
};
const projectInFront = () =>
  within(stripNamed("Projects"))
    .getAllByRole("tab")
    .find((tab) => tab.getAttribute("aria-selected") === "true")
    ?.getAttribute("aria-label");

async function palette(row: string) {
  await userEvent.keyboard("{F2}");
  await screen.findByRole("dialog", { name: "Command palette" });
  await userEvent.keyboard(row);
  await userEvent.keyboard("{Enter}");
}

async function done(asked: Parameters<typeof settled>[0]) {
  fireEvent.click(within(covering()).getByRole("button", { name: "Done" }));
  await settled(asked);
}

describe("every way in shows Settings over the window, and adds no tab", () => {
  const ways: [string, (core: Awaited<ReturnType<typeof aWindow>>) => Promise<void>][] = [
    ["the palette's Settings…", () => palette("Settings…")],
    ["the palette's Your settings…", () => palette("Your settings…")],
    ["the palette's Project settings…", () => palette("Project settings…")],
    ["the app menu's Settings… (⌘,)", (core) => core.say("settings-asked")],
    [
      "a project's Settings… on the rail",
      async () => {
        fireEvent.contextMenu(projectTab(0));
        await userEvent.click(await screen.findByRole("menuitem", { name: "Settings…" }));
      },
    ],
    [
      "a link from a notice",
      async () => {
        act(() => showSettingsLink({ group: "you.text" }));
      },
    ],
  ];
  for (const [way, take] of ways)
    it(`through ${way}`, async () => {
      const core = await aWindow(SHAPE, SETTINGS);
      const pane = screen.getByTestId("pane");
      const tabs = tabsNow();

      await take(core);
      await settled(core.asked);

      await waitFor(() => expect(cover()).not.toBeNull());
      expect(within(covering()).getByRole("navigation", { name: "Groups" })).toBeInTheDocument();
      // The work is under it, out of the document, and still running.
      expect(pane.isConnected).toBe(false);
      expect(screen.queryByRole("tablist", { name: "Tabs" })).toBeNull();
      expect(terminals.stopped).toBe(0);
      // The title bar and the rail stay.
      expect(screen.getByTestId("title-bar")).toBeInTheDocument();
      expect(stripNamed("Projects")).toBeInTheDocument();
      // No tab was added under it.
      await done(core.asked);
      expect(tabsNow()).toEqual(tabs);
    }, 60_000);
});

describe("Done", () => {
  it("leaves the tab list, the front tab and the focus as they were", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    const pane = screen.getByTestId("pane");
    act(() => pane.focus());
    const tabs = tabsNow();
    const front = frontTab();

    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    await done(asked);

    expect(cover()).toBeNull();
    expect(tabsNow()).toEqual(tabs);
    expect(frontTab()).toBe(front);
    expect(screen.getByTestId("pane")).toBe(pane);
    await waitFor(() => expect(document.activeElement).toBe(pane));
    expect([terminals.started, terminals.stopped]).toEqual([1, 0]);
  }, 60_000);
});

/** The workspace the title bar says is current, by its chip. */
const currentWorkspace = () =>
  screen
    .getByTestId("title-bar")
    .querySelector('[data-part="workspace"][aria-current="true"] [data-part="name"]')?.textContent;
/** ⌘1 on a Mac, Ctrl+1 elsewhere: the first pinned workspace. */
const firstPinKey = () =>
  fireEvent.keyDown(window, onAMac() ? { key: "1", metaKey: true } : { key: "1", ctrlKey: true });

describe("what stays live while Settings shows", () => {
  it("⌘1–9 do nothing, the title bar and the rail stay live", async () => {
    // w1 pinned; the window comes back on w0, its first chat's workspace.
    const { asked } = await aWindow(SHAPE, {
      ...SETTINGS,
      plane_pins: () => ({
        project: false,
        workspaces: ["w1"],
        missing: [],
        order: ["w1"],
        certain: true,
      }),
    });
    await waitFor(() => expect(currentWorkspace()).toBe("w0"));
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    firstPinKey();
    await settled(asked);
    expect(currentWorkspace()).toBe("w0");
    expect(cover()).not.toBeNull();

    // The rail is live: a press changes the project, and Settings stays.
    fireEvent.click(projectTab(1));
    await settled(asked);
    expect(projectInFront()).toBe(nameOf(1));
    expect(cover()).not.toBeNull();

    // Back on the work, ⌘1 goes to the first pin: the key was held only while Settings showed.
    fireEvent.click(projectTab(0));
    await settled(asked);
    await done(asked);
    firstPinKey();
    await settled(asked);
    await waitFor(() => expect(currentWorkspace()).toBe("w1"));
  }, 60_000);
});

describe("⌘,", () => {
  it("opens at the focused workspace's level, and a second closes", async () => {
    // The window comes back with its first chat's workspace focused, w0. With none focused it
    // opens at the Project level (`SettingsAtFocus.test.tsx`).
    const core = await aWindow(SHAPE, SETTINGS);
    await core.say("settings-asked");
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(levelShown()).toBe("workspace");

    await core.say("settings-asked");
    await settled(core.asked);
    expect(cover()).toBeNull();
    expect(screen.getByTestId("pane").isConnected).toBe(true);
  }, 60_000);

  it("a way in at a workspace opens at its level", async () => {
    const core = await aWindow(SHAPE, SETTINGS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w1" }));
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(levelShown()).toBe("workspace");
  }, 60_000);
});

describe("the entry gate", () => {
  it("⌘, is ignored while a dialog is up", async () => {
    const core = await aWindow(SHAPE, SETTINGS);
    await palette("Extensions…");
    await screen.findByRole("dialog", { name: /Extensions/ });
    await settled(core.asked);

    await core.say("settings-asked");
    await settled(core.asked);

    expect(cover()).toBeNull();
    expect(screen.getByRole("dialog", { name: /Extensions/ })).toBeInTheDocument();
    // Ignored, not kept for later: closing the dialog shows nothing.
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: /Extensions/ })).toBeNull());
    await settled(core.asked);
    expect(cover()).toBeNull();
    expect(screen.queryByRole("region", { name: "Settings" })).toBeNull();
  }, 60_000);

  it("a settings link pressed inside a dialog closes it, then shows Settings, the work kept", async () => {
    const core = await aWindow(SHAPE, SETTINGS);
    const pane = screen.getByTestId("pane");
    await palette("Extensions…");
    const dialog = await screen.findByRole("dialog", { name: /Extensions/ });
    await settled(core.asked);
    // The press is in the dialog: the keyboard is there.
    act(() => within(dialog).getAllByRole("button")[0]?.focus());

    act(() => showSettingsLink({ group: "you.text" }));
    await settled(core.asked);

    await waitFor(() => expect(cover()).not.toBeNull());
    expect(screen.queryByRole("dialog", { name: /Extensions/ })).toBeNull();
    await done(core.asked);
    expect(screen.getByTestId("pane")).toBe(pane);
    expect(terminals.stopped).toBe(0);
  }, 60_000);

  it("a dialog pressed in closes even when the field with the keyboard takes Esc itself", async () => {
    const core = await aWindow(SHAPE, SETTINGS);
    await palette("Extensions…");
    const dialog = await screen.findByRole("dialog", { name: /Extensions/ });
    await settled(core.asked);
    // A field that answers Esc itself (a filter with text in it, an open combobox).
    const field = within(dialog).getAllByRole("button")[0];
    field.addEventListener("keydown", (event) => {
      if (event.key === "Escape") event.preventDefault();
    });
    act(() => field.focus());

    act(() => showSettingsLink({ group: "you.text" }));
    await settled(core.asked);

    await waitFor(() => expect(cover()).not.toBeNull());
    expect(screen.queryByRole("dialog", { name: /Extensions/ })).toBeNull();
  }, 60_000);

  it("with the workspace popover open, ⌘, closes it and shows Settings, the work kept", async () => {
    const core = await aWindow(SHAPE, SETTINGS);
    const pane = screen.getByTestId("pane");
    await userEvent.click(screen.getByRole("button", { name: "All workspaces" }));
    await screen.findByRole("dialog", { name: "Switch workspace" });

    await core.say("settings-asked");
    await settled(core.asked);

    await waitFor(() => expect(cover()).not.toBeNull());
    expect(screen.queryByRole("dialog", { name: "Switch workspace" })).toBeNull();
    await done(core.asked);
    expect(screen.getByTestId("pane")).toBe(pane);
    expect(terminals.stopped).toBe(0);
  }, 60_000);
});

describe("the entry gate's wait", () => {
  /** The Extensions dialog, up with the keyboard outside it: something drawn over the window
   *  that the way in was not pressed in. */
  async function extensionsUpUnpressed(asked: Parameters<typeof settled>[0]) {
    await palette("Extensions…");
    const dialog = await screen.findByRole("dialog", { name: /Extensions/ });
    await settled(asked);
    act(() => {
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    });
    return dialog;
  }

  it("waits while something is drawn over the window, and shows Settings once it is gone", async () => {
    const core = await aWindow(SHAPE, SETTINGS);
    await extensionsUpUnpressed(core.asked);

    act(() => showSettingsLink({ group: "you.text" }));
    await settled(core.asked);
    expect(cover()).toBeNull();

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: /Extensions/ })).toBeNull());
    await waitFor(() => expect(cover()).not.toBeNull());
  }, 60_000);

  it("drops a way in that waited longer than its patience", async () => {
    const core = await aWindow(SHAPE, SETTINGS);
    await extensionsUpUnpressed(core.asked);
    const real = Date.now;
    const start = real();
    let late = 0;
    const clock = vi.spyOn(Date, "now").mockImplementation(() => start + late);
    try {
      act(() => showSettingsLink({ group: "you.text" }));
      await settled(core.asked);
      late = 3_000;
      await act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 100));
      });

      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("dialog", { name: /Extensions/ })).toBeNull());
      await act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 100));
      });
      expect(cover()).toBeNull();
    } finally {
      clock.mockRestore();
    }
  }, 60_000);

  it("is let go by Done: Settings left while a way in waits does not come back", async () => {
    const core = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    // The rail's menu is up over the window: a way in waits for it.
    fireEvent.contextMenu(projectTab(1));
    await screen.findByRole("menu");

    act(() => showSettingsLink({ group: "you.text" }));
    await settled(core.asked);
    fireEvent.click(within(covering()).getByRole("button", { name: "Done" }));
    await settled(core.asked);
    expect(cover()).toBeNull();

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 100));
    });
    expect(cover()).toBeNull();
  }, 60_000);

  it("shows nothing for a project closed while it waited", async () => {
    const core = await aWindow(SHAPE, SETTINGS);
    // The close's own question is up, the keyboard outside it.
    await palette(`Close project ${nameOf(1)}`);
    const asking = await screen.findByRole("alertdialog", { name: /^Close project/ });
    await settled(core.asked);
    act(() => {
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    });

    act(() => showSettings({ level: "project", plane: rootOf(1) }));
    await settled(core.asked);
    expect(cover()).toBeNull();

    fireEvent.click(within(asking).getByRole("button", { name: /^Close and end/ }));
    await settled(core.asked);
    await waitFor(() => expect(asking.isConnected).toBe(false));
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 100));
    });

    expect(cover()).toBeNull();
    expect(projectInFront()).toBe(nameOf(0));
  }, 60_000);
});

describe("the rail while Settings shows", () => {
  it("changes the project and keeps the level", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));

    fireEvent.click(projectTab(1));
    await settled(asked);

    expect(projectInFront()).toBe(nameOf(1));
    expect(levelShown()).toBe("project");
    expect(
      asked.filter((one) => one.cmd === "project_settings" && one.plane === rootOf(1)).length,
    ).toBeGreaterThan(0);
  }, 60_000);

  it("five retargets evict no kept view", async () => {
    const { asked } = await aWindow({ projects: 6, chats: 1, workspaces: 1 }, SETTINGS);
    const pane = screen.getByTestId("pane");
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    for (const n of [1, 2, 3, 4, 5]) {
      fireEvent.click(projectTab(n));
      await settled(asked);
    }
    fireEvent.click(projectTab(0));
    await settled(asked);
    await done(asked);

    expect(screen.getByTestId("pane")).toBe(pane);
    expect(terminals.stopped).toBe(0);
  }, 60_000);

  it("at You keeps the scroll and the filter's typed text", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Your settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("you"));
    const filter = within(covering()).getByRole("searchbox", { name: "Search settings" });
    await userEvent.type(filter, "text");
    const page = covering().querySelector(".ui-settings-body");
    if (!(page instanceof HTMLElement)) throw new Error("no scrolling page");
    page.scrollTop = 120;

    fireEvent.click(projectTab(1));
    await settled(asked);

    expect(levelShown()).toBe("you");
    expect(within(covering()).getByRole("searchbox", { name: "Search settings" })).toBe(filter);
    expect(filter).toHaveValue("text");
    // The same page, so where it was scrolled to is kept.
    expect(covering().querySelector(".ui-settings-body")).toBe(page);
    expect(page.scrollTop).toBe(120);
  }, 60_000);

  it("leaving lands on the last target, and the visits leave the recent order alone", async () => {
    const { asked } = await aWindow({ projects: 3, chats: 1, workspaces: 1 }, SETTINGS);
    // Recent order before: project-1, then project-0 in front.
    fireEvent.click(projectTab(1));
    await settled(asked);
    fireEvent.click(projectTab(0));
    await settled(asked);

    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    fireEvent.click(projectTab(2));
    await settled(asked);
    fireEvent.click(projectTab(0));
    await settled(asked);
    await done(asked);
    expect(projectInFront()).toBe(nameOf(0));

    // The switcher lists the projects in the recent order: the one before is project-1, not
    // project-2, which only Settings visited.
    await userEvent.keyboard("{F2}");
    const found = await screen.findByRole("dialog", { name: "Command palette" });
    await userEvent.keyboard("project-");
    const rows = within(found)
      .getAllByRole("option")
      .map((one) => one.textContent ?? "")
      .filter((one) => one.includes(nameOf(1)) || one.includes(nameOf(2)));
    expect(rows[0]).toContain(nameOf(1));
  }, 60_000);
});

describe("a link into Settings", () => {
  it("scrolls its group into view and focuses the linked control", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    const scrolled = vi.fn();
    const real = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = scrolled;
    try {
      act(() => showSettingsLink({ group: "you.editor", setting: "you.editor.yours" }));
      await settled(asked);
      await waitFor(() => expect(cover()).not.toBeNull());
      const row = await waitFor(() => {
        const found = covering().querySelector('[data-setting="you.editor.yours"]');
        if (found === null) throw new Error("no row yet");
        return found;
      });
      await waitFor(() => expect(row.contains(document.activeElement)).toBe(true));
      expect(scrolled).toHaveBeenCalled();
    } finally {
      Element.prototype.scrollIntoView = real;
    }
  }, 60_000);
});

describe("focus on entry", () => {
  it("is on Settings' heading after a way in that names no setting", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    const heading = within(covering()).getByRole("heading", { name: "Settings", level: 2 });
    await waitFor(() => expect(document.activeElement).toBe(heading));
  }, 60_000);

  it("is on the group's heading, never the control, for a link to a setting that widens reach", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    act(() =>
      showSettingsLink(
        { group: "project.sandbox.yours", setting: "project.sandbox.yours.local.sandbox.level" },
        rootOf(0),
      ),
    );
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    const heading = await within(covering()).findByRole("heading", { name: "Your level" });
    await waitFor(() => expect(document.activeElement).toBe(heading));
    const row = covering().querySelector(
      '[data-setting="project.sandbox.yours.local.sandbox.level"]',
    );
    expect(row?.contains(document.activeElement)).toBe(false);
  }, 60_000);
});

describe("Settings as a region", () => {
  it("is a labelled region, not a focus trap: Shift+Tab from its first control leaves it", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(covering().tagName).toBe("SECTION");
    expect(covering()).toHaveAccessibleName("Settings");

    // Its first control is the first that Tab reaches in its head: the Workspace select at
    // Workspace (#10110), else Done. Its heading is focused by a script alone.
    const first = covering().querySelector<HTMLElement>(
      'button:not([tabindex="-1"]), input:not([tabindex="-1"]), [tabindex="0"]',
    );
    expect(first).not.toBeNull();
    act(() => first?.focus());
    await userEvent.tab({ shift: true });

    expect(document.activeElement).not.toBe(document.body);
    expect(covering().contains(document.activeElement)).toBe(false);
  }, 60_000);
});

describe("focus on leaving", () => {
  /** The element of the front project's focused pane that has the keyboard, if any. */
  const inTheFocusedPane = () =>
    document
      .querySelector(".pane-frame[data-focused], .pane.focused")
      ?.contains(document.activeElement) === true;

  it("goes back to the control that opened Settings, still in the project in front", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    const pane = screen.getByTestId("pane");
    act(() => pane.focus());
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await userEvent.keyboard("{Escape}");
    await settled(asked);

    await waitFor(() => expect(document.activeElement).toBe(pane));
  }, 60_000);

  it("goes to the front project's usual focus once the project in front changed", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    act(() => screen.getByTestId("pane").focus());
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    fireEvent.click(projectTab(1));
    await settled(asked);

    await done(asked);

    expect(projectInFront()).toBe(nameOf(1));
    await waitFor(() => expect(inTheFocusedPane()).toBe(true));
  }, 60_000);

  it("goes to the front project's usual focus when the control that opened it has gone", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    const opener = document.createElement("button");
    opener.textContent = "Opener";
    screen.getByTestId("pane").after(opener);
    act(() => opener.focus());
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    opener.remove();

    await done(asked);

    await waitFor(() => expect(inTheFocusedPane()).toBe(true));
  }, 60_000);

  it("never lands on what only a script may focus, in a pane with nothing else to focus", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    const pane = document.querySelector<HTMLElement>(".pane-frame[data-focused], .pane.focused");
    if (pane === null) throw new Error("no focused pane");
    // Only a script may focus what is left in the pane: its controls are out of reach.
    for (const one of pane.querySelectorAll<HTMLElement>("button, [tabindex]")) {
      if (one.getAttribute("tabindex") !== "-1") one.setAttribute("tabindex", "-1");
      if (one instanceof HTMLButtonElement)
        one.replaceWith(Object.assign(document.createElement("span"), { tabIndex: -1 }));
    }
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await done(asked);

    expect(pane.contains(document.activeElement)).toBe(false);
  }, 60_000);
});

describe("focus mode", () => {
  it("is suspended while Settings shows, and back after", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    // Focus mode is the window's mark, which takes the rail out of the flow (`App.css`).
    const focused = () => document.querySelector(".window")?.hasAttribute("data-focus-mode");
    const key = {
      key: "Enter",
      code: "Enter",
      shiftKey: true,
      metaKey: onAMac(),
      ctrlKey: !onAMac(),
    };
    fireEvent.keyDown(window, key);
    await settled(asked);
    await waitFor(() => expect(focused()).toBe(true));

    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(focused()).toBe(false);

    await done(asked);
    expect(focused()).toBe(true);
  }, 60_000);
});

describe("the Esc ladder", () => {
  it("closes Settings when nothing is open over it", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    await waitFor(() => expect(covering().contains(document.activeElement)).toBe(true));

    await userEvent.keyboard("{Escape}");
    await settled(asked);

    expect(cover()).toBeNull();
  }, 60_000);

  it("goes down its rungs in order: a dialog, the raw editor, the filter, then Settings", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));
    const filter = within(covering()).getByRole("searchbox", { name: "Search settings" });
    await userEvent.type(filter, "zzz");
    const file = () =>
      within(within(covering()).getByRole("navigation", { name: "Edit as TOML" })).getByRole(
        "button",
        { name: "charter.toml" },
      );
    await userEvent.click(file());
    const editor = await within(covering()).findByRole("textbox", {
      name: "charter.toml, as TOML",
    });
    act(() => editor.focus());
    await userEvent.keyboard("{F2}");
    const found = await screen.findByRole("dialog", { name: "Command palette" });

    // An open dialog first.
    await userEvent.keyboard("{Escape}");
    await settled(asked);
    expect(found.isConnected).toBe(false);
    expect(editor.isConnected).toBe(true);
    act(() => editor.focus());

    // Then the raw editor is left, the keyboard on its file's link.
    await userEvent.keyboard("{Escape}");
    await settled(asked);
    expect(within(covering()).queryByRole("textbox", { name: "charter.toml, as TOML" })).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(file()));
    expect(filter).toHaveValue("zzz");

    // Then the filter is cleared, wherever the keyboard is in Settings.
    await userEvent.keyboard("{Escape}");
    await settled(asked);
    expect(cover()).not.toBeNull();
    expect(filter).toHaveValue("");

    // Only then is Settings closed.
    await userEvent.keyboard("{Escape}");
    await settled(asked);
    expect(cover()).toBeNull();
  }, 60_000);

  it("puts the raw editor away with its draft kept, to be found again on re-opening", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));
    const file = () =>
      within(within(covering()).getByRole("navigation", { name: "Edit as TOML" })).getByRole(
        "button",
        { name: "charter.toml" },
      );
    const editor = () =>
      within(covering()).findByRole("textbox", { name: "charter.toml, as TOML" });
    await userEvent.click(file());
    await userEvent.type(await editor(), "# a draft not yet saved");
    expect(await editor()).toHaveTextContent("# a draft not yet saved");

    await userEvent.keyboard("{Escape}");
    await settled(asked);
    expect(within(covering()).queryByRole("textbox", { name: "charter.toml, as TOML" })).toBeNull();
    expect(cover()).not.toBeNull();

    await userEvent.click(file());
    expect(await editor()).toHaveTextContent("# a draft not yet saved");
  }, 60_000);

  it("closes a select's open list first, as its own rung", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    act(() => showSettingsLink({ group: "project.harness" }, rootOf(0)));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    const select = await waitFor(() => {
      const found = allSelects(covering())[0];
      if (found === undefined) throw new Error("no select yet");
      return found;
    });
    act(() => select.focus());
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("listbox");

    await userEvent.keyboard("{Escape}");
    await settled(asked);
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(cover()).not.toBeNull();

    await userEvent.keyboard("{Escape}");
    await settled(asked);
    expect(cover()).toBeNull();
  }, 60_000);

  it("leaves the filter alone for an editor that is not the raw one", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    const filter = within(covering()).getByRole("searchbox", { name: "Search settings" });
    await userEvent.type(filter, "zzz");
    // Another editor's holder, as `LightEditor` marks it, drawn in a group.
    const editor = document.createElement("div");
    editor.setAttribute("data-editor", "");
    editor.tabIndex = 0;
    covering().querySelector(".view-body")?.append(editor);
    act(() => editor.focus());

    await userEvent.keyboard("{Escape}");
    await settled(asked);

    expect(cover()).not.toBeNull();
    expect(filter).toHaveValue("zzz");
    editor.remove();
  }, 60_000);

  it("clears a field holding text not yet added before it closes Settings", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));
    await userEvent.click(
      within(within(covering()).getByRole("navigation", { name: "Groups" })).getByRole("button", {
        name: "Sandbox",
      }),
    );
    await userEvent.click(await within(covering()).findByRole("button", { name: "Add host" }));
    const form = within(covering()).getByRole("form", { name: "New host" });
    await userEvent.type(within(form).getByLabelText("Host"), "x.example");

    await userEvent.keyboard("{Escape}");
    await settled(asked);
    expect(cover()).not.toBeNull();
    expect(within(covering()).queryByRole("form", { name: "New host" })).toBeNull();

    await userEvent.keyboard("{Escape}");
    await settled(asked);
    expect(cover()).toBeNull();
  }, 60_000);

  it("never fires inside an inline terminal", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    // xterm's element, as the inline sign-in draws it in a group.
    const terminal = document.createElement("div");
    terminal.className = "xterm";
    terminal.tabIndex = 0;
    covering().querySelector(".view-body")?.append(terminal);
    act(() => terminal.focus());

    await userEvent.keyboard("{Escape}");
    await settled(asked);

    expect(cover()).not.toBeNull();
    terminal.remove();
  }, 60_000);

  it("never fires while a character is being composed", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(covering().contains(document.activeElement)).toBe(true));

    fireEvent.keyDown(document.activeElement ?? covering(), {
      key: "Escape",
      code: "Escape",
      isComposing: true,
    });
    await settled(asked);

    expect(cover()).not.toBeNull();
  }, 60_000);

  it("held down, closes Settings and sends the work nothing until it is let go", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    const pane = screen.getByTestId("pane");
    act(() => pane.focus());
    const heard: boolean[] = [];
    pane.addEventListener("keydown", (event) => {
      if (event.key === "Escape") heard.push(event.repeat);
    });
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(covering().contains(document.activeElement)).toBe(true));

    fireEvent.keyDown(document.activeElement ?? covering(), { key: "Escape", code: "Escape" });
    await settled(asked);
    expect(cover()).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(pane));
    // The key's repeats land where the keyboard went back to: the terminal hears none.
    fireEvent.keyDown(pane, { key: "Escape", code: "Escape", repeat: true });
    fireEvent.keyDown(pane, { key: "Escape", code: "Escape", repeat: true });
    expect(heard).toEqual([]);

    // Let go, the next Esc is the terminal's again.
    fireEvent.keyUp(pane, { key: "Escape", code: "Escape" });
    fireEvent.keyDown(pane, { key: "Escape", code: "Escape" });
    expect(heard).toEqual([false]);
  }, 60_000);

  it("held down over a dialog over Settings, closes only the dialog", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    await userEvent.keyboard("{F2}");
    const found = await screen.findByRole("dialog", { name: "Command palette" });

    fireEvent.keyDown(document.activeElement ?? found, { key: "Escape", code: "Escape" });
    await settled(asked);
    expect(found.isConnected).toBe(false);
    for (let n = 0; n < 3; n += 1)
      fireEvent.keyDown(document.activeElement ?? document.body, {
        key: "Escape",
        code: "Escape",
        repeat: true,
      });
    await settled(asked);

    expect(cover()).not.toBeNull();
  }, 60_000);
});

describe("a second ⌘,", () => {
  it("is ignored while a dialog is up over Settings", async () => {
    const core = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    await userEvent.keyboard("{F2}");
    await screen.findByRole("dialog", { name: "Command palette" });

    await core.say("settings-asked");
    await settled(core.asked);

    expect(cover()).not.toBeNull();
    expect(screen.getByRole("dialog", { name: "Command palette" })).toBeInTheDocument();
  }, 60_000);
});

describe("an ask that leaves Settings", () => {
  /** One vault in every project, so the catalogue offers Open vault…. */
  const WITH_A_VAULT: Answers = {
    ...SETTINGS,
    vault_list: () => [
      { name: "team", provider: "local", count: 1, health: "ok", reads_on_open: false },
    ],
  };

  it("closes Settings, then opens what it asked once the project has settled", async () => {
    const { asked } = await aWindow(SHAPE, WITH_A_VAULT);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));

    await userEvent.click(within(covering()).getByRole("button", { name: "Open vault…" }));
    await settled(asked);

    expect(cover()).toBeNull();
    expect(await screen.findByRole("dialog", { name: "Open vault" })).toBeInTheDocument();
  }, 60_000);

  it("is dropped by a further retarget", async () => {
    const { asked } = await aWindow(SHAPE, WITH_A_VAULT);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));

    const link = within(covering()).getByRole("button", { name: "Open vault…" });
    act(() => {
      fireEvent.click(link);
      fireEvent.click(projectTab(1));
    });
    await settled(asked);
    expect(cover()).toBeNull();
    expect(projectInFront()).toBe(nameOf(1));

    fireEvent.click(projectTab(0));
    await settled(asked);
    await new Promise((done) => setTimeout(done, 200));
    expect(screen.queryByRole("dialog", { name: "Open vault" })).toBeNull();
  }, 60_000);

  it("is dropped when Settings shows again before it runs", async () => {
    const { asked } = await aWindow(SHAPE, WITH_A_VAULT);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));

    // ⌘, while the ask waits: Settings shows again, and the ask is let go.
    const link = within(covering()).getByRole("button", { name: "Open vault…" });
    act(() => {
      fireEvent.click(link);
      showSettings({ level: "project", plane: rootOf(0) });
    });
    await settled(asked);
    expect(cover()).not.toBeNull();
    expect(screen.queryByRole("dialog", { name: "Open vault" })).toBeNull();

    // Not kept for later: leaving Settings again opens nothing.
    await done(asked);
    await new Promise((later) => setTimeout(later, 200));
    expect(screen.queryByRole("dialog", { name: "Open vault" })).toBeNull();
  }, 60_000);

  describe("a row its project offers late", () => {
    /** The projects' vaults, answered only once the test says: until then, no Open vault…. */
    const late = () => {
      let release: () => void = () => undefined;
      const answered = new Promise<unknown>((answer) => {
        release = () =>
          answer([
            { name: "team", provider: "local", count: 1, health: "ok", reads_on_open: false },
          ]);
      });
      return { release, answers: { ...SETTINGS, vault_list: () => answered } satisfies Answers };
    };

    afterEach(() => void vi.useRealTimers());

    it("is waited for, and runs once its project offers it", async () => {
      const { release, answers } = late();
      const { asked } = await aWindow(SHAPE, answers);
      await palette("Project settings…");
      await settled(asked);
      await waitFor(() => expect(cover()).not.toBeNull());
      const go = vi.fn();

      act(() => leaveSettingsFor({ plane: rootOf(0), row: PICK_VAULT, go }));
      await settled(asked);
      expect(cover()).toBeNull();
      expect(go).not.toHaveBeenCalled();

      await act(async () => release());
      await settled(asked);
      await waitFor(() => expect(go).toHaveBeenCalledTimes(1));
    }, 60_000);

    it("is dropped once it has waited longer than its patience", async () => {
      const { release, answers } = late();
      const { asked } = await aWindow(SHAPE, answers);
      await palette("Project settings…");
      await settled(asked);
      await waitFor(() => expect(cover()).not.toBeNull());
      const go = vi.fn();
      vi.useFakeTimers({ shouldAdvanceTime: true });

      act(() => leaveSettingsFor({ plane: rootOf(0), row: PICK_VAULT, go }));
      await settled(asked);
      expect(cover()).toBeNull();
      act(() => void vi.advanceTimersByTime(LEAVING_PATIENCE));

      // Offered only now: too late, the ask was let go.
      await act(async () => release());
      await settled(asked);
      await new Promise((later) => setTimeout(later, 200));
      expect(go).not.toHaveBeenCalled();
    }, 60_000);
  });
});

describe("a read-only project", () => {
  const readOnly = (mendable: boolean): Answers => ({
    ...SETTINGS,
    project_read_only: () => ({
      sentence: "This project needs purlis 99 to change its settings.",
      feature: null,
      since: null,
      mendable,
    }),
  });

  /** Project settings, read-only, with the shared file's Edit as TOML pressed. */
  async function theManifestsText(mendable: boolean) {
    const { asked } = await aWindow(SHAPE, readOnly(mendable));
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));
    // Its controls are off, with the project's sentence.
    await waitFor(() =>
      expect(within(covering()).getAllByText("Read-only").length).toBeGreaterThan(0),
    );
    expect(
      within(covering()).getAllByText("This project needs purlis 99 to change its settings.")
        .length,
    ).toBeGreaterThan(0);
    await userEvent.click(
      within(covering()).getAllByRole("button", { name: "Edit as TOML" })[0] as HTMLElement,
    );
    await settled(asked);
  }

  it("shows its settings read-only, with Edit as TOML the way to mend its manifest", async () => {
    await theManifestsText(true);

    expect(within(covering()).queryByText("Read-only")).toBeNull();
  }, 60_000);

  it("keeps Edit as TOML off where the manifest is not what makes it read-only", async () => {
    await theManifestsText(false);

    expect(within(covering()).getAllByText("Read-only").length).toBeGreaterThan(0);
  }, 60_000);
});

describe("the needs-you hand and ⇧⌘I", () => {
  /** Five chats a project, so one waits on the person and the hand shows. */
  const WAITING = { projects: 2, chats: 5, workspaces: 2 };

  it("the hand closes Settings and opens the Asks", async () => {
    const { asked } = await aWindow(WAITING, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    fireEvent.click(await screen.findByTestId("needs-you-button"));
    await settled(asked);

    expect(cover()).toBeNull();
    const asks = await screen.findByRole("tabpanel", { name: "Asks" });
    // The keyboard follows the hand to the Asks, never back to the work it left (#10000).
    await waitFor(() => expect(asks.contains(document.activeElement)).toBe(true));
  }, 60_000);

  it("the hand's count changing while Settings shows is said aloud", async () => {
    let waiting = 1;
    const ask = (session: number) => ({
      session,
      ask: `question:${session}`,
      says: "Waiting on your reply",
      options: [],
      source: "question",
      chain: [`steward ${session}`],
      answer: { via: "in-its-pane" },
    });
    const core = await aWindow(WAITING, {
      ...SETTINGS,
      asks_waiting: (given) => ({
        plane: given.plane,
        asks: given.plane === rootOf(0) ? [5, 4, 3].slice(0, waiting).map(ask) : [],
      }),
    });
    await palette("Settings…");
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    const said = handNews();
    // No name of its own, so a screen reader reads the count rather than a label.
    expect(said).toHaveAccessibleName("");
    expect(said).toHaveTextContent("");

    waiting = 2;
    await core.say(ASKS_CHANGED, { plane: rootOf(0) });

    await waitFor(() => expect(said).toHaveTextContent("2 things wait on you"));
  }, 60_000);

  it("a retarget says nothing, and clears what was said for the project before", async () => {
    let waiting = 1;
    const ask = (session: number) => ({
      session,
      ask: `question:${session}`,
      says: "Waiting on your reply",
      options: [],
      source: "question",
      chain: [`steward ${session}`],
      answer: { via: "in-its-pane" },
    });
    const core = await aWindow(WAITING, {
      ...SETTINGS,
      asks_waiting: (given) => ({
        plane: given.plane,
        asks: given.plane === rootOf(0) ? [5, 4, 3].slice(0, waiting).map(ask) : [],
      }),
    });
    await palette("Settings…");
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    waiting = 2;
    await core.say(ASKS_CHANGED, { plane: rootOf(0) });
    await waitFor(() => expect(handNews()).toHaveTextContent("2 things wait on you"));

    fireEvent.click(projectTab(1));
    await settled(core.asked);
    expect(projectInFront()).toBe(nameOf(1));
    expect(handNews()).toHaveTextContent("");
    fireEvent.click(projectTab(0));
    await settled(core.asked);
    expect(projectInFront()).toBe(nameOf(0));
    expect(handNews()).toHaveTextContent("");

    // A later change is said again, even in words said before the retarget.
    waiting = 3;
    await core.say(ASKS_CHANGED, { plane: rootOf(0) });
    await waitFor(() => expect(handNews()).toHaveTextContent("3 things wait on you"));
    waiting = 2;
    await core.say(ASKS_CHANGED, { plane: rootOf(0) });
    await waitFor(() => expect(handNews()).toHaveTextContent("2 things wait on you"));
  }, 60_000);

  it("⇧⌘I closes Settings and opens the Asks", async () => {
    const { asked } = await aWindow(WAITING, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    const mac = onAMac();
    fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "I",
      code: "KeyI",
      shiftKey: true,
      metaKey: mac,
      ctrlKey: !mac,
    });
    await settled(asked);

    expect(cover()).toBeNull();
    expect(await screen.findByRole("tabpanel", { name: "Asks" })).toBeInTheDocument();
  }, 60_000);
});

describe("the title bar's save button", () => {
  /** One file unsaved in every project. */
  const UNSAVED: Answers = {
    ...SETTINGS,
    plane_saving: () => ({
      stage: "changed",
      changed: ["a.md"],
      ahead: 0,
      pr: null,
      request: "pull request",
      blocked: null,
      branch: "main",
      pushes: true,
      behind: 0,
      pushFailed: null,
      live: [],
      conflicts: [],
      conflictKeys: {},
      notice: null,
      mode: "push",
      modeFrom: "charter.toml",
      journal: [],
    }),
  };

  it("stays visible, and closes Settings, then opens Saving", async () => {
    const { asked } = await aWindow(SHAPE, UNSAVED);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    const bar = screen.getByTestId("title-bar");
    await userEvent.click(await within(bar).findByRole("button", { name: "Save the project" }));
    await settled(asked);

    expect(cover()).toBeNull();
    expect(await screen.findByTestId("saving-view")).toBeInTheDocument();
    expect(asked.some((one) => one.cmd === "save_plane")).toBe(false);
  }, 60_000);
});

describe("what acts in place while Settings shows", () => {
  it("About opens over Settings, which stays", async () => {
    const { asked } = await aWindow(SHAPE, {
      ...SETTINGS,
      about_charter: () => ({
        version: "0.1.0",
        build: { kind: "release" },
        profile: "release",
        notes: { version: "0.1.0", date: "2026-09-23", markdown: "### Added" },
      }),
    });
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await userEvent.click(screen.getByTestId("title-about"));

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("heading", { name: "About purlis" })).toBeInTheDocument();
    // Under a modal dialog the cover is hidden from the reader's tree, but it is there.
    expect(document.querySelector("[data-settings-cover]")).not.toBeNull();
  }, 60_000);

  it("closing the project Settings shows moves Settings to the next project in front", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));

    fireEvent.contextMenu(projectTab(0));
    await userEvent.click(await screen.findByRole("menuitem", { name: /^Close/ }));
    const ending = screen.queryByRole("button", { name: /^Close and end/ });
    if (ending !== null) await userEvent.click(ending);
    await settled(asked);

    await waitFor(() => expect(projectInFront()).toBe(nameOf(1)));
    expect(cover()).not.toBeNull();
    expect(levelShown()).toBe("project");
  }, 60_000);
});

describe("what else acts in place while Settings shows", () => {
  it("the kill switch stops every chat, and Settings stays", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await userEvent.click(screen.getByTestId("title-kill-switch"));
    await settled(asked);

    expect(asked.some((one) => one.cmd === "stop_every_agent")).toBe(true);
    expect(document.querySelector("[data-settings-cover]")).not.toBeNull();
  }, 60_000);

  it("the update item opens its dialog over Settings, which stays", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await userEvent.click(screen.getByTestId("status-update"));

    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(document.querySelector("[data-settings-cover]")).not.toBeNull();
  }, 60_000);

  it("moving the project Settings shows to a new window acts in place", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));

    fireEvent.contextMenu(projectTab(0));
    await userEvent.click(await screen.findByRole("menuitem", { name: /^Move to a new window/ }));
    await settled(asked);

    expect(asked.some((one) => one.cmd === "move_projects")).toBe(true);
  }, 60_000);
});

describe("an action's result", () => {
  it("shows in Settings' head", async () => {
    const { asked } = await aWindow(SHAPE, {
      ...SETTINGS,
      move_projects: () => {
        throw new Error("No window could be made for it.");
      },
    });
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));

    // Moving a project acts in place under Settings; its refusal is said in Settings' head.
    fireEvent.contextMenu(projectTab(0));
    await userEvent.click(await screen.findByRole("menuitem", { name: /^Move to a new window/ }));
    await settled(asked);

    const head = covering().querySelector("header") as HTMLElement;
    expect(await within(head).findByText(/No window could be made for it/)).toBeInTheDocument();
  }, 60_000);
});

describe("the covered project's own dialogs", () => {
  /**
   * **A dialog the covered project asks for itself is not drawn over Settings** (spec #9987
   * story 23): nothing from the hidden work interrupts. The ask here is the Saving view's way out
   * of a blocked save, a chat to resolve it, which opens the project's start-a-chat picker: the
   * project's own, never a title-bar row (those close Settings first, story 50). Nothing of it
   * is drawn while Settings shows: it is the work's, under the cover.
   */
  it("does nothing while Settings shows", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    act(() => askWayOut(rootOf(0), "chat"));
    await settled(asked);

    expect(screen.queryAllByRole("dialog")).toEqual([]);
    expect(cover()).not.toBeNull();
  }, 60_000);
});

describe("a title-bar or rail row that is not a retarget", () => {
  it("the popover's New workspace… closes Settings, then asks for the workspace", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(levelShown()).toBe("project"));

    await userEvent.click(screen.getByRole("button", { name: "All workspaces" }));
    const popover = await screen.findByRole("dialog", { name: "Switch workspace" });
    await userEvent.click(within(popover).getByText("New workspace…"));
    await settled(asked);

    expect(cover()).toBeNull();
    expect(await screen.findByRole("dialog", { name: /New workspace/ })).toBeInTheDocument();
  }, 60_000);

  it("the rail's + closes Settings and shows the Welcome", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    // The Welcome, as a window with projects open draws it: "Add another project".
    const welcome = () => screen.queryByRole("heading", { level: 1, name: "Add another project" });
    expect(welcome()).toBeNull();

    await userEvent.click(within(stripNamed("Projects")).getByRole("button", { name: /open/i }));
    await settled(asked);

    expect(cover()).toBeNull();
    await waitFor(() => expect(welcome()).toBeInTheDocument());
  }, 60_000);
});

describe("the title bar's chips", () => {
  it("are dimmed while Settings shows at the Project level, and back after", async () => {
    // At the Workspace level they set the Workspace select, and are not dimmed
    // (`SettingsTargeting.window.test.tsx`).
    const { asked } = await aWindow(SHAPE, SETTINGS);
    const dimmed = () =>
      screen.getByTestId("title-bar").querySelectorAll('[data-part="slot"][data-dimmed]').length;
    expect(dimmed()).toBe(0);

    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(dimmed()).toBeGreaterThan(0);

    await done(asked);
    expect(dimmed()).toBe(0);
  }, 60_000);
});

describe("a clicked notification", () => {
  afterEach(() => void vi.restoreAllMocks());

  it("closes Settings, then lands in its project", async () => {
    const core = await aWindow(SHAPE, SETTINGS);
    await palette("Settings…");
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    // The window is behind another app when the notification is clicked.
    vi.spyOn(document, "hasFocus").mockReturnValue(false);
    await core.say("asks-notified", { plane: rootOf(1), session: 1, update: "task-1" });
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    await settled(core.asked);

    await waitFor(() => expect(cover()).toBeNull());
    expect(projectInFront()).toBe(nameOf(1));
    // And it lands where the notification points: Updates, for a task's update.
    expect(await screen.findByRole("tabpanel", { name: "Updates" })).toBeInTheDocument();
  }, 60_000);
});

describe("the window's own lines", () => {
  it("stand outside the cover while Settings covers the Inbox that lists them", async () => {
    const { asked } = await aWindow(SHAPE, {
      ...SETTINGS,
      first_frame: () => ({ said: "purlis took 9 s to start.", relaunch: null }),
    });
    await userEvent.click(await screen.findByRole("button", { name: /^Notices/ }));
    const slow = () => document.querySelector('[data-cause="slow-start"]');
    await waitFor(() => expect(slow()?.closest(".inbox-window-lines")).toBeTruthy());

    await palette("Settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    // Under the title bar, where the cover leaves them in sight (D-LB-1's band).
    await waitFor(() => expect(slow()?.closest('[data-at="band"]')).toBeTruthy());
    expect(slow()?.isConnected).toBe(true);
    expect(cover()?.contains(slow())).toBe(false);
  }, 60_000);
});
