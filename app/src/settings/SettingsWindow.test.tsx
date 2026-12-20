// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import App from "../App";
import type { ViewTab } from "../bindings";
import { forgetThisLaunch } from "../regions";
import { GLOBAL } from "../windowprefs";
import { onAMac } from "../tabKeys";
import { stripNamed } from "../test-strips";

/**
 * **Reaching Settings from the window** (SE-16, #1166; shown over the window since #10011): the
 * palette, the app menu's Settings… (`⌘,`, which the core says with an event), and with no
 * project open. Each shows Settings over the window, never as a tab, at the focused level
 * (SE-23): `SettingsAtFocus.test.tsx` has the ladder, `SettingsCover.window.test.tsx` the cover
 * itself. What Settings shows is `SettingsTab.test.tsx`'s. "Preferences" is gone from all of
 * them, and a tab of Settings an older launch left open does not come back.
 */

vi.mock("../SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

const PLANE = "/home/dev/plane";

/** An empty settings file, as `project_settings` answers it. */
const FILE = (which: "shared" | "local") => ({
  which,
  file: which === "shared" ? "charter.toml" : "charter.local.toml",
  exists: which === "shared",
  text: "",
  refusals: [],
  parsed: true,
  fields: [],
});

beforeEach(() => {
  forgetThisLaunch();
  (globalThis as Record<string, unknown>)[GLOBAL] = {
    layout: { path: "/home/op/.config/charter/layout.json", found: false, document: null },
    theme: { path: "", found: false, document: null, trouble: null },
  };
});
afterEach(() => {
  cleanup();
  clearMocks();
  Reflect.deleteProperty(globalThis, GLOBAL);
});

function core(plane: string | null, views: ViewTab[] = []) {
  const asked: string[] = [];
  mockIPC(
    (cmd) => {
      asked.push(cmd);
      if (cmd === "plane_at_launch")
        return { plane, from: plane, why: plane === null ? "no plane here" : null };
      if (cmd === "opened_chats") return [];
      if (cmd === "reopened_views") return views;
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "running_sessions") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "plane_sidebar")
        return { root: plane, personas: [], persona: null, unfiled: [], workspaces: [] };
      if (cmd === "project_settings") return { shared: FILE("shared"), local: FILE("local") };
      if (cmd === "plane_readiness") return { state: "notChecked", why: "No forge." };
      if (cmd === "open_plane") return { plane: PLANE, ask: null };
      return null;
    },
    { shouldMockEvents: true },
  );
  return { asked };
}

async function palette(typed: string) {
  await userEvent.keyboard("{F2}");
  const dialog = await screen.findByRole("dialog", { name: "Command palette" });
  await userEvent.keyboard(typed);
  return dialog;
}

const settingsTabs = () =>
  within(stripNamed("Tabs"))
    .queryAllByRole("tab")
    .filter((tab) => /^Settings/.test(tab.textContent ?? ""));

/** Settings, over the window. */
const cover = () => screen.queryByRole("region", { name: "Settings" });
/** Settings' own nav, which says it is on screen. */
const groups = () => screen.queryByRole("navigation", { name: "Groups" });
const done = () => userEvent.click(screen.getByRole("button", { name: "Done" }));

