// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import {
  chatMaySettle,
  furthestBack,
  savable,
  SaveIndicator,
  SavingView,
  staleSaid,
  unsavedOf,
} from "./SavingView";
import { ReadOnlySaid } from "./ReadOnlyLine";
import type { PlaneSaving, RepoSaving, SaveEntry } from "./bindings";
import { tellSaved, tellSavingSaid } from "./saving";
import { tipOf } from "./ui/tooltip/tooltip.testkit";
import { findGrid } from "./ui/table/table.testkit";

afterEach(() => {
  cleanup();
  clearMocks();
});

const PLANE = "/home/dev/plane";

function standing(over: Partial<PlaneSaving> = {}): PlaneSaving {
  return {
    stage: "saved",
    changed: [],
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
    ...over,
  };
}

function entry(over: Partial<SaveEntry> = {}): SaveEntry {
  return {
    at: 1_790_000_000,
    target: "plane",
    trigger: "manual",
    mode: "push",
    files: 1,
    commit: "1f488c66767d3706b46bcef51ce4921fa981a2e4",
    pr: null,
    outcome: "saved",
    detail: "",
    ...over,
  };
}

type Asked = { cmd: string; args: Record<string, unknown> };

/** The modes the view wrote, in order. */
const chosen: string[] = [];

/** The core: `plane_saving` answers each of `reads` in turn (the last one again after that),
 *  and `save_plane` answers `saved` — lines, or an `Error` whose message is the refusal. */
function core(reads: PlaneSaving[], saved: string[] | Error = ["✓ Committed"]): Asked[] {
  const asked: Asked[] = [];
  let read = 0;
  chosen.length = 0;
  mockIPC((cmd, args) => {
    asked.push({ cmd, args: args as Record<string, unknown> });
    if (cmd === "plane_saving") return reads[Math.min(read++, reads.length - 1)];
    if (cmd === "choose_plane_mode") {
      chosen.push((args as { mode: string }).mode);
      return standing({ mode: (args as { mode: string }).mode });
    }
    if (cmd === "save_plane") {
      if (saved instanceof Error) throw saved.message;
      return saved;
    }
    return null;
  });
  return asked;
}

