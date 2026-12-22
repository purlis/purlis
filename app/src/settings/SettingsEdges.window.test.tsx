// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, nameOf, rootOf, settled, type Answers } from "../projectSwitch.testkit";
import { forgetRailMode } from "../railMode";
import { stripNamed } from "../test-strips";
import { forgetEntering } from "./entering";
import { forgetGroups } from "./links";
import { showSettings } from "./show";
import { unsavedNow } from "../unsavedWork";
import { NO_PROJECT } from "./SettingsTab";
import { levelRadio, levelShown } from "./levels.testkit";
import { textOf, typeIn } from "../editor/typing.testkit";

/**
 * **Settings never shows or saves against the wrong target** (#10004, spec #9987 § Edge states):
 * a retarget shows the reading stand-in, never the previous target's values; a save that answers
 * after its target has gone is dropped, and the page it was about is read again; a target that
 * goes away (its project closed, its workspace removed or renamed) moves Settings somewhere it
 * can say what it shows.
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

type File = {
  which: "shared" | "local";
  file: string;
  exists: boolean;
  text: string;
  refusals: { why: string; key: null }[];
  parsed: boolean;
  fields: never[];
};

const FILE = (which: "shared" | "local", text = ""): File => ({
  which,
  file: which === "shared" ? "charter.toml" : "charter.local.toml",
  exists: which === "shared",
  text,
  refusals: [],
  parsed: true,
  fields: [],
});

/** Each project's charter.toml, by its root, as the core answers it now. */
const shared = new Map<string, File>();

/** A project's files as the core answers them now. */
const projectSettings = (given: Record<string, unknown>) => ({
  shared: shared.get(String(given.plane)) ?? FILE("shared"),
  local: FILE("local"),
});

