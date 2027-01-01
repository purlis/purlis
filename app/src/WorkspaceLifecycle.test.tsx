// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render as renderBare,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { menuNames } from "./menus.testkit";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "./App";
import { forgetRepoClones } from "./repoClones";
import {
  chipName,
  openAllWorkspaces,
  showNotices,
  workspaceChips,
  workspaceInFront,
} from "./test-strips";
import { findOnCard, findResult, openChipCard } from "./actionResult.testkit";
import { keepUnsaved, unsavedNow, type UnsavedWork } from "./unsavedWork";
import { levelRadio } from "./settings/levels.testkit";

/**
 * Making a workspace and deleting one, from the window.
 *
 * **The delete is what these tests are for.** `charter workspace remove` refuses over work
 * that removing the workspace would discard (`wscmd::work_at_risk`), and that guard runs
 * inside the command. So what has to be true of the window is narrow and checkable:
 *
 * - the only thing it ever calls is `workspace_remove`;
 * - the first press discards nothing (`discard: null`), always;
 * - a refusal is shown in the core's own words, and **nothing is deleted**;
 * - forcing is a second press on a button that did not exist before the refusal, and it names
 *   what it is about to discard.
 *
 * Against the whole app rather than the dialog alone, because the claim is about the path from
 * a right-click on a strip to an IPC call, and a test of the dialog in isolation would leave
 * every step of that path unasserted.
 */

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

afterEach(() => {
  cleanup();
  clearMocks();
  forgetRepoClones();
  for (const one of unsavedNow()) keepUnsaved(one.key, undefined);
});

const PLANE = "/home/dev/plane";

/** One thing the guard found, as `wscmd::AtRisk` crosses the wire. */
type Risk = { what: string; said: string };

/** `wscmd::remove`'s refusal, built from a list exactly as the core builds it. */
const refusalOver = (risky: readonly Risk[]) =>
  `Refusing to remove 'alpha' — this would discard work: ${risky
    .map((risk) => risk.said)
    .join("; ")}. Push/commit first, or pass --force.`;

/** The refusal the core gives when a clone in the workspace has uncommitted work. */
const REFUSED = refusalOver([{ what: "svc", said: "svc: uncommitted changes" }]);

/**
 * The core, with a plane of two workspaces and a workspace verb that answers as charter does.
 *
 * `remove` refuses unless it is forced, exactly as `wscmd::remove` refuses: the point of these
 * tests is what the WINDOW does with that refusal, so the mock has to give one.
 *
 * **It refuses with a `Refused`, which is the sentence AND the list it refused on**
 * (charter-app#182). `refusesOver` is what the guard finds at the moment of the delete, and it
 * defaults to the preview's list because usually nothing moved — the test that matters is the
 * one where it did.
 */
