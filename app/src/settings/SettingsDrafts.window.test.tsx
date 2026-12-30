// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  renderHook,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, nameOf, rootOf, settled, type Answers } from "../projectSwitch.testkit";
import { forgetRailMode, RAIL_MODE } from "../railMode";
import { stripNamed } from "../test-strips";
import { keepUnsaved, unsavedNow } from "../unsavedWork";
import { textOf, typeIn } from "../editor/typing.testkit";
import { forgetDrafts, showDraftEditor, useEditorAsked } from "./drafts";
import { forgetEntering } from "./entering";
import { forgetGroups } from "./links";
import { forgetRetries } from "./retry";
import { showSettings } from "./show";

/**
 * **A raw draft is never lost by moving around** (#10005, spec #9987 § Drafts, stories 58–64):
 * what is typed into Edit as TOML or Edit as JSON is kept by the window, by project and file,
 * through Done, a retarget and Back; it is unsaved work, so a quit, a project's close and a
 * workspace's removal ask about it, a move carries it, and it is marked where the project is
 * named. The window drawn whole, the core faked at its command boundary.
 */

vi.mock("../SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane" tabIndex={-1} aria-label={`chat ${session}`} />
  ),
}));

/** Whether the question about unsaved work cannot be drawn. */
const fault = vi.hoisted(() => ({ asking: false }));
vi.mock("../UnsavedWorkQuestion", async (original) => {
  const real = await original<typeof import("../UnsavedWorkQuestion")>();
  function UnsavedWorkQuestion(props: Parameters<typeof real.UnsavedWorkQuestion>[0]) {
    if (fault.asking) throw new Error("the question broke");
    return <real.UnsavedWorkQuestion {...props} />;
  }
  return { ...real, UnsavedWorkQuestion };
});

beforeEach(() => {
  fault.asking = false;
  forgetEntering();
  forgetGroups();
  forgetRetries();
  forgetDrafts();
});
afterEach(() => {
  cleanup();
  clearMocks();
  forgetRailMode();
  forgetDrafts();
  for (const one of unsavedNow()) keepUnsaved(one.key, undefined);
});

type File = {
  which: "shared" | "local";
  file: string;
  exists: boolean;
  text: string;
  refusals: never[];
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
beforeEach(() => shared.clear());

/** What the window sent the core with its words. */
type Sent = { cmd: string; args: Record<string, unknown> };

/** Settings files the core reads and writes as a real one would, each save kept in `sent`. */
function answers(sent: Sent[]): Answers {
  return {
    plane_readiness: () => ({ state: "notChecked", why: "No forge." }),
    project_settings: (given) => ({
      shared: shared.get(String(given.plane)) ?? FILE("shared"),
      local: FILE("local"),
    }),
    save_project_settings: (given) => {
      sent.push({ cmd: "save_project_settings", args: given });
      const change = given.change as { text: string };
      const file = FILE("shared", change.text);
      shared.set(String(given.plane), file);
      return { kind: "saved", file };
    },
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
    move_projects: (given) => {
      sent.push({ cmd: "move_projects", args: given });
      return null;
    },
    "plugin:event|emit_to": (given) => {
      sent.push({ cmd: "emit_to", args: given });
      return null;
    },
    quit: (given) => {
      sent.push({ cmd: "quit", args: given });
      return null;
    },
    quit_cancelled: (given) => {
      sent.push({ cmd: "quit_cancelled", args: given });
      return null;
    },
    close_plane: (given) => {
      sent.push({ cmd: "close_plane", args: given });
      return null;
    },
  };
}

const SHAPE = { projects: 2, chats: 1, workspaces: 2 };

const cover = () => screen.queryByRole("region", { name: "Settings" });
const covering = () => {
  const found = cover();
  if (found === null) throw new Error("Settings is not shown");
  return found;
};
const projectTab = (n: number) => {
  const tab = within(stripNamed("Projects"))
    .getAllByRole("tab")
    .find((one) => one.getAttribute("aria-label") === nameOf(n));
  if (tab === undefined) throw new Error(`no tab for ${nameOf(n)}`);
  return tab;
};
const editAs = (as: "TOML" | "JSON", name: string) =>
  userEvent.click(
    within(within(covering()).getByRole("navigation", { name: `Edit as ${as}` })).getByRole(
      "button",
      { name },
    ),
  );
const raw = (name: string, as: "TOML" | "JSON" = "TOML") =>
  within(covering()).findByRole("textbox", { name: `${name}, as ${as}` });
/** charter.toml's raw editor holds `text`. */
const holds = (text: string) =>
  waitFor(async () => expect(textOf(await raw("charter.toml"))).toBe(text));
const done = () => fireEvent.click(within(covering()).getByRole("button", { name: "Done" }));

/** Settings at the first project, with `typed` typed into its charter.toml. */
async function aDraft(asked: Parameters<typeof settled>[0], typed = "# mine\n") {
  act(() => showSettings({ level: "project", plane: rootOf(0) }));
  await settled(asked);
  await editAs("TOML", "charter.toml");
  typeIn(await raw("charter.toml"), typed);
  await holds(typed);
}

describe("a raw draft", () => {
  it("survives Done", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    await aDraft(asked);

    done();
    await settled(asked);
    expect(cover()).toBeNull();
    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await editAs("TOML", "charter.toml");

    await holds("# mine\n");
  }, 60_000);

  it("survives a retarget", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    await aDraft(asked);

    fireEvent.click(projectTab(1));
    await settled(asked);
    await editAs("TOML", "charter.toml");
    // The other project's file is its own, with no draft of the first's in it.
    await holds("");
    fireEvent.click(projectTab(0));
    await settled(asked);
    await editAs("TOML", "charter.toml");

    await holds("# mine\n");
  }, 60_000);

  it("survives Back", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    act(() =>
      showSettings({ level: "project", plane: rootOf(0), origin: { plane: rootOf(0), chat: 1 } }),
    );
    await settled(asked);
    await editAs("TOML", "charter.toml");
    typeIn(await raw("charter.toml"), "# mine\n");

    await userEvent.click(within(covering()).getByRole("button", { name: /^Back to / }));
    await settled(asked);
    expect(cover()).toBeNull();
    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await editAs("TOML", "charter.toml");

    await holds("# mine\n");
  }, 60_000);
});