describe("Settings, from the window", () => {
  it("shows from the palette over the window, and adds no tab however often asked", async () => {
    core(PLANE);
    render(
      <StrictMode>
        <App />
      </StrictMode>,
    );
    await screen.findByRole("tab", { name: /plane/ });

    await palette("Settings…");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(groups()).toBeInTheDocument());
    expect(cover()).toBeInTheDocument();

    // Asked again from the rail, which stays live over Settings.
    fireEvent.contextMenu(screen.getByRole("tab", { name: /plane/ }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Settings…" }));
    expect(cover()).toBeInTheDocument();
    await done();
    expect(cover()).not.toBeInTheDocument();
    expect(settingsTabs()).toHaveLength(0);
  });

  it("reads nothing of the plane again when it is asked for while it shows", async () => {
    const { asked } = core(PLANE);
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    await palette("Settings…");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(groups()).toBeInTheDocument());
    const reads = () => asked.filter((one) => one === "plane_sidebar").length;
    const before = reads();

    // Asked again from the rail, which stays live over Settings.
    fireEvent.contextMenu(screen.getByRole("tab", { name: /plane/ }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Settings…" }));
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());

    expect(cover()).toBeInTheDocument();
    expect(reads()).toBe(before);
  });

  it("moves to You through its level switcher, and Settings… opens at Project again", async () => {
    core(PLANE);
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    // Settings… opens at the focused level (SE-23): with no workspace focused, the project's.
    await palette("Settings…");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.getByRole("radio", { name: /^Project\b/ })).toBeChecked());

    await userEvent.click(screen.getByRole("radio", { name: /^You\b/ }));

    expect(
      await within(screen.getByRole("navigation", { name: "Groups" })).findByRole("button", {
        name: "Text",
      }),
    ).toBeInTheDocument();

    await done();
    await palette("Settings…");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.getByRole("radio", { name: /^Project\b/ })).toBeChecked());
  });

  it("shows from the app menu's Settings… (⌘,), which the core says with an event", async () => {
    core(PLANE);
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    // The listeners register asynchronously; give them a turn.
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });

    await act(async () => {
      await emit("settings-asked");
    });

    await waitFor(() => expect(groups()).toBeInTheDocument());
    expect(cover()).toBeInTheDocument();
  });

  it("is shown over the Welcome when no project is open, at You, and Done goes back to it", async () => {
    core(null);
    render(<App />);
    const welcome = () => screen.queryByRole("heading", { name: "Welcome to purlis", level: 1 });
    await waitFor(() => expect(welcome()).toBeInTheDocument());

    await palette("Settings…");
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(groups()).toBeInTheDocument());
    expect(welcome()).not.toBeInTheDocument();
    // The same Settings, at You: Project and Workspace are there, out of reach, saying why.
    expect(screen.getByRole("radio", { name: /^You\b/ })).toBeChecked();
    for (const level of ["Project", "Workspace"]) {
      const radio = screen.getByRole("radio", { name: level });
      expect(radio).toBeDisabled();
      expect(radio).toHaveAccessibleDescription("Open a project to change its settings");
    }
    await done();
    expect(groups()).not.toBeInTheDocument();
    expect(welcome()).toBeInTheDocument();
  });

  it("leaves ⌘P live in the Welcome's Settings, which covers no work", async () => {
    // A project is open, and the Welcome is drawn to open another: ⌘P has a project to find.
    core(PLANE);
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    await palette("Open a project…");
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: "Add another project", level: 1 })).toBeVisible(),
    );
    await palette("Settings…");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(groups()).toBeInTheDocument());

    fireEvent.keyDown(
      window,
      onAMac() ? { key: "p", metaKey: true } : { key: "P", ctrlKey: true, shiftKey: true },
    );

    expect(await screen.findByRole("dialog", { name: /project/i })).toBeInTheDocument();
  });

  it("keeps You as a project arrives under the Welcome's Settings, and leaving lands on it", async () => {
    core(null);
    render(<App />);
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: "Welcome to purlis", level: 1 })).toBeVisible(),
    );
    await palette("Settings…");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(groups()).toBeInTheDocument());
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });

    await act(async () => {
      await emit("open-plane", PLANE);
    });

    await screen.findByRole("tab", { name: /plane/ });
    expect(cover()).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /^You\b/ })).toBeChecked();
    expect(screen.getByRole("radio", { name: /^Project\b/ })).toBeEnabled();
    await done();
    expect(cover()).not.toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /plane/ })).toHaveAttribute("aria-selected", "true");
    expect(screen.queryByRole("heading", { name: "Welcome to purlis", level: 1 })).toBeNull();
  });

  it("with no project open, a palette row of a You group shows that group over the Welcome", async () => {
    core(null);
    render(<App />);
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: "Welcome to purlis", level: 1 })).toBeVisible(),
    );

    await palette("Your settings: Editor");
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(groups()).toBeInTheDocument());
    expect(within(groups() as HTMLElement).getByRole("button", { name: "Editor" })).toHaveAttribute(
      "aria-current",
      "page",
    );
  });

  it("with no project open, a palette row of a You group shows that group where the opener is", async () => {
    core(null);
    render(<App />);
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: "Welcome to purlis", level: 1 })).toBeVisible(),
    );

    await palette("Your settings: Editor");
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(groups()).toBeInTheDocument());
    expect(within(groups() as HTMLElement).getByRole("button", { name: "Editor" })).toHaveAttribute(
      "aria-current",
      "page",
    );
  });

  it("offers no Preferences in the palette any more", async () => {
    core(PLANE);
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });

    const dialog = await palette("Preferences");

    expect(within(dialog).queryByRole("option", { name: /Preferences/ })).not.toBeInTheDocument();
  });

  it("puts back no tab of Settings an older launch left open, in any form (#10011)", async () => {
    const tab = (view: string, key: string, title: string, at: number): ViewTab => ({
      from: null,
      view,
      key,
      title,
      workspace: null,
      at,
      active: at === 0,
      pinned: at === 1,
    });
    core(PLANE, [
      tab("preferences", "", "Preferences", 0),
      tab("settings", "", "Project settings", 1),
      tab("settings", "you", "Settings", 2),
      tab("saving", "", "Saving", 3),
    ]);
    render(<App />);

    await waitFor(() =>
      expect(
        within(stripNamed("Tabs"))
          .queryAllByRole("tab")
          .some((one) => /Saving/.test(one.textContent ?? "")),
      ).toBe(true),
    );
    expect(settingsTabs()).toHaveLength(0);
    expect(cover()).not.toBeInTheDocument();
  });

  it("shows at the Project level from the project tab's menu, however often asked", async () => {
    core(PLANE);
    render(
      <StrictMode>
        <App />
      </StrictMode>,
    );
    const fromTheMenu = async () => {
      fireEvent.contextMenu(await screen.findByRole("tab", { name: /plane/ }));
      await screen.findByRole("menu");
      await userEvent.click(screen.getByRole("menuitem", { name: "Settings…" }));
    };

    await fromTheMenu();
    await waitFor(() => expect(screen.getByRole("radio", { name: /^Project\b/ })).toBeChecked());
    expect(screen.queryByTestId("settings-shared")).not.toBeInTheDocument();

    await fromTheMenu();
    expect(cover()).toBeInTheDocument();
    await done();
    expect(settingsTabs()).toHaveLength(0);
  });

  it("shows at the Project level from the palette's Project settings…", async () => {
    core(PLANE);
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });

    await palette("Project settings…");
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(screen.getByRole("radio", { name: /^Project\b/ })).toBeChecked());
    expect(cover()).toBeInTheDocument();
  });
});