function core(
  over: {
    atRisk?: Risk[];
    refuses?: boolean;
    refusesOver?: Risk[];
    /** The plane's workspaces; none is a plane nobody has made one in yet. */
    workspaces?: string[];
    /** A forge the operator is not logged in to, as CI's machines are. */
    loggedOut?: boolean;
    /** Repos whose clone fails, with the core's sentence. */
    cloneFails?: Record<string, string>;
    /** Repos whose clone answers ok while the workspace's panels still list them as absent. */
    stillAbsent?: string[];
    /** The core's sentence `workspace_starts_fresh` answers with. */
    startsFresh?: string;
    /** What the record kept of each workspace's narrowing (`reopened_focuses`, N1). */
    kept?: { workspace: string; repo: string; piece: string | null }[];
    /** `pin_workspace` answers only once this settles, and the store holds what it pinned:
     *  for a disk watcher's read that lands before the pin does (#1926). */
    pinLands?: Promise<void>;
    /** `workspace_create` answers only once this settles, its folder already made: for a
     *  watcher's read that lands while the make is under way (#1926). */
    createLands?: Promise<void>;
  } = {},
) {
  const asked: { cmd: string; args: Record<string, unknown> }[] = [];
  const atRisk = over.atRisk ?? [{ what: "svc", said: "svc: uncommitted changes" }];
  const refuses = over.refuses ?? true;
  const refusesOver = over.refusesOver ?? atRisk;
  const gone: string[] = [];
  const made: string[] = [];
  const pinned = ["beta"];
  const answer = async (cmd: string, args: unknown) => {
    const got = (args ?? {}) as Record<string, unknown>;
    asked.push({ cmd, args: got });
    if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
    if (cmd === "opened_chats") return [];
    if (cmd === "chats_that_would_not_start") return [];
    if (cmd === "running_sessions") return [];
    if (cmd === "chat_states") return [];
    // beta is pinned, so it is on the strip beside alpha, the workspace you are in: the strip
    // draws what is pinned and the one you are in (ADR 0054). alpha is left unpinned so its
    // own menu offers to pin it.
    if (cmd === "plane_pins")
      return {
        project: false,
        workspaces: pinned.filter((name) => !gone.includes(name)),
        missing: [],
      };
    if (cmd === "pin_workspace" && over.pinLands !== undefined) {
      await over.pinLands;
      if (got.pinned === true) pinned.push(String(got.workspace));
      return null;
    }
    if (cmd === "plane_sidebar")
      return {
        root: PLANE,
        personas: ["steward"],
        persona: "steward",
        unfiled: [],
        workspaces: [...(over.workspaces ?? ["alpha", "beta"]), ...made]
          .filter((name) => !gone.includes(name))
          .map((name) => ({
            name,
            path: `${PLANE}/workspaces/${name}`,
            vision: "",
            todos: [],
            chats: [],
          })),
      };
    if (cmd === "workspace_at_risk") return atRisk;
    if (cmd === "project_extensions") return { extensions: [], local_left_out: null };
    if (cmd === "extensions_on") return [];
    if (cmd === "workspace_settings")
      return {
        workspace: got.workspace,
        file: `workspaces/${String(got.workspace)}/workspace.json`,
        exists: true,
        text: "{}\n",
        refusals: [],
        parsed: true,
        fields: [],
        live: false,
      };
    if (cmd === "workspace_remove") {
      if (refuses && got.discard === null)
        throw { said: refusalOver(refusesOver), at_risk: refusesOver };
      gone.push(String(got.workspace));
      return [`✓ Removed workspace '${String(got.workspace)}' and its clones.`];
    }
    if (cmd === "reachable_repos")
      return {
        repos: [
          { name: "api", path: "acme/api", description: "" },
          { name: "web", path: "acme/web", description: "" },
        ],
        trouble: over.loggedOut
          ? ["gh is not authenticated for github.com. Run: gh auth login"]
          : [],
      };
    if (cmd === "take_repos") return null;
    if (cmd === "workspace_repos")
      return { workspace: got.workspace, repos: [{ name: "api" }], cache_refused: null };
    if (cmd === "drop_repo")
      throw {
        said: "Refusing to remove 'api' — this would discard work: api: uncommitted changes. Push or commit first.",
        at_risk: [{ what: "api", said: "api: uncommitted changes" }],
      };
    if (cmd === "workspace_panels" && over.stillAbsent)
      return {
        workspace: got.workspace,
        repos: [],
        paths: {},
        absent: over.stillAbsent,
        refused: [],
        todos: [],
        todos_refused: null,
        personas: ["steward"],
        persona: "steward",
        sessions: [],
        contributed: [],
      };
    if (cmd === "clone_repo") {
      const fails = over.cloneFails?.[String(got.repo)];
      if (fails !== undefined) throw fails;
      return [`✓ ${String(got.repo)} cloned`];
    }
    if (cmd === "workspace_starts_fresh") return over.startsFresh ?? null;
    if (cmd === "reopened_focuses") return over.kept ?? [];
    if (cmd === "branch_ahead_behind") return { ahead: 0, behind: 0, base: "main" };
    if (cmd === "workspace_rename") {
      const name = String(got.name);
      if (name === "beta")
        throw "workspace 'beta' already exists — pick another name or remove it first.";
      gone.push(String(got.workspace));
      made.push(name);
      return [`✓ Renamed workspace '${String(got.workspace)}' to '${name}'.`];
    }
    if (cmd === "workspace_vision") {
      if (String(got.vision).startsWith("##"))
        throw "a line of a vision starts with `## `, which would start a section of its own in workspace.md: nothing was written";
      return `${String(got.workspace)} has a vision now.`;
    }
    if (cmd === "workspace_create") {
      const name = String(got.name);
      if (name.includes("/"))
        throw `invalid workspace name '${name}' (use letters, digits, '.', '_', '-'; must not start with a dot)`;
      // Made, so the plane lists it when it is read again, as the core's does.
      made.push(name);
      await over.createLands;
      const ready = `✓ Workspace '${name}' ready (LOCAL) → workspaces/${name}/`;
      // As `wscmd/create.rs` says it with no vision: a line written for an agent (#3344).
      return got.vision == null
        ? [
            ready,
            '⬢ No vision yet — ask the developer what this workspace is for, then record it: purlis workspace vision "<the goal>"',
          ]
        : [ready];
    }
    return null;
  };
  mockIPC(answer, {
    shouldMockEvents: over.pinLands !== undefined || over.createLands !== undefined,
  });
  return { asked, calls: (cmd: string) => asked.filter((one) => one.cmd === cmd) };
}

/** The workspaces, as the title bar's chips list them (#2916): the pins, then the one you are
 *  in when it is not pinned. */
const strip = () => workspaceChips().map(chipName);

/** Right-clicks a workspace's chip in the title bar and waits for charter's own menu. */
async function menuOn(workspace: string) {
  const chip = workspaceChips().find((one) => chipName(one) === workspace);
  if (!chip) throw new Error(`no ${workspace} in the title bar; it lists ${strip().join(", ")}`);
  fireEvent.contextMenu(chip);
  return await screen.findByRole("menu");
}

/** Opens the delete dialog for one workspace, through the menu an operator would use. */
async function askToDelete(workspace: string) {
  await menuOn(workspace);
  await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
  return await screen.findByRole("alertdialog");
}

async function settled() {
  // beta pinned, then alpha, the workspace you are in (ADR 0054).
  await waitFor(() => expect(strip()).toEqual(["beta", "alpha"]));
}