/** The question about unsaved work, naming `name`. */
const question = (name = "charter.toml") =>
  screen.findByRole("alertdialog", { name: `Save your changes to ${name}?` });
const press = async (dialog: Promise<HTMLElement>, name: string) =>
  userEvent.click(within(await dialog).getByRole("button", { name }));
/** Runs the palette's row titled `title`. */
async function palette(title: string) {
  await userEvent.keyboard("{F2}");
  await screen.findByRole("dialog", { name: "Command palette" });
  await userEvent.keyboard(`${title}{Enter}`);
}
const sentOf = (sent: readonly Sent[], cmd: string) =>
  sent.filter((one) => one.cmd === cmd).map((one) => one.args);
/** A window whose quit has nothing to warn about, every save and quit kept in `sent`. */
const quitting = (sent: Sent[]): Answers => ({
  ...answers(sent),
  charter_windows: () => ["main"],
});

describe("a quit, with a raw draft not saved", () => {
  it("asks about it: Keep editing opens Settings at the editor, Save and leave saves it", async () => {
    const sent: Sent[] = [];
    const { asked, say } = await aWindow(SHAPE, quitting(sent));
    await aDraft(asked);
    done();
    await settled(asked);

    await say("quit-asked");
    await press(question(), "Keep editing");
    await settled(asked);
    expect(sentOf(sent, "quit_cancelled")).toHaveLength(1);
    // Settings is shown at the draft's editor, with the draft in it.
    await holds("# mine\n");

    await say("quit-asked");
    await press(question(), "Save and leave");
    await waitFor(() =>
      expect(sentOf(sent, "save_project_settings")).toEqual([
        expect.objectContaining({
          plane: rootOf(0),
          which: "shared",
          base: "",
          change: { kind: "raw", text: "# mine\n" },
        }),
      ]),
    );
    await waitFor(() => expect(unsavedNow()).toEqual([]));
  }, 60_000);

  it("keeps it, and shows it, when the question could not be drawn and is closed (#11011)", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    const sent: Sent[] = [];
    const { asked, say } = await aWindow(SHAPE, quitting(sent));
    await aDraft(asked);
    done();
    await settled(asked);
    fault.asking = true;

    await say("quit-asked");
    await press(screen.findByRole("dialog", { name: "This dialog hit an error" }), "Close");
    await settled(asked);

    expect(sentOf(sent, "quit_cancelled")).toHaveLength(1);
    expect(sentOf(sent, "quit")).toEqual([]);
    await holds("# mine\n");
    vi.restoreAllMocks();
  }, 60_000);

  it("on a file changed on disk under it, offers only Keep editing or Discard", async () => {
    const sent: Sent[] = [];
    const { asked, say } = await aWindow(SHAPE, quitting(sent));
    await aDraft(asked);
    done();
    await settled(asked);
    // Someone else wrote the file meanwhile.
    shared.set(rootOf(0), FILE("shared", "# theirs\n"));

    await say("quit-asked");
    const asking = await question();
    await waitFor(() => expect(asking).toHaveTextContent("changed on disk"));
    expect(
      within(asking)
        .getAllByRole("button")
        .map((one) => one.textContent),
    ).toEqual(["Keep editing", "Discard and leave"]);
  }, 60_000);

  it("run from the palette under Settings, asks over Settings, which stays", async () => {
    const sent: Sent[] = [];
    const { asked, say } = await aWindow(SHAPE, {
      ...quitting(sent),
      ask_to_quit: (given) => {
        sent.push({ cmd: "ask_to_quit", args: given });
        return null;
      },
    });
    await aDraft(asked);

    await palette("Quit purlis");
    await settled(asked);
    expect(sentOf(sent, "ask_to_quit")).toHaveLength(1);
    expect(cover()).not.toBeNull();
    await say("quit-asked");
    await press(question(), "Keep editing");
    await settled(asked);

    expect(cover()).not.toBeNull();
    await holds("# mine\n");
  }, 60_000);
});