describe("SavingView", () => {
  it("says how much is unsaved and lists what the next save takes", async () => {
    core([standing({ stage: "changed", changed: ["notes/a.md", "todos/b.json"] })]);
    render(<SavingView plane={PLANE} />);

    expect(await screen.findByText("2 changed")).toBeTruthy();
    const files = screen.getByRole("list", { name: "What the next save takes" });
    expect(
      within(files)
        .getAllByRole("listitem")
        .map((li) => li.textContent),
    ).toEqual(["notes/a.md", "todos/b.json"]);
    expect(screen.getByText("Mode: push (charter.toml) — a save pushes to main")).toBeTruthy();
  });

  it("saves with the message typed, then reads the plane again", async () => {
    const asked = core([
      standing({ stage: "changed", changed: ["a.md"] }),
      standing({ journal: [entry()] }),
    ]);
    const onSaved = vi.fn();
    render(<SavingView plane={PLANE} onSaved={onSaved} />);
    await screen.findByText("1 changed");

    await userEvent.type(screen.getByRole("textbox", { name: "Message" }), "by hand");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));

    expect(await screen.findByText("Saved")).toBeTruthy();
    expect(asked.find((a) => a.cmd === "save_plane")?.args).toEqual({
      plane: PLANE,
      message: "by hand",
    });
    expect(onSaved).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("status").textContent).toContain("✓ Committed");
  });

  it("says under the message box what an empty one does, and holds it while a save runs", async () => {
    let land: (lines: string[]) => void = () => undefined;
    mockIPC((cmd) => {
      if (cmd === "plane_saving") return standing({ stage: "changed", changed: ["a.md"] });
      if (cmd === "save_plane") return new Promise<string[]>((done) => (land = done));
      return null;
    });
    render(<SavingView plane={PLANE} />);
    await screen.findByText("1 changed");

    const message = screen.getByRole("textbox", { name: "Message" });
    expect(message).toHaveAccessibleDescription("Leave empty for one that says what changed");
    expect(message).toBeEnabled();
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(message).toBeDisabled());
    land(["✓ Committed"]);
    await waitFor(() => expect(message).toBeEnabled());
  });

  it("asks for the generated message when none is typed", async () => {
    const asked = core([standing({ stage: "changed", changed: ["a.md"] })]);
    render(<SavingView plane={PLANE} />);
    await screen.findByText("1 changed");

    await userEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(asked.some((a) => a.cmd === "save_plane")).toBe(true));
    expect(asked.find((a) => a.cmd === "save_plane")?.args.message).toBeNull();
  });

  it("shows a refusal in the core's words", async () => {
    core(
      [standing({ stage: "changed", changed: ["a.md"] })],
      new Error("Refusing to save — a secret"),
    );
    render(<SavingView plane={PLANE} />);
    await screen.findByText("1 changed");

    await userEvent.click(screen.getByRole("button", { name: "Save" }));

    expect((await screen.findByRole("alert")).textContent).toContain("Refusing to save — a secret");
  });

  it("names why a blocked plane is blocked, and a plane with nothing to save offers no save", async () => {
    core([standing({ stage: "blocked", blocked: "CONFLICT in a.md" })]);
    render(<SavingView plane={PLANE} />);
    expect(await screen.findByText("Blocked: CONFLICT in a.md")).toBeTruthy();
    cleanup();

    core([standing()]);
    render(<SavingView plane={PLANE} />);
    await screen.findByText("Saved");
    expect(screen.getByRole("button", { name: "Save" })).toHaveAttribute("aria-disabled", "true");
  });

  it("keeps the keyboard on Save once its save leaves nothing to save (#10789)", async () => {
    let saves = 0;
    mockIPC((cmd) => {
      if (cmd === "plane_saving")
        return saves === 0 ? standing({ stage: "changed", changed: ["a.md"] }) : standing();
      if (cmd === "save_plane") saves += 1;
      return cmd === "save_plane" ? ["✓ Committed"] : null;
    });
    render(<SavingView plane={PLANE} />);
    const save = await screen.findByRole("button", { name: "Save" });
    await waitFor(() => expect(save).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(save);
    await screen.findByText("Saved");
    await waitFor(() => expect(save).toHaveAttribute("aria-disabled", "true"));
    expect(save).not.toHaveAttribute("disabled");
    expect(save).toHaveFocus();
    await userEvent.click(save);
    expect(saves).toBe(1);
  });

  it("says what a plane with no mode will do, and where a save that cannot push stops", async () => {
    core([standing({ mode: null, modeFrom: "default" })]);
    render(<SavingView plane={PLANE} />);
    expect(await screen.findByText("Mode: not set — a save pushes to main")).toBeTruthy();
    cleanup();

    core([standing({ mode: "commit", pushes: false })]);
    render(<SavingView plane={PLANE} />);
    expect(
      await screen.findByText("Mode: commit (charter.toml) — a save commits and goes no further"),
    ).toBeTruthy();
  });

  it("says a request mode pushes to its save branch and keeps a pull request open, and links it", async () => {
    core([
      standing({
        mode: "pr",
        stage: "pr-open",
        branch: "release",
        pr: "https://github.com/acme/plane/pull/12",
      }),
    ]);
    render(<SavingView plane={PLANE} />);
    expect(await screen.findByText("Pushed — waiting on its pull request")).toBeTruthy();
    expect(
      screen.getByText(
        "Mode: pr (charter.toml) — a save pushes to this machine's save branch and keeps a pull request open into release",
      ),
    ).toBeTruthy();
    expect(
      screen
        .getByRole("link", { name: "https://github.com/acme/plane/pull/12" })
        .getAttribute("href"),
    ).toBe("https://github.com/acme/plane/pull/12");
    cleanup();

    core([standing({ mode: "pr-merge", branch: "release" })]);
    render(<SavingView plane={PLANE} />);
    expect(
      await screen.findByText(
        "Mode: pr-merge (charter.toml) — a save pushes to this machine's save branch and keeps a pull request open into release, which purlis merges once every check on it has passed",
      ),
    ).toBeTruthy();
  });

  it("names the request a merge request when the project's origin is on GitLab", async () => {
    core([
      standing({
        mode: "pr-merge",
        stage: "pr-open",
        branch: "release",
        pr: "https://gitlab.com/acme/plane/-/merge_requests/12",
        request: "merge request",
      }),
    ]);
    const { container } = render(<SavingView plane={PLANE} />);
    expect(await screen.findByText("Pushed — waiting on its merge request")).toBeTruthy();
    expect(
      screen.getByText(
        "Mode: pr-merge (charter.toml) — a save pushes to this machine's save branch and keeps a merge request open into release, which purlis merges once every check on it has passed",
      ),
    ).toBeTruthy();
    expect(screen.getByText("Merge request:", { exact: false })).toBeTruthy();
    expect(container.textContent?.toLowerCase()).not.toContain("pull request");
  });

  it("offers a save for commits only when a save would push them", async () => {
    core([standing({ stage: "committed", ahead: 2 })]);
    render(<SavingView plane={PLANE} />);
    await screen.findByText("2 committed, not pushed");
    expect(screen.getByRole("button", { name: "Save" })).not.toHaveAttribute("aria-disabled");
    cleanup();

    core([standing({ stage: "committed", ahead: 2, pushes: false })]);
    render(<SavingView plane={PLANE} />);
    await screen.findByText("2 committed, not pushed");
    expect(screen.getByRole("button", { name: "Save" })).toHaveAttribute("aria-disabled", "true");
  });

  it("says which file the save holds back and why, and Not a secret answers it there", async () => {
    const asked = core([
      standing({
        stage: "changed",
        changed: [],
        secrets: [
          {
            path: "personas/devops/memory/note.md",
            reason: "value",
            why: "it looks like it holds a secret",
            was: null,
            since: null,
            findings: [
              {
                line: 5,
                kind: "credential assignment",
                certainty: "guess",
                shown: "token = ********",
                mark: "mark-5",
                random: false,
              },
            ],
          },
        ],
      }),
    ]);
    render(<SavingView plane={PLANE} />);

    expect(await screen.findByText("Saved · 1 held back")).toBeTruthy();
    const where = screen.getByRole("status", {
      name: "personas/devops/memory/note.md",
    });
    expect(where).toHaveTextContent(
      "Held back: personas/devops/memory/note.md, line 5, may hold a credential (token = ********).",
    );
    expect(within(where).getByRole("button", { name: "Open the file" })).toBeInTheDocument();

    await userEvent.click(within(where).getByRole("button", { name: "Not a secret" }));
    await waitFor(() => expect(asked.some((one) => one.cmd === "mark_not_a_secret")).toBe(true));
  });

  it("offers Save and marks the project for a held allowlist edit as for any held file", () => {
    const held = (reason: string): PlaneSaving =>
      standing({
        stage: "changed",
        changed: [],
        secrets: [{ path: "a.toml", reason, why: "", was: null, since: null, findings: [] }],
      });
    for (const reason of ["allowlist", "link"]) {
      expect(savable(held(reason)), reason).toBe(true);
      expect(unsavedOf(held(reason)), reason).toEqual({
        blocked: false,
        says: "Saved · 1 held back",
      });
    }
  });

  it("names no file for a save blocked by something else", async () => {
    core([standing({ stage: "blocked", blocked: "a rebase stopped part-way" })]);
    render(<SavingView plane={PLANE} />);

    await screen.findByText("Blocked: a rebase stopped part-way");
    expect(screen.queryByRole("button", { name: "Open the file" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Save again" })).toBeNull();
  });

  it("lists the last saves, newest first, each with how it ended", async () => {
    core([
      standing({
        journal: [
          entry({ outcome: "blocked", detail: "a secret-shaped value", files: 2, commit: null }),
          entry({ outcome: "saved", trigger: "cli" }),
        ],
      }),
    ]);
    render(<SavingView plane={PLANE} />);

    const rows = within(await screen.findByRole("list", { name: "Recent saves" })).getAllByRole(
      "listitem",
    );
    expect(rows).toHaveLength(2);
    expect(rows[0].textContent).toContain("blocked");
    expect(rows[0].textContent).toContain("a secret-shaped value");
    expect(rows[1].textContent).toContain("saved");
    expect(rows[1].textContent).toContain("cli");
    expect(rows[1].textContent).toContain("1f488c6");
  });

  it("says under Recent saves what goes there when nothing was saved yet", async () => {
    core([standing()]);
    render(<SavingView plane={PLANE} />);

    const empty = await screen.findByTestId("saving-empty");
    expect(within(empty).getByText("No saves recorded yet")).toBeInTheDocument();
    expect(empty).toHaveTextContent(/Each save is listed here, the newest first/);
    expect(screen.queryByRole("list", { name: "Recent saves" })).toBeNull();
  });

  it("asks a project nobody has chosen a mode for how it is saved, once, and writes the answer", async () => {
    core([standing({ mode: null, modeFrom: "default" }), standing({ mode: "commit" })]);
    render(<SavingView plane={PLANE} />);

    const question = await screen.findByRole("radiogroup", {
      name: "How should this project be saved?",
    });
    const commit = within(question).getByRole("radio", { name: "Commit only" });
    expect(commit).toHaveAccessibleDescription(
      "Saves stay on this machine until you push them yourself.",
    );
    const use = screen.getByRole("button", { name: "Use this" });
    expect(use).toBeDisabled();
    await userEvent.click(commit);
    expect(chosen).toEqual([]);
    await userEvent.click(use);

    await waitFor(() => expect(chosen).toEqual(["commit"]));
    await waitFor(() =>
      expect(
        screen.queryByRole("radiogroup", { name: "How should this project be saved?" }),
      ).toBeNull(),
    );
  });

  it("writes no mode while the arrow keys move through the answers", async () => {
    core([standing({ mode: null, modeFrom: "default" })]);
    render(<SavingView plane={PLANE} />);
    const question = await screen.findByRole("radiogroup", {
      name: "How should this project be saved?",
    });
    within(question).getByRole("radio", { name: "Push to main" }).focus();

    await userEvent.keyboard("{ArrowDown>}");
    await new Promise((done) => setTimeout(done, 80));
    await userEvent.keyboard("{/ArrowDown}");

    expect(within(question).getByRole("radio", { name: "Commit only" })).toHaveFocus();
    expect(chosen).toEqual([]);
    expect(
      screen.getByRole("radiogroup", { name: "How should this project be saved?" }),
    ).toBeTruthy();
  });

  it("says how many commits came in and were not pulled", async () => {
    core([standing({ behind: 2 })]);
    render(<SavingView plane={PLANE} />);
    expect(await screen.findByText("Saved · 2 incoming")).toBeTruthy();
  });

  it("says why the last push did not land, without calling the plane blocked", async () => {
    core([
      standing({ stage: "committed", ahead: 1, pushFailed: "Could not resolve host: github.com" }),
    ]);
    render(<SavingView plane={PLANE} />);
    expect(
      await screen.findByText("The last push did not land: Could not resolve host: github.com"),
    ).toBeTruthy();
    expect(screen.getByText("1 committed, not pushed")).toBeTruthy();
  });

  it("offers a block a chat can settle its two ways out", async () => {
    core([
      standing({
        stage: "blocked",
        blocked: "this plane is on topic, and [plane] branch is main",
      }),
    ]);
    const asked: { plane: string; way: string }[] = [];
    const listen = (event: Event) => asked.push((event as CustomEvent).detail);
    window.addEventListener("charter-saving-way-out", listen);
    render(<SavingView plane={PLANE} />);

    const ways = await screen.findByRole("group", { name: "Ways out" });
    await userEvent.click(within(ways).getByRole("button", { name: "Resolve in a chat" }));
    await userEvent.click(within(ways).getByRole("button", { name: "Open terminal here" }));
    window.removeEventListener("charter-saving-way-out", listen);

    expect(asked).toEqual([
      { plane: PLANE, way: "chat" },
      { plane: PLANE, way: "terminal" },
    ]);
  });

  it("names where a save's replay conflicts and offers Resolve, never a terminal's commands", async () => {
    // #5824 F7: the conflict is settled in a resolve folder beside the project, from Resolve; no
    // git command is left for the person to type.
    core([
      standing({
        stage: "blocked",
        blocked: "the remote changed the same lines in: notes.md",
        conflicts: ["notes.md"],
        toResolve: "Press Resolve in the Saving view to settle it in a resolve folder.",
      }),
    ]);
    render(<SavingView plane={PLANE} />);

    expect(await screen.findByRole("button", { name: "Resolve" })).toBeTruthy();
    expect(screen.queryByText(/git rebase/)).toBeNull();
    expect(
      within(screen.getByRole("list", { name: "Where it conflicts" }))
        .getAllByRole("listitem")
        .map((li) => li.textContent),
    ).toEqual(["notes.md"]);
    expect(screen.queryByRole("button", { name: "Resolve in a chat" })).toBeNull();
    // The stage says what waits, as the title bar does (#10581); the files are under the Notice.
    expect(screen.getByText("Resolve: 1 file")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Open terminal here" })).toBeNull();
  });

  it("offers no chat for a rebase stopped part-way, even with every file added", async () => {
    // Review of qw382: with nothing left unmerged, the chat came back, and it may not continue
    // a rebase in the project's root.
    core([
      standing({
        stage: "blocked",
        blocked: "a rebase is stopped part-way; `git rebase --continue`, or `git rebase --abort`",
        conflicts: [],
        stoppedBy: "rebase",
      }),
    ]);
    render(<SavingView plane={PLANE} />);

    // The window's own replay, stopped: Continue and Abort are its own presses.
    expect(await screen.findByRole("button", { name: "Continue" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Resolve in a chat" })).toBeNull();
    expect(screen.queryByRole("group", { name: "Ways out" })).toBeNull();
    expect(screen.getByRole("button", { name: "Open terminal here" })).toBeTruthy();
  });

  it("offers the window's way through a merge stopped on a conflict", async () => {
    core([
      standing({
        stage: "blocked",
        blocked:
          "a merge is stopped part-way with conflicts in notes.md; settle the conflicts and `git add` the files, then `git commit` to finish the merge, or `git merge --abort`",
        conflicts: ["notes.md"],
        stoppedBy: "merge",
      }),
    ]);
    render(<SavingView plane={PLANE} />);

    expect(await screen.findByRole("button", { name: "Continue" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Abort" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Resolve in a chat" })).toBeTruthy();
    expect(screen.getByText(/The merge is stopped on a conflict/)).toBeTruthy();
    expect(screen.queryByRole("group", { name: "Ways out" })).toBeNull();
  });

  it("offers a chat only where a chat may finish what git stopped", () => {
    const blocked = (stoppedBy: string | null) =>
      chatMaySettle(standing({ stage: "blocked", stoppedBy }));
    expect(
      ["rebase", "merge", "am", "cherry-pick", "revert", "sequence", "bisect"].filter(blocked),
    ).toEqual([]);
    expect([null, "conflicts"].map(blocked)).toEqual([true, true]);
    expect(chatMaySettle(standing({ stage: "blocked", toResolve: "Press Resolve." }))).toBe(false);
  });

  it("says a save that stopped earlier is retried by Save, and offers Save", async () => {
    core([
      standing({
        stage: "committed",
        ahead: 1,
        mode: null,
        pushFailed: "Save stopped earlier — Save to retry",
      }),
    ]);
    render(<SavingView plane={PLANE} />);

    expect(
      await screen.findByText("The last push did not land: Save stopped earlier — Save to retry"),
    ).toBeTruthy();
    expect(screen.queryByText(/Blocked/)).toBeNull();
    expect(screen.getByRole("button", { name: "Save" })).toBeEnabled();
  });
});

function repo(over: Partial<RepoSaving> = {}): RepoSaving {
  return {
    name: "widget",
    mode: "pr",
    modeFrom: "default",
    autosave: false,
    stage: "saved",
    branch: "main",
    changed: 0,
    held: 0,
    ahead: 0,
    pr: null,
    request: "pull request",
    blocked: null,
    pushes: true,
    target: "main",
    ownBranch: false,
    ...over,
  };
}

/** The core with a workspace `alpha`: `workspace_saving` answers each of `reads` in turn, and
 *  `save_repo` answers from `saved` by repo name — lines, or an `Error` for a refusal. */
function coreWithRepos(
  plane: PlaneSaving,
  reads: RepoSaving[][],
  saved: Record<string, string[] | Error> = {},
): Asked[] {
  const asked: Asked[] = [];
  let read = 0;
  mockIPC((cmd, args) => {
    asked.push({ cmd, args: args as Record<string, unknown> });
    if (cmd === "plane_saving") return plane;
    if (cmd === "workspace_saving") return reads[Math.min(read++, reads.length - 1)];
    if (cmd === "save_plane") return ["✓ Committed the plane"];
    if (cmd === "save_repo") {
      const said = saved[(args as { name: string }).name] ?? ["✓ Committed"];
      if (said instanceof Error) throw said.message;
      return said;
    }
    return null;
  });
  return asked;
}

describe("SavingView, with the workspace's repos (charter-app#299)", () => {
  it("draws one row per repo, each with its stage, branch and pull request", async () => {
    coreWithRepos(standing(), [
      [
        repo({ name: "api", stage: "changed", changed: 3, branch: "feature/x" }),
        repo({
          name: "web",
          stage: "pr-open",
          branch: "main",
          pr: "https://github.com/acme/web/pull/7",
        }),
        repo({ name: "docs", stage: "off", mode: "off", modeFrom: "charter.toml", changed: 2 }),
      ],
    ]);
    render(<SavingView plane={PLANE} workspace="alpha" />);

    const table = await findGrid(screen, "Repos in alpha");
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows.map((row) => row.getAttribute("data-repo"))).toEqual(["api", "web", "docs"]);
    expect(rows[0].textContent).toContain("feature/x");
    expect(rows[0].textContent).toContain("3 changed");
    expect(
      within(rows[1]).getByRole("link", { name: "https://github.com/acme/web/pull/7" }),
    ).toBeTruthy();
    expect(rows[1].textContent).toContain("waiting on its pull request");
    expect(rows[2].textContent).toContain("Off — purlis does not save this repo");
    expect(within(rows[2]).getByRole("button", { name: "Save docs" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
  });

  it("names a GitLab repo's request a merge request, and the column a request when forges differ", async () => {
    coreWithRepos(standing(), [
      [
        repo({
          name: "api",
          stage: "pr-open",
          branch: "feature/x",
          pr: "https://gitlab.com/acme/api/-/merge_requests/3",
          request: "merge request",
        }),
      ],
    ]);
    render(<SavingView plane={PLANE} workspace="alpha" />);
    let table = await findGrid(screen, "Repos in alpha");
    expect(within(table).getByRole("columnheader", { name: "Merge request" })).toBeTruthy();
    let row = within(table).getAllByRole("row")[1];
    expect(row.textContent).toContain("Pushed — waiting on its merge request");
    expect(row.textContent).toContain(
      "Commits on feature/x, pushes feature/x, and opens a merge request into main",
    );
    expect(table.textContent?.toLowerCase()).not.toContain("pull request");
    cleanup();

    coreWithRepos(standing(), [
      [
        repo({ name: "api", request: "merge request" }),
        repo({ name: "web", request: "pull request" }),
      ],
    ]);
    render(<SavingView plane={PLANE} workspace="alpha" />);
    table = await findGrid(screen, "Repos in alpha");
    expect(within(table).getByRole("columnheader", { name: "Request" })).toBeTruthy();
    row = within(table).getAllByRole("row")[2];
    expect(row.textContent).toContain("opens a pull request into main");
  });

  it("saves one repo from its row, and says in the core's words whom a held-back save waits for", async () => {
    const asked = coreWithRepos(standing(), [[repo({ stage: "changed", changed: 1 })]], {
      widget: new Error("Not saved: alpha.2 is mid-turn in alpha."),
    });
    render(<SavingView plane={PLANE} workspace="alpha" />);

    await userEvent.click(await screen.findByRole("button", { name: "Save widget" }));

    expect((await screen.findByRole("alert")).textContent).toContain(
      "Not saved: alpha.2 is mid-turn in alpha.",
    );
    expect(asked.find((a) => a.cmd === "save_repo")?.args).toEqual({
      plane: PLANE,
      workspace: "alpha",
      name: "widget",
      message: null,
    });
  });

  it("says on each row where its Save goes, before anyone presses it", async () => {
    coreWithRepos(standing(), [
      [
        repo({ name: "api", stage: "changed", changed: 3, branch: "feature/x" }),
        repo({ name: "web", stage: "changed", changed: 1, ownBranch: true }),
        repo({ name: "cli", mode: "pr-merge", branch: "fix/y", target: "develop" }),
        repo({ name: "lib", mode: "push", branch: "feature/z", target: null }),
        repo({ name: "doc", mode: "commit", target: null }),
        repo({ name: "off", mode: "off", stage: "off", target: null }),
        repo({ name: "far", mode: "push", pushes: false, target: null }),
        repo({ name: "gap", branch: "feature/g", pushes: false }),
        repo({ name: "who", branch: "feature/w", target: null }),
        repo({ name: "det", branch: null }),
      ],
    ]);
    render(<SavingView plane={PLANE} workspace="alpha" />);

    const table = await findGrid(screen, "Repos in alpha");
    const goes = within(table)
      .getAllByRole("row")
      .slice(1)
      .map((row) => within(row).getByTestId("save-goes-to").textContent);
    expect(goes).toEqual([
      "Commits on feature/x, pushes feature/x, and opens a pull request into main",
      "Commits on main, pushes that commit as purlis/alpha/… (never to main), and opens a pull request into main",
      "Commits on fix/y, pushes fix/y, and opens a pull request into develop, and merges it once every check on it has passed",
      "Commits on feature/z and pushes feature/z",
      "Commits on main — nothing is pushed",
      "Nowhere — purlis does not save it",
      "Commits on main — nothing is pushed: its origin is not on a forge purlis knows",
      "Commits on feature/g, then stops: its origin is not on a forge purlis knows",
      "Commits on feature/w, then stops: purlis does not know where a pull request goes — set [repos.who] branch",
      "Nowhere — the clone is not on a branch; check one out first",
    ]);
  });

  it("offers no Save for a repo whose one change is the allowlist's, and says how to keep it", async () => {
    coreWithRepos(standing({ stage: "saved", changed: [] }), [
      [repo({ stage: "changed", changed: 1, held: 1 })],
    ]);
    render(<SavingView plane={PLANE} workspace="alpha" />);

    const table = await findGrid(screen, "Repos in alpha");
    const row = within(table).getAllByRole("row")[1];
    expect(row.textContent).toContain("Allowlist edit held back");
    expect(row.textContent).not.toContain("1 changed");
    expect(within(row).getByTestId("save-goes-to").textContent).toBe(
      "Nowhere — a save leaves the secret scan's allowlist out; to keep the edit, commit it yourself in a terminal",
    );
    expect(within(row).getByRole("button", { name: "Save widget" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    expect(screen.getByRole("button", { name: "Save all" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
  });

  it("leaves a repo whose one change is the allowlist's out of Save all", async () => {
    const asked = coreWithRepos(standing({ stage: "saved", changed: [] }), [
      [
        repo({ name: "api", stage: "changed", changed: 1, held: 1 }),
        repo({ name: "web", stage: "changed", changed: 2 }),
      ],
    ]);
    render(<SavingView plane={PLANE} workspace="alpha" />);

    await userEvent.click(await screen.findByRole("button", { name: "Save all" }));
    const asking = await screen.findByRole("alertdialog", { name: "Save 1 repo?" });
    await userEvent.click(within(asking).getByRole("button", { name: "Save all 1" }));

    await waitFor(() =>
      expect(asked.filter((a) => a.cmd === "save_repo").map((a) => a.args.name)).toEqual(["web"]),
    );
  });

  it("counts only the files a repo's save takes, and still names the allowlist edit it leaves", async () => {
    coreWithRepos(standing({ stage: "saved", changed: [] }), [
      [repo({ stage: "changed", changed: 3, held: 1 })],
    ]);
    render(<SavingView plane={PLANE} workspace="alpha" />);

    const table = await findGrid(screen, "Repos in alpha");
    const row = within(table).getAllByRole("row")[1];
    expect(row.textContent).toContain("2 changed, allowlist edit held back");
    expect(within(row).getByTestId("save-goes-to").textContent).toMatch(/^Commits on main/);

    await userEvent.click(screen.getByRole("button", { name: "Save all" }));
    const asking = await screen.findByRole("alertdialog", { name: "Save 1 repo?" });
    expect(within(asking).getByRole("listitem").textContent).toContain("— 2 files changed —");
  });

  it("still saves a repo's unpushed commits beside a held allowlist edit, counting no file", async () => {
    coreWithRepos(standing({ stage: "saved", changed: [] }), [
      [repo({ stage: "committed", ahead: 2, changed: 1, held: 1 })],
    ]);
    render(<SavingView plane={PLANE} workspace="alpha" />);

    await userEvent.click(await screen.findByRole("button", { name: "Save all" }));
    const asking = await screen.findByRole("alertdialog", { name: "Save 1 repo?" });
    expect(within(asking).getByRole("listitem").textContent).toContain("— 2 commits not pushed —");
  });

  it("asks before Save all, naming each repo, its branch, its files and where it goes", async () => {
    const asked = coreWithRepos(standing({ stage: "changed", changed: ["a.md"] }), [
      [
        repo({ name: "api", stage: "changed", changed: 1, branch: "feature/x" }),
        repo({ name: "web", stage: "saved" }),
        repo({ name: "cli", stage: "committed", ahead: 2, branch: "fix/y", mode: "push" }),
      ],
    ]);
    render(<SavingView plane={PLANE} workspace="alpha" />);

    await userEvent.click(await screen.findByRole("button", { name: "Save all" }));

    const asking = await screen.findByRole("alertdialog", {
      name: "Save the project and 2 repos?",
    });
    expect(
      within(within(asking).getByRole("list", { name: "What Save all saves" }))
        .getAllByRole("listitem")
        .map((li) => li.textContent),
    ).toEqual([
      "The project — 1 file changed",
      "api on feature/x — 1 file changed — Commits on feature/x, pushes feature/x, and opens a pull request into main",
      "cli on fix/y — 2 commits not pushed — Commits on fix/y and pushes fix/y",
    ]);
    expect(asked.some((a) => a.cmd === "save_plane" || a.cmd === "save_repo")).toBe(false);

    await userEvent.click(within(asking).getByRole("button", { name: "Save all 3" }));

    await waitFor(() =>
      expect(
        asked
          .filter((a) => a.cmd === "save_plane" || a.cmd === "save_repo")
          .map((a) => (a.cmd === "save_plane" ? "plane" : a.args.name)),
      ).toEqual(["plane", "api", "cli"]),
    );
    expect((await screen.findByRole("status")).textContent).toContain("✓ Committed the plane");
  });

  it("saves exactly the list it asked about, though a repo changes while it asks", async () => {
    const asked = coreWithRepos(standing({ stage: "saved", changed: [] }), [
      [repo({ name: "api", stage: "changed", changed: 1 })],
      [
        repo({ name: "api", stage: "changed", changed: 1 }),
        repo({ name: "web", stage: "changed", changed: 4 }),
      ],
    ]);
    render(<SavingView plane={PLANE} workspace="alpha" />);

    await userEvent.click(await screen.findByRole("button", { name: "Save all" }));
    const asking = await screen.findByRole("alertdialog", { name: "Save 1 repo?" });
    // An agent writes into web while the operator reads: the view hears of it.
    window.dispatchEvent(new Event("focus"));
    await waitFor(() =>
      expect(asked.filter((a) => a.cmd === "workspace_saving").length).toBeGreaterThan(1),
    );

    expect(
      within(asking)
        .getAllByRole("listitem")
        .map((li) => li.textContent?.split(" ")[0]),
    ).toEqual(["api"]);
    await userEvent.click(within(asking).getByRole("button", { name: "Save all 1" }));

    await waitFor(() =>
      expect(asked.filter((a) => a.cmd === "save_repo").map((a) => a.args.name)).toEqual(["api"]),
    );
    expect(asked.some((a) => a.cmd === "save_plane")).toBe(false);
  });

  it("says a project with commits to push takes those, not files", async () => {
    coreWithRepos(standing({ stage: "committed", changed: [], ahead: 2 }), [[]]);
    render(<SavingView plane={PLANE} workspace="alpha" />);

    await userEvent.click(await screen.findByRole("button", { name: "Save all" }));
    const asking = await screen.findByRole("alertdialog", { name: "Save the project?" });
    expect(within(asking).getByRole("listitem").textContent).toBe(
      "The project — 2 commits not pushed",
    );
  });

  it("saves nothing when Save all is cancelled", async () => {
    const asked = coreWithRepos(standing({ stage: "saved", changed: [] }), [
      [repo({ name: "api", stage: "changed", changed: 1 })],
    ]);
    render(<SavingView plane={PLANE} workspace="alpha" />);

    await userEvent.click(await screen.findByRole("button", { name: "Save all" }));
    const asking = await screen.findByRole("alertdialog", { name: "Save 1 repo?" });
    await userEvent.click(within(asking).getByRole("button", { name: "Cancel" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(asked.some((a) => a.cmd === "save_plane" || a.cmd === "save_repo")).toBe(false);
  });
});

describe("saving a read-only project (#826)", () => {
  const SENTENCE =
    "this project requires the feature memory-proposals, which purlis 0.8.0 does not have; " +
    "purlis 0.9.0 or later has it. purlis opens the project read-only and writes nothing to it.";

  it("keeps the project's Save off with the sentence, and saves nothing", async () => {
    const asked = core([standing({ stage: "changed", changed: ["a.md"] })]);
    render(
      <ReadOnlySaid.Provider value={SENTENCE}>
        <SavingView plane={PLANE} />
      </ReadOnlySaid.Provider>,
    );
    await screen.findByText("1 changed");

    const save = screen.getByRole("button", { name: "Save" });
    expect(save).toHaveAttribute("aria-disabled", "true");
    expect(tipOf(save)).toEqual(SENTENCE);
    await userEvent.click(save);
    expect(asked.some((one) => one.cmd === "save_plane")).toBe(false);
  });

  it("draws the title bar's save off with the sentence", () => {
    render(
      <SaveIndicator
        saving={standing({ stage: "changed", changed: ["a.md"] })}
        busy={false}
        onOpen={() => {}}
        onSave={vi.fn()}
        off={SENTENCE}
      />,
    );
    const save = screen.getByRole("button", { name: "Save the project" });
    expect(save).toHaveAttribute("aria-disabled", "true");
    expect(tipOf(save)).toEqual(SENTENCE);
  });
});

describe("a project that could not be fetched while its request is open (#5824 F8)", () => {
  const WHY = "main could not be fetched: Could not resolve host: github.com";
  const stale = { since: new Date(2026, 10, 8, 14, 2).getTime() / 1000, why: WHY };
  const open = standing({ stage: "pr-open", pr: "https://github.com/acme/plane/pull/7", stale });

  it("says Saving… in the title bar's pill while a save runs, whatever was wrong", () => {
    render(<SaveIndicator saving={open} busy onOpen={() => {}} onSave={vi.fn()} />);
    const pill = screen.getByTestId("save-indicator-where");
    expect(pill.textContent).toBe("Saving…");
    expect(pill).toHaveAccessibleName("Saving…");
  });

  it("says since when, and why, in the title bar's pill and its name", () => {
    render(<SaveIndicator saving={open} busy={false} onOpen={() => {}} onSave={vi.fn()} />);
    const pill = screen.getByTestId("save-indicator-where");
    expect(pill.textContent).toContain("· stale");
    expect(pill.getAttribute("aria-label")).toContain(`Stale since `);
    expect(pill.getAttribute("aria-label")).toContain(WHY);
  });

  it("says it in the Saving tab, and that the next look tries again", async () => {
    core([open]);
    render(<SavingView plane={PLANE} />);
    const said = await screen.findByTestId("saving-stale");
    expect(said.textContent).toMatch(
      /^Stale since .+: main could not be fetched: .+\. The next look tries again\.$/,
    );
  });

  it("names the time alone today, and the day with it before", () => {
    const today = new Date(2026, 10, 8, 18, 0);
    expect(staleSaid(stale, today)).not.toMatch(/Nov/);
    expect(staleSaid(stale, new Date(2026, 10, 9, 9, 0))).toMatch(/8/);
  });

  it("says nothing of it once a fetch goes through", () => {
    render(
      <SaveIndicator
        saving={{ ...open, stale: null }}
        busy={false}
        onOpen={() => {}}
        onSave={vi.fn()}
      />,
    );
    expect(screen.getByTestId("save-indicator-where").textContent).not.toContain("stale");
  });
});

describe("the title bar while saves wait on a resolve (#10581)", () => {
  const drawn = (saving: Partial<PlaneSaving>) => {
    render(
      <SaveIndicator
        saving={standing({ stage: "blocked", conflicts: ["a.md", "b.md"], ...saving })}
        busy={false}
        onOpen={() => {}}
        onSave={vi.fn()}
      />,
    );
    const pill = screen.getByTestId("save-indicator-where");
    return { words: pill.querySelector(".save-indicator-words")?.textContent, tip: tipOf(pill) };
  };

  it("names how many files a resolve is offered for, and says no save reaches the team", () => {
    expect(
      drawn({ toResolve: "Press Resolve.", blocked: "the remote changed the same lines" }),
    ).toEqual({
      words: "Resolve: 2 files",
      tip: "This project's saves are not reaching the team: 2 files conflict with main. Open Saving to resolve them.",
    });
  });

  it("says a resolve is open, and where to finish it", () => {
    expect(drawn({ stoppedBy: "resolve", blocked: "a resolve is open: settle the files" })).toEqual(
      {
        words: "Blocked: a resolve is open",
        tip: "Every save of this project waits, so none reaches the team. Open Saving to finish the resolve or abort it.",
      },
    );
  });
});

describe("while every push waits on a held file (#10580)", () => {
  const STUCK: Partial<PlaneSaving> = {
    stage: "blocked",
    blocked: "the remote's commits change `notes/theme.md`, which is held back here",
    behind: 3,
    waitsOn: ["notes/theme.md"],
    secrets: [
      {
        path: "notes/theme.md",
        reason: "value",
        why: "it looks like it holds a secret",
        was: null,
        since: null,
        findings: [
          {
            line: 12,
            kind: "credential assignment",
            certainty: "guess",
            shown: "token = ********",
            mark: "mark-12",
            random: false,
          },
        ],
      },
    ],
  };

  it("says so in the stage, and leaves the ways out to the file's own Notice", async () => {
    core([standing(STUCK)]);
    render(<SavingView plane={PLANE} />);

    expect(
      await screen.findByText(
        "Blocked: this project's saves are not reaching the team · 3 incoming",
      ),
    ).toBeVisible();
    expect(screen.getByRole("status", { name: "notes/theme.md" })).toHaveTextContent(
      "This project's saves are not reaching the team. An incoming commit changes notes/theme.md too",
    );
    expect(screen.queryByRole("group", { name: "Ways out" })).toBeNull();
  });

  it("offers no update while they wait, and offers it again once nothing is waited on", async () => {
    core([standing(STUCK)]);
    const drawn = render(<SavingView plane={PLANE} />);
    await screen.findByRole("status", { name: "notes/theme.md" });
    expect(screen.queryByTestId("saving-update")).toBeNull();
    drawn.unmount();

    core([standing({ ...STUCK, stage: "saved", blocked: null, waitsOn: [] })]);
    render(<SavingView plane={PLANE} />);
    expect(await screen.findByTestId("saving-update")).toHaveTextContent("Update");
  });

  it("offers no Save for an update that only held files stopped, though commits wait to go", async () => {
    const said = "Save first, then update: 1 changed file here is not saved.";
    const held = { stage: "committed", changed: [], ahead: 2, blocked: null, waitsOn: [] };
    mockIPC((cmd) => {
      if (cmd === "plane_saving") return standing({ ...STUCK, ...held });
      if (cmd === "update_project")
        return { outcome: "left", reason: "unsaved", said, files: [], whole: true, lines: [] };
      return null;
    });
    render(<SavingView plane={PLANE} />);
    const saves = () => screen.getAllByRole("button", { name: /^Save/ });
    await userEvent.click(await screen.findByRole("button", { name: "Update" }));
    expect(await screen.findByText(said)).toBeVisible();
    expect(saves().map((one) => one.textContent)).toEqual(["Save"]);
  });

  it("names the file in the title bar, and opens Saving from what the commits wait on", async () => {
    const onOpen = vi.fn();
    const onUpdate = vi.fn();
    render(
      <SaveIndicator
        saving={standing(STUCK)}
        busy={false}
        onOpen={onOpen}
        onSave={vi.fn()}
        onUpdate={onUpdate}
      />,
    );
    const pill = screen.getByTestId("save-indicator-where");
    expect(pill).toHaveTextContent("Saves not shared: theme.md");
    expect(tipOf(pill)).toBe(
      "This project's saves are not reaching the team. They stay on this machine until you settle notes/theme.md. Open Saving to settle it.",
    );
    await userEvent.click(
      screen.getByRole("button", { name: "Open Saving: 3 incoming, waiting on notes/theme.md" }),
    );
    expect(onOpen).toHaveBeenCalledOnce();
    expect(onUpdate).not.toHaveBeenCalled();
  });

  it("says the file before a key held back elsewhere", () => {
    const [guess] = STUCK.secrets ?? [];
    const key = {
      ...guess,
      path: "deploy.env",
      findings: [{ ...guess.findings[0], certainty: "definite", mark: "mark-key" }],
    };
    expect(furthestBack(standing({ ...STUCK, secrets: [key, guess] }), []).words).toBe(
      "Saves not shared: theme.md",
    );
  });
});

describe("what a press outside the view came to, and where the keyboard goes", () => {
  it("draws a result told before the view was opened, and puts the keyboard on it", async () => {
    core([standing()]);
    tellSavingSaid(PLANE, ["Removed the entry for a.env, and saved that."], true);
    render(<SavingView plane={PLANE} />);
    const line = await screen.findByText("Removed the entry for a.env, and saved that.");
    await waitFor(() => expect(line).toHaveFocus());
  });

  const noticeOf = (path: string): HTMLElement => {
    const box = screen.getByRole("status", { name: path }).closest<HTMLElement>("[data-cause]");
    if (box === null) throw new Error(`no Notice for ${path}`);
    return box;
  };

  it("goes on to the next held file when the one answered goes", async () => {
    const held = (path: string) => ({
      path,
      reason: "link",
      why: "it is a link",
      was: null,
      since: null,
      findings: [],
    });
    core([
      standing({ stage: "changed", secrets: [held("a.md"), held("b.md")] }),
      standing({ stage: "changed", secrets: [held("b.md")] }),
    ]);
    render(<SavingView plane={PLANE} />);
    await screen.findByRole("status", { name: "a.md" });
    within(noticeOf("a.md")).getByRole("button", { name: "Open the file" }).focus();
    tellSaved();
    await waitFor(() => expect(screen.queryByRole("status", { name: "a.md" })).toBeNull());
    const next = noticeOf("b.md");
    await waitFor(() =>
      expect(within(next).getByRole("button", { name: "Open the file" })).toHaveFocus(),
    );
  });

  it("goes to the save's standing when no held file is left", async () => {
    const held = { path: "a.md", reason: "link", why: "it is a link", was: null, since: null };
    core([
      standing({ stage: "changed", secrets: [{ ...held, findings: [] }] }),
      standing({ stage: "saved" }),
    ]);
    render(<SavingView plane={PLANE} />);
    (await screen.findByRole("button", { name: "Open the file" })).focus();
    tellSaved();
    await waitFor(() => expect(screen.getByText("Saved")).toHaveFocus());
  });
});