const SETTINGS: Answers = {
  plane_readiness: () => ({ state: "notChecked", why: "No forge." }),
  project_settings: projectSettings,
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

beforeEach(() => shared.clear());

const SHAPE = { projects: 2, chats: 1, workspaces: 3 };

const cover = () => screen.queryByRole("region", { name: "Settings" });
const covering = () => {
  const found = cover();
  if (found === null) throw new Error("Settings is not shown");
  return found;
};
const editing = () => within(covering()).getByTestId("settings-editing").textContent;
const reading = () => within(covering()).queryByText("Reading the settings…");

const projectTab = (n: number) => {
  const tab = within(stripNamed("Projects"))
    .getAllByRole("tab")
    .find((one) => one.getAttribute("aria-label") === nameOf(n));
  if (tab === undefined) throw new Error(`no tab for ${nameOf(n)}`);
  return tab;
};

const editAsToml = (name: string) =>
  userEvent.click(
    within(within(covering()).getByRole("navigation", { name: "Edit as TOML" })).getByRole(
      "button",
      { name },
    ),
  );
const raw = (name: string) =>
  within(covering()).findByRole("textbox", { name: `${name}, as TOML` });
/** charter.toml's raw editor holds `text`. */
const holds = (text: string) =>
  waitFor(async () => expect(textOf(await raw("charter.toml"))).toBe(text));

async function closeProject(n: number, asked: Parameters<typeof settled>[0]) {
  fireEvent.contextMenu(projectTab(n));
  await userEvent.click(await screen.findByRole("menuitem", { name: /^Close/ }));
  const ending = screen.queryByRole("button", { name: /^Close and end/ });
  if (ending !== null) await userEvent.click(ending);
  await settled(asked);
}

/** How many times `plane`'s project settings were read. */
const readsOf = (asked: { cmd: string; plane: string | undefined }[], plane: string) =>
  asked.filter((one) => one.cmd === "project_settings" && one.plane === plane).length;

describe("a retarget", () => {
  it("shows the reading stand-in, never the previous target's values", async () => {
    shared.set(rootOf(0), FILE("shared", "# zero's\n"));
    shared.set(rootOf(1), FILE("shared", "# one's\n"));
    let release = () => {};
    const { asked } = await aWindow(SHAPE, {
      ...SETTINGS,
      project_settings: (given) => {
        const answer = projectSettings(given);
        if (given.plane !== rootOf(1)) return answer;
        return new Promise((done) => {
          release = () => done(answer);
        });
      },
    });
    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await editAsToml("charter.toml");
    await holds("# zero's\n");

    fireEvent.click(projectTab(1));
    await waitFor(() => expect(editing()).toBe(`Project · ${nameOf(1)}`));

    expect(reading()).not.toBeNull();
    expect(within(covering()).queryByText(/zero's/)).toBeNull();
    expect(within(covering()).queryByRole("navigation", { name: "Edit as TOML" })).toBeNull();

    act(() => release());
    await settled(asked);
    expect(reading()).toBeNull();
    await editAsToml("charter.toml");
    await holds("# one's\n");
  }, 60_000);
});

describe("a save that answers after its target has gone", () => {
  /** A window whose saves wait until the answer is let go, each answering its text saved, or
   *  refused when `refused`. */
  async function heldSaves(refused = false) {
    const saves: (() => void)[] = [];
    const core = await aWindow(SHAPE, {
      ...SETTINGS,
      save_project_settings: (given) => {
        const plane = String(given.plane);
        const change = given.change as { kind: string; text: string };
        return new Promise((done) => {
          saves.push(() => {
            // Refused because the file moved on: someone else wrote it.
            if (refused) {
              shared.set(plane, FILE("shared", "# theirs\n"));
              return done({ kind: "refused", reasons: ["The file moved on."] });
            }
            const file = FILE("shared", change.text);
            shared.set(plane, file);
            done({ kind: "saved", file });
          });
        });
      },
    });
    return { ...core, saves };
  }

  async function saveTypedText(text: string) {
    await editAsToml("charter.toml");
    typeIn(await raw("charter.toml"), text);
    await userEvent.click(within(covering()).getByRole("button", { name: "Save charter.toml" }));
  }

  // A guard against a late save drawn over the project shown now. It cannot go red through
  // `driver.ts` alone: each level's driver is remounted per target (`SettingsTab`'s `key`), so
  // the late answer finds no driver showing this project. It holds the remount in place.
  it("is dropped: the project shown now keeps its own values", async () => {
    shared.set(rootOf(1), FILE("shared", "# one's\n"));
    const { asked, saves } = await heldSaves();
    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await saveTypedText("# saved late\n");
    await waitFor(() => expect(saves).toHaveLength(1));

    fireEvent.click(projectTab(1));
    await settled(asked);
    act(() => saves[0]());
    await settled(asked);

    expect(editing()).toBe(`Project · ${nameOf(1)}`);
    await editAsToml("charter.toml");
    await holds("# one's\n");
  }, 60_000);

  it("has the page it was about read again, once that project is shown again", async () => {
    const { asked, saves } = await heldSaves();
    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await saveTypedText("# saved late\n");
    await waitFor(() => expect(saves).toHaveLength(1));

    fireEvent.click(projectTab(1));
    await settled(asked);
    fireEvent.click(projectTab(0));
    await settled(asked);
    // Read afresh as it came back, before the save had answered: what it shows is the old text.
    const before = readsOf(asked, rootOf(0));

    act(() => saves[0]());
    await settled(asked);

    expect(readsOf(asked, rootOf(0))).toBeGreaterThan(before);
    await editAsToml("charter.toml");
    await holds("# saved late\n");
  }, 60_000);

  // The draft stays the person's (#10005): it is kept, beside the file as it now is on disk.
  it("refused, has the page it was about read again too, and says nothing there", async () => {
    const { asked, saves } = await heldSaves(true);
    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await saveTypedText("# refused late\n");
    await waitFor(() => expect(saves).toHaveLength(1));

    fireEvent.click(projectTab(1));
    await settled(asked);
    fireEvent.click(projectTab(0));
    await settled(asked);

    act(() => saves[0]());
    await settled(asked);

    expect(within(covering()).queryByText("The file moved on.")).toBeNull();
    await editAsToml("charter.toml");
    const disk = await within(covering()).findByRole("textbox", {
      name: "charter.toml, on disk now",
    });
    await waitFor(() => expect(textOf(disk)).toBe("# theirs\n"));
    await holds("# refused late\n");
    expect(within(covering()).queryByText("The file moved on.")).toBeNull();
  }, 60_000);
});

describe("the target project closed", () => {
  it("moves Settings to the next project in the window, at its level", async () => {
    const { asked } = await aWindow(SHAPE, SETTINGS);
    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);

    await closeProject(0, asked);

    await waitFor(() => expect(editing()).toBe(`Project · ${nameOf(1)}`));
    expect(levelShown(covering())).toBe("project");
  }, 60_000);

  it("the last one: Settings stays, at You, as the no-project Settings", async () => {
    const { asked } = await aWindow({ ...SHAPE, projects: 1 }, SETTINGS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w1" }));
    await settled(asked);

    await closeProject(0, asked);

    await waitFor(() => expect(levelShown(covering())).toBe("you"));
    expect(editing()).toBe("You · This machine, every project");
    expect(covering().getAttribute("data-settings-cover")).toBe("welcome");
    for (const level of ["project", "workspace"] as const)
      expect(levelRadio(level, covering())).toBeDisabled();
    expect(within(covering()).getAllByText(NO_PROJECT).length).toBeGreaterThan(0);
  }, 60_000);
});

describe("the workspace shown", () => {
  it("removed: Settings moves to the Project level and says so", async () => {
    const { asked, nameWorkspaces, planeChanged } = await aWindow(SHAPE, SETTINGS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w1" }));
    await settled(asked);
    expect(editing()).toBe(`Workspace · w1 in ${nameOf(0)}`);

    nameWorkspaces(rootOf(0), ["w0", "w2"]);
    await planeChanged(rootOf(0), "sidebar");
    await settled(asked);

    await waitFor(() => expect(levelShown(covering())).toBe("project"));
    expect(editing()).toBe(`Project · ${nameOf(0)}`);
    expect(
      within(covering()).getByText("w1 was removed. Showing the project's settings."),
    ).toBeInTheDocument();
  }, 60_000);

  it("removed while Settings is at the Project level: picking Workspace never opens it", async () => {
    const { asked, nameWorkspaces, planeChanged } = await aWindow(SHAPE, SETTINGS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w1" }));
    await settled(asked);
    await userEvent.click(levelRadio("project", covering()));
    await waitFor(() => expect(levelShown(covering())).toBe("project"));

    nameWorkspaces(rootOf(0), ["w0", "w2"]);
    await planeChanged(rootOf(0), "sidebar");
    await settled(asked);
    await userEvent.click(levelRadio("workspace", covering()));
    await settled(asked);

    await waitFor(() => expect(levelShown(covering())).toBe("workspace"));
    expect(editing()).toMatch(/^Workspace · /);
    expect(editing()).not.toMatch(/w1/);
  }, 60_000);

  it("renamed: Settings follows it, at the Workspace level", async () => {
    const { asked, nameWorkspaces, planeChanged } = await aWindow(SHAPE, SETTINGS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w1" }));
    await settled(asked);

    nameWorkspaces(rootOf(0), ["w0", "ide", "w2"]);
    await planeChanged(rootOf(0), "sidebar");
    await settled(asked);

    await waitFor(() => expect(editing()).toBe(`Workspace · ide in ${nameOf(0)}`));
    expect(levelShown(covering())).toBe("workspace");
    expect(within(covering()).queryByText(/was removed/)).toBeNull();
  }, 60_000);

  it("gone while another workspace came and a third went is a removal, never a guess", async () => {
    const { asked, nameWorkspaces, planeChanged } = await aWindow(SHAPE, SETTINGS);
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w1" }));
    await settled(asked);

    nameWorkspaces(rootOf(0), ["w0", "a", "b"]);
    await planeChanged(rootOf(0), "sidebar");
    await settled(asked);

    await waitFor(() => expect(levelShown(covering())).toBe("project"));
    expect(
      within(covering()).getByText("w1 was removed. Showing the project's settings."),
    ).toBeInTheDocument();
  }, 60_000);
});

describe("a workspace's draft, with the workspace gone from its project", () => {
  type Saved = Record<string, unknown>;
  /** A window whose quit has nothing to warn about, each workspace's save kept in `saved`. */
  const drafting = (saved: Saved[]): Answers => ({
    ...SETTINGS,
    charter_windows: () => ["main"],
    quit_cancelled: () => null,
    save_workspace_settings: (given) => {
      saved.push(given);
      return { kind: "refused", reasons: ["Kept for the test."] };
    },
  });
  const TYPED = '{ "mine": true }\n';
  /** What the editor then holds: typed after the file's own text. */
  const MINE = `{}\n${TYPED}`;
  const manifest = () =>
    within(covering()).findByRole("textbox", { name: "workspace.json, as JSON" });
  const editAsJson = () =>
    userEvent.click(
      within(within(covering()).getByRole("navigation", { name: "Edit as JSON" })).getByRole(
        "button",
        { name: "workspace.json" },
      ),
    );
  const holdsMine = () => waitFor(async () => expect(textOf(await manifest())).toBe(MINE));
  type Core = Awaited<ReturnType<typeof aWindow>>;
  /** Settings at the first project's w1, with a draft typed into its manifest. */
  async function aDraftOfW1({ asked }: Core) {
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w1" }));
    await settled(asked);
    await editAsJson();
    typeIn(await manifest(), TYPED);
    await holdsMine();
  }
  async function workspacesNow({ asked, nameWorkspaces, planeChanged }: Core, names: string[]) {
    nameWorkspaces(rootOf(0), names);
    await planeChanged(rootOf(0), "sidebar");
    await settled(asked);
  }
  const done = () => fireEvent.click(within(covering()).getByRole("button", { name: "Done" }));

  it("renamed: the draft follows it, and Save writes to the new name", async () => {
    const saved: Saved[] = [];
    const core = await aWindow(SHAPE, drafting(saved));
    await aDraftOfW1(core);

    await workspacesNow(core, ["w0", "backend", "w2"]);
    await waitFor(() => expect(editing()).toBe(`Workspace · backend in ${nameOf(0)}`));
    await editAsJson();
    await holdsMine();
    expect(unsavedNow().map((one) => [one.workspace, one.name])).toEqual([
      ["backend", "workspace.json of backend"],
    ]);
    await userEvent.click(within(covering()).getByRole("button", { name: "Save workspace.json" }));

    await waitFor(() =>
      expect(saved).toEqual([
        expect.objectContaining({
          plane: rootOf(0),
          workspace: "backend",
          change: { kind: "raw", text: MINE },
        }),
      ]),
    );
  }, 60_000);

  it("renamed with Settings not shown: Keep editing opens the draft at the new name", async () => {
    const core = await aWindow(SHAPE, drafting([]));
    await aDraftOfW1(core);
    done();
    await settled(core.asked);

    await workspacesNow(core, ["w0", "backend", "w2"]);
    await core.say("quit-asked");
    const asking = await screen.findByRole("alertdialog", {
      name: "Save your changes to workspace.json of backend?",
    });
    await userEvent.click(within(asking).getByRole("button", { name: "Keep editing" }));
    await settled(core.asked);

    await waitFor(() => expect(editing()).toBe(`Workspace · backend in ${nameOf(0)}`));
    await holdsMine();
  }, 60_000);

  it("removed: the draft goes with it, and Settings' note says so", async () => {
    const core = await aWindow(SHAPE, drafting([]));
    await aDraftOfW1(core);

    await workspacesNow(core, ["w0", "w2"]);

    await waitFor(() => expect(levelShown(covering())).toBe("project"));
    expect(
      within(covering()).getByText(
        "w1 was removed, and its settings draft went with it. Showing the project's settings.",
      ),
    ).toBeInTheDocument();
    expect(unsavedNow()).toEqual([]);
  }, 60_000);

  it("removed with Settings not shown: the draft goes with it, and the window says so", async () => {
    const core = await aWindow(SHAPE, drafting([]));
    await aDraftOfW1(core);
    done();
    await settled(core.asked);

    await workspacesNow(core, ["w0", "w2"]);

    expect(unsavedNow()).toEqual([]);
    expect(
      (await screen.findAllByText("w1 was removed, and its settings draft went with it."))[0],
    ).toBeInTheDocument();
  }, 60_000);
});

describe("a project with no workspace at the Workspace level", () => {
  it("shows the Project level, and says why", async () => {
    const { asked, nameWorkspaces, planeChanged } = await aWindow(SHAPE, SETTINGS);
    nameWorkspaces(rootOf(1), []);
    await planeChanged(rootOf(1), "sidebar");
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w1" }));
    await settled(asked);

    fireEvent.click(projectTab(1));
    await settled(asked);

    await waitFor(() => expect(editing()).toBe(`Project · ${nameOf(1)}`));
    expect(levelShown(covering())).toBe("project");
    expect(
      within(covering()).getByText(
        `${nameOf(1)} has no workspace. Showing the project's settings.`,
      ),
    ).toBeInTheDocument();

    // Back on a project that has workspaces, the level asked for is shown again.
    fireEvent.click(projectTab(0));
    await settled(asked);
    await waitFor(() => expect(levelShown(covering())).toBe("workspace"));
    expect(within(covering()).queryByText(/has no workspace/)).toBeNull();
  }, 60_000);

  it("dismissed, says it again once Settings is shown again", async () => {
    const { asked, nameWorkspaces, planeChanged } = await aWindow(SHAPE, SETTINGS);
    nameWorkspaces(rootOf(1), []);
    await planeChanged(rootOf(1), "sidebar");
    const note = `${nameOf(1)} has no workspace. Showing the project's settings.`;
    act(() => showSettings({ level: "workspace", plane: rootOf(1), workspace: "w0" }));
    await settled(asked);
    expect(within(covering()).getByText(note)).toBeInTheDocument();
    // The level and the note agree: a workspace the project does not have is never shown.
    expect(levelShown(covering())).toBe("project");
    expect(editing()).toBe(`Project · ${nameOf(1)}`);

    await userEvent.click(within(covering()).getByRole("button", { name: "Dismiss" }));
    expect(within(covering()).queryByText(note)).toBeNull();

    fireEvent.click(within(covering()).getByRole("button", { name: "Done" }));
    await settled(asked);
    act(() => showSettings({ level: "workspace", plane: rootOf(1), workspace: "w0" }));
    await settled(asked);

    expect(within(covering()).getByText(note)).toBeInTheDocument();
  }, 60_000);
});

describe("a charter.toml that is not TOML", () => {
  it("still opens the raw group", async () => {
    shared.set(rootOf(0), {
      ...FILE("shared", "[plane\n"),
      parsed: false,
      refusals: [{ why: "charter.toml is not valid TOML", key: null }],
    });
    const { asked } = await aWindow(SHAPE, SETTINGS);
    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);

    await editAsToml("charter.toml");

    await holds("[plane\n");
  }, 60_000);
});