describe("a project's close, with a raw draft not saved in it", () => {
  it("asks about it first: Keep editing keeps the project and the draft", async () => {
    const sent: Sent[] = [];
    const { asked } = await aWindow(SHAPE, answers(sent));
    await aDraft(asked);
    done();
    await settled(asked);

    fireEvent.contextMenu(projectTab(0));
    await userEvent.click(await screen.findByRole("menuitem", { name: /^Close/ }));
    await press(question(), "Keep editing");
    await settled(asked);

    expect(sentOf(sent, "close_plane")).toEqual([]);
    expect(projectTab(0)).toBeInTheDocument();
    await holds("# mine\n");
  }, 60_000);
});

describe("a workspace's removal", () => {
  it("asks about that workspace's draft first", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    act(() => showSettings({ level: "workspace", plane: rootOf(0), workspace: "w1" }));
    await settled(asked);
    await editAs("JSON", "workspace.json");
    typeIn(await raw("workspace.json", "JSON"), '{ "mine": true }\n');
    done();
    await settled(asked);

    await palette("Delete workspace w0");
    await settled(asked);
    // Another workspace's removal is not asked about it.
    expect(screen.queryByRole("alertdialog", { name: /^Save your changes/ })).toBeNull();
    await userEvent.keyboard("{Escape}");
    await settled(asked);

    await palette("Delete workspace w1");
    expect(await question("workspace.json of w1")).toBeInTheDocument();
  }, 60_000);
});

describe("a project's move to another window", () => {
  it("carries the draft along, unasked, to the window it arrives in", async () => {
    const sent: Sent[] = [];
    const { asked, say } = await aWindow(SHAPE, answers(sent));
    await aDraft(asked);

    await palette(`Move project ${nameOf(0)} to a new window`);
    await waitFor(() => expect(sentOf(sent, "move_projects")).toHaveLength(1));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    // The window it arrives in claims it, and is handed the draft.
    await say("unsaved-claim", { label: "window-1", plane: rootOf(0) });

    const handed = sentOf(sent, "emit_to").find((one) => one.event === "unsaved-handed");
    expect(handed?.target).toEqual(expect.objectContaining({ label: "window-1" }));
    expect(handed?.payload).toEqual([
      expect.objectContaining({
        kind: "settings-draft",
        plane: rootOf(0),
        data: expect.objectContaining({ draft: expect.objectContaining({ text: "# mine\n" }) }),
      }),
    ]);
  }, 60_000);
});

