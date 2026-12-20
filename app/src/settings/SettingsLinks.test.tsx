// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "../App";
import type { DoctorRow, PlaneSaving } from "../bindings";
import { forgetThisLaunch } from "../regions";
import { GLOBAL } from "../windowprefs";
import { stripNamed } from "../test-strips";
import { showSettingsLink } from "./show";

/**
 * **Deep links into Settings** (SE-22, #1172; the spec on #558, V89c): a group's stable id is
 * its address. A doctor row that names a setting shows Settings over the window (#10011) at
 * that level with that group shown; a link while Settings shows moves it to the linked group;
 * and each level shows the group last looked at there, for as long as the window runs. Driven from the
 * window the way a person drives it, and read back from what is on screen.
 */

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

const ROW = (over: Partial<DoctorRow> = {}): DoctorRow => ({
  name: "charter.toml",
  status: "warn",
  detail: "plane.mod in charter.toml is not read",
  hint: "Fix or remove it: until then purlis reads the next file down, or the default.",
  checked: true,
  settings: "project.saving",
  fix: null,
  ...over,
});

let doctorRows: DoctorRow[] = [];

/** The project's save standing: a request mode on an origin no forge charter knows (NO-7). */
const NO_FORGE =
  "[plane] mode is pr, and this plane's origin is not a GitHub or GitLab forge purlis knows, so a save goes no further than a commit";
const saving: PlaneSaving = {
  stage: "changed",
  changed: ["a.md"],
  ahead: 0,
  pr: null,
  request: "pull request",
  blocked: null,
  branch: "main",
  pushes: false,
  behind: 0,
  pushFailed: null,
  live: [],
  conflicts: [],
  conflictKeys: {},
  notice: NO_FORGE,
  mode: "pr",
  modeFrom: "charter.toml",
  journal: [],
};

beforeEach(() => {
  forgetThisLaunch();
  doctorRows = [ROW()];
  (globalThis as Record<string, unknown>)[GLOBAL] = {
    layout: { path: "/home/op/.config/charter/layout.json", found: false, document: null },
    theme: { path: "", found: false, document: null, trouble: null },
  };
  mockIPC(
    (cmd) => {
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (cmd === "opened_chats") return [];
      if (cmd === "reopened_views") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "running_sessions") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "plane_sidebar")
        return { root: PLANE, personas: [], persona: null, unfiled: [], workspaces: [] };
      if (cmd === "project_settings") return { shared: FILE("shared"), local: FILE("local") };
      if (cmd === "plane_doctor") return { rows: doctorRows, full: true, app_rows: [], path: null };
      if (cmd === "alerts_everywhere") return [];
      if (cmd === "plane_saving") return saving;
      return null;
    },
    { shouldMockEvents: true },
  );
});
afterEach(() => {
  cleanup();
  clearMocks();
  Reflect.deleteProperty(globalThis, GLOBAL);
});

async function palette(typed: string) {
  await userEvent.keyboard("{F2}");
  await screen.findByRole("dialog", { name: "Command palette" });
  await userEvent.keyboard(typed);
  await userEvent.keyboard("{Enter}");
}

const settingsTabs = () =>
  within(stripNamed("Tabs"))
    .queryAllByRole("tab")
    .filter((tab) => /^Settings/.test(tab.textContent ?? ""));
/** Settings, over the window. */
const cover = () => screen.queryByRole("region", { name: "Settings" });
const done = () => userEvent.click(screen.getByRole("button", { name: "Done" }));
/** A link pressed while Settings shows: to the doctor row's group (story 48, a link to another
 *  group stays in Settings). */
const linkAgain = () => act(() => showSettingsLink({ group: "project.saving" }));
const nav = () => screen.getByRole("navigation", { name: "Groups" });
const group = (name: string) => within(nav()).getByRole("button", { name });
/** A level's radio, by the level: its label names what the level edits after it (#9999). */
const level = (name: string) => screen.getByRole("radio", { name: new RegExp(`^${name}\\b`) });
const filterBox = () => screen.getByRole("searchbox", { name: "Search settings" });

/** Opens the doctor from the status line and presses the row's way into Settings. */
async function fromTheDoctor() {
  await userEvent.click(screen.getByTestId("status-doctor"));
  const doctor = await screen.findByRole("dialog", { name: "Doctor" });
  await userEvent.click(await within(doctor).findByRole("button", { name: "Fix it in Settings" }));
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Doctor" })).toBeNull());
}

