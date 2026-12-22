// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, nameOf, rootOf, settled, type Answers } from "../projectSwitch.testkit";
import { forgetRailMode, RAIL_MODE } from "../railMode";
import { stripNamed } from "../test-strips";
import {
  chosenIn,
  offeredIn,
  pickIn,
  querySelectNamed,
  selectNamed,
} from "../ui/select/select.testkit";
import { forgetEntering } from "./entering";
import { forgetGroups } from "./links";
import { showSettings } from "./show";
import type { Level } from "./groups";
import { levelLabels, levelRadio, levelShown, levelWords } from "./levels.testkit";

/**
 * **Settings' target, made obvious and easy to change** (#9999, spec #9987 § Targeting): the
 * Workspace level's select over every workspace of the project, the title bar's chips as a
 * Settings variant of the workspace switch, the project switcher shown while the rail hides,
 * and the names the level labels and the header carry. Each retargets and never changes the
 * level.
 */

vi.mock("../SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane" tabIndex={-1} aria-label={`chat ${session}`} />
  ),
}));

/** Each workspace whose settings were read, in order, with its project. */
const read: { plane: unknown; workspace: unknown }[] = [];

beforeEach(() => {
  read.length = 0;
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

/** Three workspaces in each project, w0 to w2, with w1 alone pinned to the title bar. The window
 *  comes back on w0, its first chat's. */
const ANSWERS: Answers = {
  plane_readiness: () => ({ state: "notChecked", why: "No forge." }),
  project_settings: () => ({ shared: FILE("shared"), local: FILE("local") }),
  workspace_settings: (given) => {
    read.push({ plane: given.plane, workspace: given.workspace });
    return {
      workspace: given.workspace,
      file: `workspaces/${String(given.workspace)}/workspace.json`,
      exists: true,
      text: "{}\n",
      refusals: [],
      parsed: true,
      fields: [],
      live: false,
    };
  },
  plane_pins: () => ({
    project: false,
    workspaces: ["w1"],
    missing: [],
    order: ["w1"],
    certain: true,
  }),
};

const SHAPE = { projects: 2, chats: 1, workspaces: 3 };

const covering = () => screen.getByRole("region", { name: "Settings" });
const cover = () => screen.queryByRole("region", { name: "Settings" });
/** The level switcher's names, in order, and the level shown, by its id. */
const labels = () => levelLabels(covering());
const level = () => levelShown(covering());
/** What the header says Settings edits. */
const editing = () => within(covering()).getByTestId("settings-editing").textContent;
const workspaceSelect = () => selectNamed("Workspace", covering());
/** Which workspace's settings were read last. */
const readLast = () => read.at(-1);

const titleBar = () => screen.getByTestId("title-bar");
const chip = (workspace: string) => within(titleBar()).getByRole("button", { name: workspace });
const litChip = () =>
  titleBar().querySelector('[data-part="workspace"][aria-current="true"] [data-part="name"]')
    ?.textContent;
const dimmed = () => titleBar().querySelectorAll('[data-part="slot"][data-dimmed]').length;

const projectTab = (n: number) => {
  const tab = within(stripNamed("Projects"))
    .getAllByRole("tab")
    .find((one) => one.getAttribute("aria-label") === nameOf(n));
  if (tab === undefined) throw new Error(`no tab for ${nameOf(n)}`);
  return tab;
};

async function palette(row: string) {
  await userEvent.keyboard("{F2}");
  await screen.findByRole("dialog", { name: "Command palette" });
  await userEvent.keyboard(row);
  await userEvent.keyboard("{Enter}");
}

async function choose(asked: Parameters<typeof settled>[0], id: Level) {
  fireEvent.click(levelRadio(id, covering()));
  await settled(asked);
}

describe("the level labels and the header", () => {
  it("carry the names of the project and the workspace, and say what is edited", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w2" }));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    expect(labels()).toEqual(["You", `Project ${nameOf(0)}`, "Workspace w2"]);
    // Drawn, a level is its name alone, so each is whole in the nav (#10161).
    expect(levelWords(covering())).toEqual(["You", "Project", "Workspace"]);
    expect(editing()).toBe(`Workspace · w2 in ${nameOf(0)}`);

    await choose(asked, "project");
    expect(editing()).toBe(`Project · ${nameOf(0)}`);

    await choose(asked, "you");
    expect(editing()).toBe("You");

    // At You, the rail changes only the project names in the labels.
    fireEvent.click(projectTab(1));
    await settled(asked);
    expect(level()).toBe("you");
    expect(labels()).toEqual(["You", `Project ${nameOf(1)}`, expect.stringMatching(/^Workspace /)]);
    expect(editing()).toBe("You");
  }, 60_000);
});

describe("the Workspace select", () => {
  it("lists every workspace of the project, pinned or not, and shows the one picked", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w1" }));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    expect(chosenIn(workspaceSelect())).toBe("w1");
    // One name, said once: what it holds, then "Workspace". Never named by itself, which an
    // engine may read as what it holds a second time (#10161).
    expect(workspaceSelect()).toHaveAccessibleName("w1 Workspace");
    expect(workspaceSelect().getAttribute("aria-labelledby")?.split(" ")).not.toContain(
      workspaceSelect().id,
    );
    expect(await offeredIn(workspaceSelect())).toEqual(["w1", "w0", "w2"]);

    await pickIn(workspaceSelect(), "w2");
    await settled(asked);
    expect(level()).toBe("workspace");
    expect(editing()).toBe(`Workspace · w2 in ${nameOf(0)}`);
    expect(readLast()).toMatchObject({ plane: rootOf(0), workspace: "w2" });
    // The select keeps the keyboard: it is not drawn afresh with the page it changed.
    expect(workspaceSelect()).toHaveFocus();
  }, 60_000);

  it("is offered only at the Workspace level", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(querySelectNamed("Workspace", covering())).toBeNull();
  }, 60_000);

  it("defaults to the workspace an explicit entry names", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w2" }));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(chosenIn(workspaceSelect())).toBe("w2");
  }, 60_000);

  it("on ⌘,, an explicit entry, defaults to the focused workspace over the last one shown", async () => {
    const core = await aWindow(SHAPE, ANSWERS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w0" }));
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    await pickIn(workspaceSelect(), "w2");
    await settled(core.asked);
    fireEvent.click(within(covering()).getByRole("button", { name: "Done" }));
    await settled(core.asked);

    // ⌘, opens at the focused workspace's level, on w0, the workspace the person came from.
    await core.say("settings-asked");
    await settled(core.asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(chosenIn(workspaceSelect())).toBe("w0");
  }, 60_000);

  it("with nothing named or shown in the project, starts on its focused workspace", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await choose(asked, "workspace");
    // w0, the workspace the window came back on, where the select's first is w1.
    expect(chosenIn(workspaceSelect())).toBe("w0");
    expect(await offeredIn(workspaceSelect())).toEqual(["w1", "w0", "w2"]);
  }, 60_000);

  it("with the plane root focused, starts on the project's first workspace", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    await userEvent.click(within(titleBar()).getByRole("button", { name: "Plane root" }));
    await settled(asked);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await choose(asked, "workspace");
    expect(chosenIn(workspaceSelect())).toBe("w1");
  }, 60_000);

  it("never remembers a workspace it started on for want of one named", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    // The focused workspace, w0, shown for want of one named.
    await choose(asked, "workspace");
    expect(chosenIn(workspaceSelect())).toBe("w0");
    fireEvent.click(within(covering()).getByRole("button", { name: "Done" }));
    await settled(asked);

    // The plane root focused, the select starts on the first workspace, not on w0.
    await userEvent.click(within(titleBar()).getByRole("button", { name: "Plane root" }));
    await settled(asked);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    await choose(asked, "workspace");
    expect(chosenIn(workspaceSelect())).toBe("w1");
  }, 60_000);

  it("else to the last one shown in that project, remembered per project", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    // ⌘, opens at the focused workspace, w0; the select then shows w2.
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w0" }));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    await pickIn(workspaceSelect(), "w2");
    await settled(asked);

    // In the other project, w1 is picked.
    fireEvent.click(projectTab(1));
    await settled(asked);
    expect(level()).toBe("workspace");
    await pickIn(workspaceSelect(), "w1");
    await settled(asked);

    // Back in the first project, the last one shown there.
    fireEvent.click(projectTab(0));
    await settled(asked);
    expect(chosenIn(workspaceSelect())).toBe("w2");

    // Left, and entered again with no workspace named: still the last one shown.
    fireEvent.click(within(covering()).getByRole("button", { name: "Done" }));
    await settled(asked);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    await choose(asked, "workspace");
    expect(chosenIn(workspaceSelect())).toBe("w2");

    // In the other project too.
    fireEvent.click(projectTab(1));
    await settled(asked);
    expect(chosenIn(workspaceSelect())).toBe("w1");
  }, 60_000);
});