describe("deleting a workspace", () => {
  it("asks first about the unsaved work a save writes into it (#3929)", async () => {
    const { calls } = core();
    render(<App />);
    await settled();
    const deploy: UnsavedWork = {
      key: "deploy",
      plane: PLANE,
      view: { from: null, view: "skill-studio", key: "" },
      workspace: "alpha",
      name: "deploy",
      save: vi.fn(() => Promise.resolve(undefined)),
      discard: vi.fn(() => keepUnsaved("deploy", undefined)),
      kind: "test",
      handOver: () => null,
    };
    keepUnsaved("deploy", deploy);

    const asked = await askToDelete("alpha");
    expect(asked).toHaveAccessibleName("Save your changes to deploy?");
    expect(calls("workspace_at_risk")).toEqual([]);
    await userEvent.click(within(asked).getByRole("button", { name: "Discard and leave" }));

    // Then the removal's own question, which deletes nothing until it is answered: the work
    // goes only with the workspace.
    expect(deploy.discard).not.toHaveBeenCalled();
    await waitFor(() => expect(calls("workspace_at_risk")).toHaveLength(1));
    expect(await screen.findByRole("alertdialog")).not.toHaveAccessibleName(
      "Save your changes to deploy?",
    );
    expect(calls("workspace_remove")).toEqual([]);
  });

  it("is reached from the workspace tab's own menu, which the operator asked for", async () => {
    core();
    render(<App />);
    await settled();

    const menu = await menuOn("alpha");

    // Short verbs, about the workspace the menu names once. alpha is focused, so there is no
    // Focus row, which could only say so.
    expect(menu).toHaveAccessibleName("Workspace alpha");
    expect(menuNames()).toEqual([
      "Pinned",
      "Settings…",
      "Make live…",
      "Rename…",
      "New shell",
      "New workspace…",
      "Delete",
    ]);
  });

  it("shows what purlis would discard before anything is pressed", async () => {
    // The preview is `workspace_at_risk`, which is the core's own guard read for drawing. The
    // sentences are charter's, not the window's.
    const { calls } = core();
    render(<App />);
    await settled();

    await askToDelete("alpha");

    expect(calls("workspace_at_risk")[0].args).toMatchObject({
      plane: PLANE,
      workspace: "alpha",
    });
    expect(await screen.findByText("svc: uncommitted changes")).toBeInTheDocument();
  });

  it("never forces on the first press, and offers no way to", async () => {
    const { calls } = core();
    render(<App />);
    await settled();
    const dialog = await askToDelete("alpha");
    await screen.findByText("svc: uncommitted changes");

    // The only answer on screen is the one that does not force.
    expect(
      within(dialog)
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual(["Cancel", "Delete workspace"]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Delete workspace" }));

    expect(calls("workspace_remove").map((one) => one.args)).toEqual([
      { plane: PLANE, workspace: "alpha", discard: null },
    ]);
  });

  it("shows the core's refusal word for word, and deletes nothing", async () => {
    const { calls } = core();
    render(<App />);
    await settled();
    const dialog = await askToDelete("alpha");
    await screen.findByText("svc: uncommitted changes");

    await userEvent.click(within(dialog).getByRole("button", { name: "Delete workspace" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(REFUSED);
    // One call, and it was the one that asked the core to refuse.
    expect(calls("workspace_remove")).toHaveLength(1);
    // The strip is only reachable once the dialog is answered: the dialog family's alert
    // dialog, a React Aria modal, makes the rest of the window inert (`ariaHideOutside`, or
    // `aria-hidden` where the engine has no `inert`), which is the surface behaving correctly
    // (`docs/ui-primitives.md`). Cancelled, the workspace is still there.
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(strip()).toEqual(["beta", "alpha"]);
  });

  it("only then offers to force, and the button names what it discards", async () => {
    const { calls } = core();
    render(<App />);
    await settled();
    const dialog = await askToDelete("alpha");
    await screen.findByText("svc: uncommitted changes");
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete workspace" }));
    await within(dialog).findByRole("alert");

    const force = within(dialog).getByRole("button", {
      name: "Delete it anyway, discarding the work in svc",
    });
    // And the answer that does not force has gone: a dialog offering both is offering to
    // force to somebody who has read nothing.
    expect(within(dialog).queryByRole("button", { name: "Delete workspace" })).toBeNull();

    await userEvent.click(force);

    // The second answer carries the list it was given to, so the core can tell what came since.
    expect(calls("workspace_remove").map((one) => one.args.discard)).toEqual([
      null,
      ["svc: uncommitted changes"],
    ]);
    await vi.waitFor(() => expect(strip()).toEqual(["beta"]));
  });

  it("lists every line about one repo, and the button names that repo once", async () => {
    core({
      refusesOver: [
        { what: "svc", said: "svc: uncommitted changes" },
        { what: "svc", said: "svc: 3 commits on fix-login that no remote branch here has" },
        { what: "lib", said: "lib: 2 stashes" },
      ],
    });
    render(<App />);
    await settled();
    const dialog = await askToDelete("alpha");
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete workspace" }));
    await within(dialog).findByRole("alert");

    expect(
      within(within(dialog).getByTestId("at-risk"))
        .getAllByRole("listitem")
        .map((row) => row.textContent),
    ).toEqual([
      "svc: uncommitted changes",
      "svc: 3 commits on fix-login that no remote branch here has",
      "lib: 2 stashes",
    ]);
    within(dialog).getByRole("button", {
      name: "Delete it anyway, discarding the work in 2: svc, lib",
    });
  });

  /**
   * **charter-app#182: the force button's words and the refusal's words are one reading.**
   *
   * The workspace moves while the dialog is up — `lib` goes dirty after the preview and before
   * the press — so the core refuses over two clones where the preview saw one. Before this, the
   * button was drawn from the preview: it offered to discard *the work in svc* directly beneath
   * a sentence saying the delete would discard svc **and** lib. Two descriptions of one act
   * that do not agree, at the moment somebody is deciding whether to throw work away.
   *
   * Nothing was ever wrongly deleted, and this test does not claim otherwise: the core's own
   * read decides and always did. What is asserted is that the surface asking for consent
   * describes the state the refusal was made against.
   */
  it("names what the core refused on, not what the preview saw, when they differ", async () => {
    const dirtied = [
      { what: "svc", said: "svc: uncommitted changes" },
      { what: "lib", said: "lib: 2 unpushed commits" },
    ];
    const { calls } = core({
      atRisk: [{ what: "svc", said: "svc: uncommitted changes" }],
      refusesOver: dirtied,
    });
    render(<App />);
    await settled();
    const dialog = await askToDelete("alpha");
    // The preview, which is the older reading and is drawn as one.
    await screen.findByText("svc: uncommitted changes");
    expect(within(dialog).queryByText("lib: 2 unpushed commits")).toBeNull();

    await userEvent.click(within(dialog).getByRole("button", { name: "Delete workspace" }));

    // The refusal, verbatim, and the list under "What purlis would discard" is now ITS list.
    const refusal = await within(dialog).findByRole("alert");
    expect(refusal).toHaveTextContent(refusalOver(dirtied));
    expect(
      within(within(dialog).getByTestId("at-risk"))
        .getAllByRole("listitem")
        .map((row) => row.textContent),
    ).toEqual(["svc: uncommitted changes", "lib: 2 unpushed commits"]);
    // And the button names the same two, in the same order, from the same list.
    within(dialog).getByRole("button", {
      name: "Delete it anyway, discarding the work in 2: svc, lib",
    });
    // The preview's own line about the earlier reading is gone with it: a dialog cannot say
    // "purlis found no uncommitted work" above a refusal listing two dirty clones.
    expect(calls("workspace_at_risk")).toHaveLength(1);
  });

  /**
   * **A refusal `--force` cannot get past is not offered a force button.**
   *
   * The guard refuses only when it found something, so a refusal carrying nothing is one of
   * the core's other exits — a name that is not a workspace, a `workspaces/<ws>` that links out
   * of the plane, a `remove_dir_all` that failed. `--force` reaches none of them, and a button
   * saying "Delete it anyway" beside one would be a promise the next press cannot keep. This
   * shape only became tellable when the refusal started carrying its list (#182).
   */
  it("offers no way to force past a refusal that forcing cannot reach", async () => {
    core({ refusesOver: [] });
    render(<App />);
    await settled();
    const dialog = await askToDelete("alpha");
    await screen.findByText("svc: uncommitted changes");

    await userEvent.click(within(dialog).getByRole("button", { name: "Delete workspace" }));
    await within(dialog).findByRole("alert");

    expect(
      within(dialog)
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual(["Cancel", "Delete workspace"]);
  });

  it("deletes nothing when the dialog is cancelled", async () => {
    const { calls } = core();
    render(<App />);
    await settled();
    const dialog = await askToDelete("alpha");

    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));

    expect(calls("workspace_remove")).toEqual([]);
    expect(strip()).toEqual(["beta", "alpha"]);
  });

  it("goes through workspace_remove and never through anything else", async () => {
    // The guard is INSIDE `wscmd::remove`. A window that reached a lower-level call would be
    // past it, which is the worst defect available here — so the whole IPC transcript of a
    // delete is asserted, not just the call that was expected.
    const { asked } = core({ refuses: false });
    render(<App />);
    await settled();
    const dialog = await askToDelete("alpha");
    const before = asked.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete workspace" }));
    await vi.waitFor(() => expect(strip()).toEqual(["beta"]));

    // Everything else the delete sets off is the window reading the plane again: the sidebar,
    // this operator's pins, and the two the three regions share for whatever workspace the
    // window lands on afterwards — and what that workspace has on (charter-app#280). None of
    // them writes anything.
    const READS = [
      "extensions_on",
      // The workspace in front changed, and its theme is a layer of what the window draws
      // (charter-app#281).
      "project_theme_drawn",
      // And so is the icon theme its file trees draw (FM-3).
      "project_icons_drawn",
      // And so are the badges and repo columns its extensions show (charter-app#340).
      "extension_facts",
      "plane_sidebar",
      // The chats' finished tasks are read whenever the sidebar is (#1485): a read of the
      // dispatch records.
      "finished_tasks",
      "plane_pins",
      "workspace_panels",
      "workspace_repos",
      // The title bar's save indicator counts the workspace in front's repos in
      // (charter-app#299): a read of git and the save journal.
      "workspace_saving",
      "alerts_everywhere",
      "window_holds_planes",
      // The workspaces changed, so what each subject is offered to curate is asked again
      // (ADR 0061): a read of the plane.
      "curation_offers",
      // And so are the memory stores a memory's Move can go to (#1190): a read of the plane.
      "memory_scopes",
      // With no workspace focused, the project root's panels, whose Personas the Personas view
      // draws then (#1686): a read of the plane.
      "plane_root_panels",
      // And the project's own files, which Explorer lists there (issue 1916): a read of one
      // folder, and the watch that says when it moves.
      "plane_tree",
      "files_watch",
      // And the workspace landed on draws its own folder there (#5375): a read of one folder.
      "workspace_tree",
      // The workspace in front changed, so the theme it draws is asked of the core's theme
      // engine again (#2320): a read, from the survey the core keeps.
      "theme_in_force",
      // And your own theme, read ahead for Settings (#10250): a read that watches nothing.
      "theme_in_force_at",
      // And the workspace landed on has its in-plane theme pick mapped into the person's
      // choices once (#2323): it writes machine config only where there is a pick to copy, and
      // this plane picks none.
      "theme_levels_adopt",
      // The workspace landed on draws its pinned artifacts on the left bar (#5952): a read of its
      // pins file, and a listener for another window's change to them (#5953), which writes
      // nothing.
      "artifact_pins",
      "plugin:event|listen",
      "plugin:event|unlisten",
    ];
    // One write besides: the window tells the core its tabs whenever they change (#4751), and
    // the delete changed them, as the strip it lands on keeps one empty tab (#4758). That is
    // the window's own record, and nothing on the plane.
    const during = asked.slice(before).map((one) => one.cmd);
    expect(during.filter((cmd) => !READS.includes(cmd) && cmd !== "window_layout")).toEqual([
      "workspace_remove",
    ]);
  });

  it("says what the core said when it worked", async () => {
    core({ refuses: false });
    render(<App />);
    await settled();
    const dialog = await askToDelete("alpha");

    await userEvent.click(within(dialog).getByRole("button", { name: "Delete workspace" }));

    expect(await findResult("✓ Removed workspace 'alpha' and its clones.")).toBeInTheDocument();
  });
});

describe("making a workspace", () => {
  async function askToCreate() {
    await menuOn("alpha");
    await userEvent.click(screen.getByRole("menuitem", { name: "New workspace…" }));
    return await screen.findByRole("dialog");
  }

  it("is reached from the title bar's ⌄, as its last row (R108)", async () => {
    // charter-app#193, the operator: *"also no new workspace button in workspaces tab — it
    // should be like projects tabs buttons"*. `workspace.create` has been a catalogue row
    // since #172, with the dialog behind it — the palette runs it and the tab's menu lists
    // it — and the one strip that is entirely about workspaces had no way to run it.
    const { calls } = core();
    render(<App />);
    await settled();

    // The last row of the title bar's ⌄ (#2916, R108), where every workspace is listed.
    const plus = within(await openAllWorkspaces()).getByRole("option", { name: "New workspace…" });
    await userEvent.click(plus);
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Name"), "gamma");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create workspace" }));

    // The same command the menu's row sends, because it is the same row.
    expect(calls("workspace_create").map((one) => one.args)).toEqual([
      { plane: PLANE, name: "gamma", vision: null, live: false },
    ]);
  });

  it("is reached from the same menu, and asks for the name and the vision", async () => {
    const { calls } = core();
    render(<App />);
    await settled();
    const dialog = await askToCreate();

    await userEvent.type(within(dialog).getByLabelText("Name"), "gamma");
    await userEvent.type(within(dialog).getByLabelText("What it is for (optional)"), "ship it");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create workspace" }));

    expect(calls("workspace_create").map((one) => one.args)).toEqual([
      { plane: PLANE, name: "gamma", vision: "ship it", live: false },
    ]);
  });

  it("sends no vision when the box was left empty", async () => {
    // An empty box is no vision, not a vision that is empty — the core would otherwise write
    // an empty `## Vision` and read it back as one that had been recorded.
    const { calls } = core();
    render(<App />);
    await settled();
    const dialog = await askToCreate();

    await userEvent.type(within(dialog).getByLabelText("Name"), "gamma");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create workspace" }));

    expect(calls("workspace_create")[0].args.vision).toBeNull();
  });

  it("cannot be answered with nothing", async () => {
    core();
    render(<App />);
    await settled();
    const dialog = await askToCreate();

    expect(within(dialog).getByRole("button", { name: "Create workspace" })).toBeDisabled();
  });

  it("shows the core's refusal about a name, in the dialog, and stays open", async () => {
    // The window validates no name of its own: `workspace_create` runs `wscmd::ensure`, which
    // is where `contain::workspace_name_ok` is. A second alphabet here would drift.
    // Logged out of the forge, as CI is: the picker's note about that is not the refusal.
    core({ loggedOut: true });
    render(<App />);
    await settled();
    const dialog = await askToCreate();

    await userEvent.type(within(dialog).getByLabelText("Name"), "../escape");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create workspace" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "invalid workspace name '../escape'",
    );
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("reads the plane again rather than writing the new workspace into its own copy", async () => {
    const { calls } = core();
    render(<App />);
    await settled();
    const before = calls("plane_sidebar").length;
    const dialog = await askToCreate();

    await userEvent.type(within(dialog).getByLabelText("Name"), "gamma");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create workspace" }));

    await vi.waitFor(() => expect(calls("plane_sidebar").length).toBeGreaterThan(before));
  });

  it("draws the new workspace pinned when the disk watcher's read lands before its pin (#1926)", async () => {
    // The window hears of a made workspace twice: the watcher's read of the plane and the pin
    // `makeWorkspace` asks the store for. Here the read comes first and the pin's answer waits,
    // so a window that waits for the store would draw gamma unpinned, or not at all, until it
    // lands: the flash ADR 0054's strip must not have.
    let land = () => {};
    const pinLands = new Promise<void>((settle) => (land = settle));
    const { calls } = core({ pinLands });
    render(<App />);
    await settled();
    const dialog = await askToCreate();
    await userEvent.type(within(dialog).getByLabelText("Name"), "gamma");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create workspace" }));
    await vi.waitFor(() => expect(calls("pin_workspace")).toHaveLength(1));

    const read = calls("plane_sidebar").length;
    await act(() =>
      emit("plane-changed", {
        plane: PLANE,
        changes: [{ kind: "workspaces", workspace: "gamma", persona: null, path: "" }],
        answers: [{ answer: "sidebar" }],
      }),
    );
    await vi.waitFor(() => expect(calls("plane_sidebar").length).toBeGreaterThan(read));

    // Pinned from the moment it is made: among the pins, never the dashed chip that offers one.
    await waitFor(() => expect(strip()).toEqual(["beta", "gamma", "alpha"]));
    expect(screen.queryByRole("button", { name: "Pin gamma" })).toBeNull();

    land();
    await waitFor(() => expect(workspaceInFront()).toBe("gamma"));
    expect(strip()).toEqual(["beta", "gamma"]);
  });
  it("draws the new workspace pinned when the disk watcher's read lands while it is being made (#1926)", async () => {
    // Its folder is on disk before `workspace_create` answers: a LIVE make is long enough for
    // the watcher's read to land in between.
    let land = () => {};
    const createLands = new Promise<void>((settle) => (land = settle));
    const { calls } = core({ createLands });
    render(<App />);
    await settled();
    const dialog = await askToCreate();
    await userEvent.type(within(dialog).getByLabelText("Name"), "gamma");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create workspace" }));
    await vi.waitFor(() => expect(calls("workspace_create")).toHaveLength(1));

    const read = calls("plane_sidebar").length;
    await act(() =>
      emit("plane-changed", {
        plane: PLANE,
        changes: [{ kind: "workspaces", workspace: "gamma", persona: null, path: "" }],
        answers: [{ answer: "sidebar" }],
      }),
    );
    await vi.waitFor(() => expect(calls("plane_sidebar").length).toBeGreaterThan(read));
    await waitFor(() => expect(strip()).toEqual(["beta", "gamma", "alpha"]));

    land();
    await waitFor(() => expect(workspaceInFront()).toBe("gamma"));
  });

  it("lets go of a name it held as pinned when the make is refused (#1926)", async () => {
    core({ loggedOut: true });
    render(<App />);
    await settled();
    const dialog = await askToCreate();
    await userEvent.type(within(dialog).getByLabelText("Name"), "a/b");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create workspace" }));
    await within(dialog).findByRole("alert");

    expect(strip()).toEqual(["beta", "alpha"]);
  });
});

describe("a plane with no workspace yet", () => {
  it("offers to create one in the middle of the window, and keeps the strip's `+`", async () => {
    // The first workspace could be made only from the palette: the strip and its `+` were
    // drawn only once a workspace existed, and the empty window offered a chat.
    const { calls } = core({ workspaces: [] });
    render(<App />);

    // The one empty pane (#4758), which says so and offers Create a workspace first.
    const empty = await screen.findByTestId("empty-pane");
    expect(empty).toHaveTextContent("No workspaces yet");
    // And New workspace…, the last row of the title bar's ⌄ (#2916, R108).
    expect(
      within(await openAllWorkspaces()).getByRole("option", { name: "New workspace…" }),
    ).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");

    await userEvent.click(within(empty).getByRole("button", { name: "Create a workspace" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Name"), "first");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create workspace" }));

    expect(calls("workspace_create").map((one) => one.args.name)).toEqual(["first"]);
  });
});

/** The card the new workspace's ready notice hangs from its chip on (#3648), opened by its dot's
 *  press: no card comes by itself (#6004). */
const readyCard = () => openChipCard("gamma");

describe("picking a new workspace's repos (ADR 0055)", () => {
  async function createWithRepos(repos: string[]) {
    await menuOn("alpha");
    await userEvent.click(screen.getByRole("menuitem", { name: "New workspace…" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Name"), "gamma");
    for (const repo of repos)
      await userEvent.click(await within(dialog).findByRole("checkbox", { name: repo }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Create workspace" }));
  }

  it("makes the workspace first, then clones each picked repo in turn", async () => {
    const { asked } = core();
    render(<App />);
    await settled();

    await createWithRepos(["web", "api"]);

    await vi.waitFor(() =>
      expect(
        asked
          .filter((one) => ["workspace_create", "take_repos", "clone_repo"].includes(one.cmd))
          .map((one) => [one.cmd, one.args.repos ?? one.args.repo ?? one.args.name]),
      ).toEqual([
        ["workspace_create", "gamma"],
        ["take_repos", ["api", "web"]],
        ["clone_repo", "api"],
        ["clone_repo", "web"],
      ]),
    );
    // On the new workspace's chip's card, where its clone counted (#3649).
    expect(await findOnCard("gamma", "Cloned 2 repos")).toHaveTextContent("api, web into gamma.");
  });

  it("says a workspace made in plain words on its chip's card, kept under Results (#3344, #3648)", async () => {
    core();
    render(<App />);
    await settled();

    await createWithRepos([]);

    const notice = await readyCard();
    expect(notice).toHaveTextContent("Workspace gamma is ready");
    expect(notice).toHaveTextContent(
      "It has no vision yet. Add one so its chats know what it is for.",
    );
    // The core's lines are behind Details, and the one written for an agent is never shown.
    expect(notice).not.toHaveTextContent("ask the developer");
    await userEvent.click(within(notice).getByRole("button", { name: "Details" }));
    expect(notice).toHaveTextContent("✓ Workspace 'gamma' ready (LOCAL) → workspaces/gamma/");
    expect(document.body).not.toHaveTextContent("ask the developer");
    // Making it opened it, so nothing offers to open it (#3648).
    expect(within(notice).queryByRole("button", { name: "Open gamma" })).toBeNull();
    // Kept under Results in the Inbox's Notices, with the same ways on.
    await showNotices();
    const results = await screen.findByRole("region", { name: "Results" });
    expect(within(results).getByText("Workspace gamma is ready")).toBeInTheDocument();
    expect(within(results).getByRole("button", { name: "Add a vision" })).toBeInTheDocument();
    // Nothing of it stands at the top of the content (#3648).
    expect(document.querySelector(".window-work > .action-result")).toBeNull();
  });

  it("says a result in one live region, with no card up, though Results and its card list it too (#3344, #6004)", async () => {
    core();
    render(<App />);
    await settled();

    await createWithRepos([]);
    const saying = () =>
      [...document.querySelectorAll('[role="status"]')].filter((one) =>
        one.textContent?.includes("Workspace gamma is ready"),
      );
    // No card comes by itself: the window's own line says it, unseen.
    await waitFor(() => expect(saying()).toHaveLength(1));
    expect(saying()[0]).toHaveAttribute("data-testid", "said-aloud");
    expect(screen.queryByRole("region", { name: "Notices for gamma" })).toBeNull();
    // Its card, opened by the dot's press, and Results say nothing again.
    await readyCard();
    await showNotices();
    await screen.findByRole("region", { name: "Results" });
    expect(saying()).toHaveLength(1);
  });

  it("adds a vision from the notice, through the core, and says it was recorded (#3344)", async () => {
    const { calls } = core();
    render(<App />);
    await settled();

    await createWithRepos([]);
    await userEvent.click(within(await readyCard()).getByRole("button", { name: "Add a vision" }));
    const dialog = await screen.findByRole("dialog", { name: "Add a vision for gamma" });
    await userEvent.type(within(dialog).getByRole("textbox"), "Keep the CI green");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save vision" }));

    expect(await findResult("gamma has a vision now.")).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "Add a vision for gamma" })).toBeNull();
    expect(calls("workspace_vision").map((one) => one.args)).toEqual([
      expect.objectContaining({ workspace: "gamma", vision: "Keep the CI green" }),
    ]);
  });

  it("keeps a refused vision in the dialog, in the core's words (#3344)", async () => {
    core();
    render(<App />);
    await settled();

    await createWithRepos([]);
    await userEvent.click(within(await readyCard()).getByRole("button", { name: "Add a vision" }));
    const dialog = await screen.findByRole("dialog", { name: "Add a vision for gamma" });
    await userEvent.type(within(dialog).getByRole("textbox"), "## Not a vision");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save vision" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(/nothing was written/);
    expect(within(dialog).getByRole("textbox")).toHaveValue("## Not a vision");
  });

  it("dismisses a workspace's card with Esc while the keyboard is in it (#3648)", async () => {
    core();
    render(<App />);
    await settled();

    await createWithRepos([]);
    within(await readyCard())
      .getByRole("button", { name: "Add a vision" })
      .focus();
    await userEvent.keyboard("{Escape}");
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "Notices for gamma" })).toBeNull(),
    );
  });

  it("says which repo did not clone, in the core's words, and clones the rest", async () => {
    const { calls } = core({ cloneFails: { api: "api: clone failed — no access." } });
    render(<App />);
    await settled();

    await createWithRepos(["api", "web"]);

    expect(await findOnCard("gamma", /Could not clone api into gamma/)).toHaveTextContent(
      "api: clone failed — no access.",
    );
    expect(calls("clone_repo").map((one) => one.args.repo)).toEqual(["api", "web"]);
  });

  it("says a clone charter cannot see in the workspace failed, rather than that it cloned (V91b)", async () => {
    core({ stillAbsent: ["api"] });
    render(<App />);
    await settled();

    await createWithRepos(["api"]);

    expect(await findOnCard("gamma", /Could not clone api into gamma/)).toHaveTextContent(
      "api was cloned, but purlis does not see it in gamma. purlis said: ✓ api cloned",
    );
  });

  it("clones nothing when nothing was picked", async () => {
    const { calls } = core();
    render(<App />);
    await settled();

    await createWithRepos([]);

    await vi.waitFor(() => expect(calls("workspace_create")).toHaveLength(1));
    expect(calls("take_repos")).toEqual([]);
    expect(calls("clone_repo")).toEqual([]);
  });
});