/** What a project or a file with a draft not saved says of it. */
const DRAFT_SAID = "a settings draft not saved";

describe("the draft mark", () => {
  it("is on the raw file's nav item, and only that file's", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    await aDraft(asked);

    const nav = within(covering()).getByRole("navigation", { name: "Edit as TOML" });
    expect(within(nav).getByRole("button", { name: "charter.toml" })).toHaveAccessibleDescription(
      DRAFT_SAID,
    );
    expect(
      within(nav).getByRole("button", { name: "charter.local.toml" }),
    ).not.toHaveAccessibleDescription(DRAFT_SAID);
  }, 60_000);

  it("is the rail icon's dot, with its words, on its project alone", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    await aDraft(asked);
    done();
    await settled(asked);

    expect(projectTab(0)).toHaveAccessibleDescription(expect.stringContaining(DRAFT_SAID));
    expect(projectTab(0).querySelector('[data-part="unsaved"]')).not.toBeNull();
    expect(projectTab(1)).not.toHaveAccessibleDescription(expect.stringContaining(DRAFT_SAID));
    expect(projectTab(1).querySelector('[data-part="unsaved"]')).toBeNull();
  }, 60_000);

  it("is on the project switcher's row, with the rail hidden", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    await aDraft(asked);
    done();
    await settled(asked);
    act(() => RAIL_MODE.set("auto"));
    await settled(asked);

    await userEvent.click(within(screen.getByTestId("title-bar")).getByTestId("title-project"));
    const projects = await screen.findByRole("listbox", { name: "Projects" });
    const row = (n: number) => within(projects).getByRole("option", { name: nameOf(n) });

    expect(row(0)).toHaveAccessibleDescription(expect.stringContaining(DRAFT_SAID));
    expect(row(0).querySelector('[data-part="unsaved"]')).not.toBeNull();
    expect(row(1)).not.toHaveAccessibleDescription(expect.stringContaining(DRAFT_SAID));
  }, 60_000);
});

describe("a file changed on disk under a draft kept by the window", () => {
  it("still offers Keep my edit, which Save then writes over the file", async () => {
    const sent: Sent[] = [];
    const { asked, planeChanged } = await aWindow(SHAPE, answers(sent));
    await aDraft(asked);
    done();
    await settled(asked);
    // Someone else wrote the file while Settings was not shown.
    shared.set(rootOf(0), FILE("shared", "# theirs\n"));
    await planeChanged(rootOf(0), "settings");

    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await editAs("TOML", "charter.toml");
    const disk = await within(covering()).findByRole("textbox", {
      name: "charter.toml, on disk now",
    });
    await waitFor(() => expect(textOf(disk)).toBe("# theirs\n"));
    await userEvent.click(within(covering()).getByRole("button", { name: "Keep my edit" }));
    await userEvent.click(within(covering()).getByRole("button", { name: "Save charter.toml" }));

    await waitFor(() =>
      expect(sentOf(sent, "save_project_settings")).toEqual([
        expect.objectContaining({ base: "# theirs\n", change: { kind: "raw", text: "# mine\n" } }),
      ]),
    );
    await waitFor(() => expect(unsavedNow()).toEqual([]));
  }, 60_000);

  it("still offers Discard, which takes up the file as it now is", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    await aDraft(asked);
    shared.set(rootOf(0), FILE("shared", "# theirs\n"));
    done();
    await settled(asked);

    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await editAs("TOML", "charter.toml");
    await within(covering()).findByRole("textbox", { name: "charter.toml, on disk now" });
    await userEvent.click(within(covering()).getByRole("button", { name: "Discard" }));

    await holds("# theirs\n");
    expect(unsavedNow()).toEqual([]);
  }, 60_000);
});

describe("an ask for a draft's editor", () => {
  it("that no editor matches is let go of, and opens nothing later", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    const { result } = renderHook(() => useEditorAsked());

    // A workspace the project does not have: Settings shows another target, with no such editor.
    act(() => showDraftEditor({ plane: rootOf(0), file: "workspace", workspace: "gone" }));
    await settled(asked);
    expect(cover()).not.toBeNull();

    await waitFor(() => expect(result.current).toBeUndefined(), { timeout: 10_000 });
  }, 60_000);
});