describe("the title bar's chips while Settings shows", () => {
  it("a chip press sets the Workspace select, and the lit chip follows the select", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w0" }));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    // w0 is not pinned: its dashed chip is lit.
    expect(litChip()).toBe("w0");
    expect(dimmed()).toBe(0);

    await userEvent.click(chip("w1"));
    await settled(asked);
    expect(cover()).not.toBeNull();
    expect(chosenIn(workspaceSelect())).toBe("w1");
    expect(litChip()).toBe("w1");
    expect(readLast()).toMatchObject({ plane: rootOf(0), workspace: "w1" });

    await pickIn(workspaceSelect(), "w2");
    await settled(asked);
    expect(litChip()).toBe("w2");

    // The work under Settings never moved: left, it is on w0 still.
    fireEvent.click(within(covering()).getByRole("button", { name: "Done" }));
    await settled(asked);
    await waitFor(() => expect(litChip()).toBe("w0"));
  }, 60_000);

  it("the popover's rows set the Workspace select", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w0" }));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await userEvent.click(within(titleBar()).getByRole("button", { name: "All workspaces" }));
    const popover = await screen.findByRole("dialog", { name: "Switch workspace" });
    await userEvent.click(within(popover).getByRole("option", { name: "w2" }));
    await settled(asked);

    expect(cover()).not.toBeNull();
    expect(chosenIn(workspaceSelect())).toBe("w2");
    expect(litChip()).toBe("w2");
  }, 60_000);

  it("are dimmed at You and Project, and a press there keeps the level", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    expect(dimmed()).toBeGreaterThan(0);

    await userEvent.click(chip("w1"));
    await settled(asked);
    expect(level()).toBe("project");
    // Dimmed, they name the work under Settings, which is on w0 still.
    expect(litChip()).toBe("w0");
    // The press set the select, which the Workspace level then shows.
    await choose(asked, "workspace");
    expect(dimmed()).toBe(0);
    expect(chosenIn(workspaceSelect())).toBe("w1");

    await choose(asked, "you");
    expect(dimmed()).toBeGreaterThan(0);
  }, 60_000);
});