describe("a workspace's settings (charter-app#280, SE-20)", () => {
  it("open Settings at that workspace's level from its tab's menu, over the window", async () => {
    const { calls } = core();
    render(<App />);
    await settled();
    const before = workspaceInFront();
    expect(before).not.toBe("beta");

    await menuOn("beta");
    await userEvent.click(screen.getByRole("menuitem", { name: "Settings…" }));

    expect(await screen.findByRole("region", { name: "Settings" })).toBeInTheDocument();
    expect(levelRadio("workspace")).toBeChecked();
    await vi.waitFor(() =>
      expect(calls("workspace_settings").map((one) => one.args)).toContainEqual({
        plane: PLANE,
        workspace: "beta",
      }),
    );
    // The work under Settings is left as it was (#10011): no workspace is brought forward.
    await userEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(workspaceInFront()).toBe(before);
  });

  it("untick a repo to remove it, and show the core's refusal when it holds work", async () => {
    // ADR 0055: the guard is inside `drop_repo`, and the window only draws what it said.
    const { calls } = core();
    render(<App />);
    await settled();
    await menuOn("beta");
    await userEvent.click(screen.getByRole("menuitem", { name: "Settings…" }));
    await userEvent.click(
      await within(screen.getByRole("navigation", { name: "Groups" })).findByRole("button", {
        name: "Repos",
      }),
    );
    const repos = await screen.findByRole("region", { name: "Repos" });

    const api = await within(repos).findByRole("checkbox", { name: "api" });
    await waitFor(() => expect(api).toBeChecked());
    await userEvent.click(api);
    await userEvent.click(within(repos).getByRole("button", { name: "Remove 1" }));

    expect(await within(repos).findByRole("alert")).toHaveTextContent("api: uncommitted changes");
    expect(calls("drop_repo").map((one) => one.args)).toEqual([
      { plane: PLANE, workspace: "beta", repo: "api" },
    ]);
  });

  it("filter what the window draws by the focused workspace's answer", async () => {
    const { calls } = core();
    render(<App />);
    await settled();

    await menuOn("beta");
    await userEvent.click(screen.getByRole("menuitem", { name: "Focus" }));

    await vi.waitFor(() =>
      expect(calls("extensions_on").map((one) => one.args)).toContainEqual({
        plane: PLANE,
        workspace: "beta",
      }),
    );
  });
});