describe("a link into Settings", () => {
  it("opens Settings at the row's level with its group shown, from a doctor row", async () => {
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });

    await fromTheDoctor();

    await waitFor(() => expect(group("Saving")).toHaveAttribute("aria-current", "page"));
    expect(level("Project")).toBeChecked();
    expect(screen.getByRole("region", { name: "Saving" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "Doctor" })).not.toBeInTheDocument();
    expect(cover()).toBeInTheDocument();
    await done();
    expect(settingsTabs()).toHaveLength(0);
  });

  it("moves Settings to the linked group when it already shows, at another", async () => {
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    await fromTheDoctor();
    await waitFor(() => expect(group("Saving")).toHaveAttribute("aria-current", "page"));
    await userEvent.click(group("General"));

    linkAgain();

    await waitFor(() => expect(group("Saving")).toHaveAttribute("aria-current", "page"));
    expect(level("Project")).toBeChecked();
  });

  it("shows the linked group again after Done, not the group last looked at", async () => {
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    await fromTheDoctor();
    await waitFor(() => expect(group("Saving")).toHaveAttribute("aria-current", "page"));
    await userEvent.click(group("General"));
    await done();

    await fromTheDoctor();

    await waitFor(() => expect(group("Saving")).toHaveAttribute("aria-current", "page"));
    expect(level("Project")).toBeChecked();
  });

  it("shows its group when the tab had a file open as TOML", async () => {
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    await fromTheDoctor();
    await waitFor(() => expect(group("Saving")).toBeInTheDocument());
    await userEvent.click(
      within(screen.getByRole("navigation", { name: "Edit as TOML" })).getByRole("button", {
        name: "charter.toml",
      }),
    );
    expect(
      await screen.findByRole("textbox", { name: "charter.toml, as TOML" }),
    ).toBeInTheDocument();

    linkAgain();

    await waitFor(() => expect(group("Saving")).toHaveAttribute("aria-current", "page"));
    expect(screen.getByRole("region", { name: "Saving" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "charter.toml, as TOML" })).toBeNull();
  });

  it("shows its group even when the tab's filter had hidden it", async () => {
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    await fromTheDoctor();
    await waitFor(() => expect(group("Saving")).toBeInTheDocument());
    // Typed as a change: in the whole window under jsdom, a click on the box lands the
    // keyboard on a pane divider (the palette's way in does the same), not in the box.
    fireEvent.change(filterBox(), { target: { value: "icons" } });
    expect(within(nav()).queryByRole("button", { name: "Saving" })).not.toBeInTheDocument();

    linkAgain();

    await waitFor(() => expect(group("Saving")).toHaveAttribute("aria-current", "page"));
    expect(filterBox()).toHaveValue("");
  });

  it("is drawn only on a doctor row that names a setting", async () => {
    doctorRows = [ROW({ name: "git identity", settings: null, detail: "no user.email" })];
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });

    await userEvent.click(screen.getByTestId("status-doctor"));
    const doctor = await screen.findByRole("dialog", { name: "Doctor" });

    await within(doctor).findByText("no user.email");
    expect(within(doctor).queryByRole("button", { name: "Fix it in Settings" })).toBeNull();
  });
});

describe("a notice about this machine that names a setting", () => {
  it("opens Settings at You with that group shown, from the Inbox", async () => {
    // The layout file holds a window text size charter cannot use: the Text group is the fix.
    (globalThis as Record<string, unknown>)[GLOBAL] = {
      layout: {
        path: "/home/op/.config/charter/layout.json",
        found: true,
        document: { version: 1, regions: [], text: { window: 2.5 } },
        trouble: null,
      },
      theme: { path: "", found: false, document: null, trouble: null },
    };
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    // You was last left at Editor, reached through the level switcher.
    await fromTheDoctor();
    await waitFor(() => expect(group("Saving")).toBeInTheDocument());
    await userEvent.click(level("You"));
    await userEvent.click(await screen.findByRole("button", { name: "Editor" }));
    await userEvent.click(level("Project"));
    await waitFor(() => expect(group("Saving")).toBeInTheDocument());
    // The Notices item is the status bar's, which Settings covers.
    await done();

    await userEvent.click(await screen.findByRole("button", { name: /^Notices/ }));
    const inbox = await screen.findByRole("tabpanel", { name: "Notices" });
    const machine = await within(inbox).findByRole("region", { name: "Notices" });
    await userEvent.click(within(machine).getByRole("button", { name: "Fix it in Settings" }));

    await waitFor(() => expect(level("You")).toBeChecked());
    expect(group("Text")).toHaveAttribute("aria-current", "page");
  });
});