describe("with the rail hidden, the project switcher", () => {
  it("retargets Settings like the rail, keeping the level", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    act(() => RAIL_MODE.set("auto"));
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await userEvent.click(within(titleBar()).getByTestId("title-project"));
    await screen.findByRole("combobox", { name: "Go to a project or workspace…" });
    // Picked from the keyboard: down to the other project, and Enter.
    await userEvent.keyboard("{ArrowDown}{Enter}");
    await settled(asked);

    expect(cover()).not.toBeNull();
    expect(level()).toBe("project");
    expect(editing()).toBe(`Project · ${nameOf(1)}`);
    expect(
      asked.filter((one) => one.cmd === "project_settings" && one.plane === rootOf(1)).length,
    ).toBeGreaterThan(0);
  }, 60_000);

  it("a workspace row at the Project level sets the select and keeps the level", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    act(() => RAIL_MODE.set("auto"));
    await palette("Project settings…");
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await userEvent.click(within(titleBar()).getByTestId("title-project"));
    await screen.findByRole("combobox", { name: "Go to a project or workspace…" });
    await userEvent.click(
      within(screen.getByRole("listbox", { name: "Projects" })).getByRole("option", {
        name: nameOf(1),
      }),
    );
    await userEvent.click(
      within(screen.getByRole("listbox", { name: `Workspaces in ${nameOf(1)}` })).getByRole(
        "option",
        { name: "w2" },
      ),
    );
    await settled(asked);

    expect(cover()).not.toBeNull();
    expect(level()).toBe("project");
    expect(editing()).toBe(`Project · ${nameOf(1)}`);
    await choose(asked, "workspace");
    expect(chosenIn(workspaceSelect())).toBe("w2");
  }, 60_000);

  it("a workspace row in another project retargets the project and sets the select", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    act(() => RAIL_MODE.set("auto"));
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w0" }));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await userEvent.click(within(titleBar()).getByTestId("title-project"));
    await screen.findByRole("combobox", { name: "Go to a project or workspace…" });
    await userEvent.click(
      within(screen.getByRole("listbox", { name: "Projects" })).getByRole("option", {
        name: nameOf(1),
      }),
    );
    await userEvent.click(
      within(screen.getByRole("listbox", { name: `Workspaces in ${nameOf(1)}` })).getByRole(
        "option",
        { name: "w2" },
      ),
    );
    await settled(asked);

    expect(cover()).not.toBeNull();
    expect(level()).toBe("workspace");
    expect(editing()).toBe(`Workspace · w2 in ${nameOf(1)}`);
    expect(readLast()).toMatchObject({ plane: rootOf(1), workspace: "w2" });
  }, 60_000);
});