describe("renaming a workspace (charter#367)", () => {
  it("asks for the name from the workspace's menu, shows the core's refusal, and lands on the new name", async () => {
    const { calls } = core();
    render(<App />);
    await settled();

    await menuOn("alpha");
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
    const dialog = await screen.findByRole("dialog", { name: "Rename workspace alpha" });
    const box = within(dialog).getByLabelText("New name");

    // A taken name: refused by the core, in its words, and the dialog stays for another.
    await userEvent.clear(box);
    await userEvent.type(box, "beta");
    await userEvent.click(within(dialog).getByRole("button", { name: "Rename workspace" }));
    expect(
      await within(dialog).findByText(
        "workspace 'beta' already exists — pick another name or remove it first.",
      ),
    ).toBeInTheDocument();

    await userEvent.clear(box);
    await userEvent.type(box, "gamma");
    await userEvent.click(within(dialog).getByRole("button", { name: "Rename workspace" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(calls("workspace_rename").map((one) => one.args)).toEqual([
      { plane: PLANE, workspace: "alpha", name: "beta" },
      { plane: PLANE, workspace: "alpha", name: "gamma" },
    ]);
    // The window was in alpha, so it is in gamma now.
    await waitFor(() => expect(strip()).toEqual(["beta", "gamma"]));
  });

  it("names the chats that will start a fresh conversation before the rename is answered", async () => {
    const said =
      "These chats will start a fresh conversation after the rename: steward 1, billing bug. " +
      "Claude Code keeps their conversations under the folder it ran in, and purlis does not " +
      "move that folder.";
    const { calls } = core({ startsFresh: said });
    render(<App />);
    await settled();

    await menuOn("alpha");
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
    const dialog = await screen.findByRole("dialog", { name: "Rename workspace alpha" });

    const note = await within(dialog).findByLabelText("Chats that will start fresh");
    expect(note).toHaveTextContent(said);
    expect(calls("workspace_starts_fresh").map((one) => one.args)).toContainEqual({
      plane: PLANE,
      workspace: "alpha",
    });
    expect(calls("workspace_rename")).toEqual([]);

    // A warning, not a refusal: the rename still goes ahead.
    const box = within(dialog).getByLabelText("New name");
    await userEvent.clear(box);
    await userEvent.type(box, "gamma");
    await userEvent.click(within(dialog).getByRole("button", { name: "Rename workspace" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(calls("workspace_rename").map((one) => one.args)).toEqual([
      { plane: PLANE, workspace: "alpha", name: "gamma" },
    ]);
  });

  it("says nothing about fresh conversations when no chat will start one", async () => {
    core();
    render(<App />);
    await settled();

    await menuOn("alpha");
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
    const dialog = await screen.findByRole("dialog", { name: "Rename workspace alpha" });
    const box = within(dialog).getByLabelText("New name");
    await userEvent.clear(box);
    await userEvent.type(box, "gamma");

    // The answer waits for the core's; once it can be given, the core has said there is none.
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: "Rename workspace" })).toBeEnabled(),
    );
    expect(within(dialog).queryByLabelText("Chats that will start fresh")).toBeNull();
  });

  it("keeps a renamed workspace's narrowing under its new name, and tells the record so (R-376, R-377)", async () => {
    const kept = { workspace: "alpha", repo: "svc", piece: "one" };
    const { calls } = core({ kept: [kept] });
    render(<App />);
    await settled();
    await waitFor(() => expect(calls("window_focus").at(-1)?.args.focuses).toEqual([kept]));

    await menuOn("alpha");
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
    const dialog = await screen.findByRole("dialog", { name: "Rename workspace alpha" });
    const box = within(dialog).getByLabelText("New name");
    await userEvent.clear(box);
    await userEvent.type(box, "gamma");
    await userEvent.click(within(dialog).getByRole("button", { name: "Rename workspace" }));

    // After the rename's answer, gamma's value is what alpha's was, and alpha has none.
    const renamed = { ...kept, workspace: "gamma" };
    await waitFor(() =>
      expect(calls("window_focus").at(-1)?.args).toEqual({
        plane: PLANE,
        focus: renamed,
        focuses: [renamed],
      }),
    );
  });

  it("keeps a narrowed workspace's narrowing under its new name when it is not the one in front", async () => {
    const kept = { workspace: "beta", repo: "web", piece: null };
    const { calls } = core({ kept: [kept] });
    render(<App />);
    await settled();
    await waitFor(() =>
      expect(calls("window_focus").at(-1)?.args).toMatchObject({ focus: null, focuses: [kept] }),
    );

    await menuOn("beta");
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
    const dialog = await screen.findByRole("dialog", { name: "Rename workspace beta" });
    const box = within(dialog).getByLabelText("New name");
    await userEvent.clear(box);
    await userEvent.type(box, "gamma");
    await userEvent.click(within(dialog).getByRole("button", { name: "Rename workspace" }));

    // alpha, in front, stays on its whole; gamma's value is what beta's was.
    await waitFor(() =>
      expect(calls("window_focus").at(-1)?.args).toEqual({
        plane: PLANE,
        focus: null,
        focuses: [{ ...kept, workspace: "gamma" }],
      }),
    );
  });

  it("does not offer to rename a workspace to the name it already has", async () => {
    core();
    render(<App />);
    await settled();

    await menuOn("alpha");
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
    const dialog = await screen.findByRole("dialog", { name: "Rename workspace alpha" });

    expect(within(dialog).getByRole("button", { name: "Rename workspace" })).toBeDisabled();
  });
});