describe("a profile's page, from the palette (#1201)", () => {
  it("is a row of the palette once it opens, read from the project's profiles then", async () => {
    const local = {
      ...FILE("local"),
      entries: [
        {
          collection: "profiles",
          id: "profiles:claude",
          label: "claude",
          keys: [],
          values: [{ field: "name", value: "claude" }],
        },
      ],
    };
    const asked: string[] = [];
    mockIPC(
      (cmd) => {
        asked.push(cmd);
        if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
        if (cmd === "plane_sidebar")
          return { root: PLANE, personas: [], persona: null, unfiled: [], workspaces: [] };
        if (cmd === "project_settings") return { shared: FILE("shared"), local };
        if (cmd === "alerts_everywhere") return [];
        return null;
      },
      { shouldMockEvents: true },
    );
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    const before = asked.filter((one) => one === "project_settings").length;

    await userEvent.keyboard("{F2}");
    const palette = await screen.findByRole("dialog", { name: "Command palette" });
    await userEvent.keyboard("Profile claude");

    expect(
      await within(palette).findByText("Project settings: Profile claude"),
    ).toBeInTheDocument();
    expect(asked.filter((one) => one === "project_settings").length).toBeGreaterThan(before);
  });
});

describe("each level", () => {
  it("shows the group last looked at there, while the window runs", async () => {
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    // Reached through a link and the level switcher, whatever Settings… opens at.
    await fromTheDoctor();
    await waitFor(() => expect(group("Saving")).toHaveAttribute("aria-current", "page"));
    await userEvent.click(level("You"));
    await waitFor(() => expect(group("Text")).toHaveAttribute("aria-current", "page"));
    await userEvent.click(group("Editor"));

    await userEvent.click(level("Project"));
    await waitFor(() => expect(group("Saving")).toHaveAttribute("aria-current", "page"));
    await userEvent.click(group("Sandbox"));
    await userEvent.click(level("You"));

    await waitFor(() => expect(group("Editor")).toHaveAttribute("aria-current", "page"));
    await userEvent.click(level("Project"));
    await waitFor(() => expect(group("Sandbox")).toHaveAttribute("aria-current", "page"));
  });
});

describe("the Saving view's notice about a request mode no forge serves (NO-7, #1232)", () => {
  it("links to Settings › Saving with the Mode setting focused", async () => {
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    await palette("Saving…");
    const line = (await screen.findByText(NO_FORGE)).closest("[data-cause]") as HTMLElement;
    expect(line).toHaveAttribute("data-cause", "saving-no-forge");

    await userEvent.click(within(line).getByRole("button", { name: "Change the mode" }));

    await waitFor(() => expect(group("Saving")).toHaveAttribute("aria-current", "page"));
    expect(level("Project")).toBeChecked();
    await waitFor(() => expect(screen.getByLabelText("Mode")).toHaveFocus());
  });
});

describe("a link out of Settings (#1387)", () => {
  // A link out runs a row of the target project's catalogue, which a project under Settings
  // does not offer: Settings closes first, and the row runs once the project has settled and
  // offers it (the leaving queue, #10012).
  it("opens the Extensions dialog from the Extensions group, offered while no extension is installed", async () => {
    render(<App />);
    await screen.findByRole("tab", { name: /plane/ });
    await fromTheDoctor();
    await waitFor(() => expect(group("Extensions")).toBeInTheDocument());

    await userEvent.click(group("Extensions"));
    const extensions = screen.getByRole("region", { name: "Extensions" });
    expect(
      within(extensions).getByText(
        "No extension is installed on this machine or named by this project.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(extensions).getByRole("button", { name: "Go to Extensions…" }));

    expect(await screen.findByRole("dialog", { name: "Extensions" })).toBeInTheDocument();
  });
});
