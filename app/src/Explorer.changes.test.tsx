// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { Explorer } from "./Explorer";
import { ChatsHere, fixedChats, nothingKnown } from "./chatState";
import type { BranchStatus, FolderEntry, Panels as PanelsModel, Piece, PlaneId } from "./bindings";
import type { WorkspaceState } from "./workspaceState";

/**
 * **What a branch changed, in the explorer** (FM-4): the render states the real-app scenario
 * (`workspace-explorer.e2e.ts`) does not reach on its fixture — a file the branch deleted, a
 * rename's source, a folder's count, *Changed only* down several folders, and the filter keeping
 * the folders on the way to a match. The core is mocked; what it answers for a real branch is
 * `a_branch_marks_what_it_changed.rs`'s.
 */

afterEach(() => {
  cleanup();
  clearMocks();
});

const PLANE = "/plane" as unknown as PlaneId;

const PANELS: PanelsModel = {
  workspace: "alpha",
  repos: ["svc"],
  paths: {},
  absent: [],
  refused: [],
  todos: [],
  todos_refused: null,
  done_todos: [],
  personas: [],
  persona: "steward",
  sessions: [],
  contributed: [],
};

const ONE: Piece = {
  piece: "one",
  path: "/plane/workspaces/alpha/.worktrees/svc/one",
  branch: "one",
  wired: true,
  stale: false,
  said: "",
};

const STATE: WorkspaceState = {
  panels: PANELS,
  repos: { workspace: "alpha", repos: [], cache_refused: null },
  pieces: { svc: [ONE] },
  piecesRefused: {},
  reading: false,
};

const file = (name: string): FolderEntry => ({ name, kind: "file", ignored: false, refused: null });
const folder = (name: string): FolderEntry => ({
  name,
  kind: "folder",
  ignored: false,
  refused: null,
});

/** A branch that changed README.md, added src/deep/new.rs, deleted src/gone.rs and renamed
 *  lib/old.rs to lib/new.rs. */
const CHANGED: BranchStatus = {
  refused: [],
  changes: [
    { path: "README.md", mark: "changed", from: null, uncommitted: true },
    { path: "lib/new.rs", mark: "renamed", from: "lib/old.rs", uncommitted: false },
    { path: "src/deep/new.rs", mark: "added", from: null, uncommitted: true },
    { path: "src/gone.rs", mark: "deleted", from: null, uncommitted: true },
  ],
  folders: [
    { folder: "", mark: "changed", count: 4 },
    { folder: "lib", mark: "renamed", count: 1 },
    { folder: "src", mark: "changed", count: 2 },
    { folder: "src/deep", mark: "added", count: 1 },
  ],
  more: 0,
  base: "main",
};

/** The core: the branch's folders by `<folder>`, and what it changed. */
function core(folders: Record<string, FolderEntry[]>, status: { now: BranchStatus }) {
  const asked: string[] = [];
  mockIPC(
    (cmd, args) => {
      const a = args as Record<string, string | null>;
      if (cmd === "branch_tree") {
        asked.push(`tree:${a.folder}`);
        return { entries: folders[a.folder ?? ""] ?? [], more: 0 };
      }
      if (cmd === "branch_status") {
        asked.push("status");
        return status.now;
      }
      if (cmd === "files_watch" || cmd === "branch_watch") return null;
      throw new Error(`unexpected ${cmd}`);
    },
    { shouldMockEvents: true },
  );
  return asked;
}

function draw() {
  render(
    <ChatsHere.Provider value={fixedChats(nothingKnown)}>
      <Explorer
        plane={PLANE}
        workspace="alpha"
        state={STATE}
        chats={[]}
        // Branch `one`, picked: the Files section draws its files (#1677).
        spot={{ repo: "svc", piece: "one", path: ONE.path }}
        onPick={() => {}}
        offers={new Map()}
        onPress={() => {}}
        onReadAgain={() => {}}
        onOpenFile={() => {}}
      />
    </ChatsHere.Provider>,
  );
}

const tree = () => screen.getByRole("treegrid", { name: /^Files of / });
const row = (id: string) => {
  const found = tree().querySelector<HTMLElement>(`[data-row="${id}"]`);
  if (found === null) throw new Error(`no row ${id}`);
  return found;
};
const named = (name: string) => within(tree()).findByRole("row", { name: new RegExp(name) });
const drawnNames = () =>
  [...tree().querySelectorAll<HTMLElement>('[data-row^="file:svc/one:"]')].map(
    (one) => one.dataset.row,
  );

const TOP = {
  "": [folder("lib"), folder("src"), file("README.md")],
  lib: [file("new.rs")],
  src: [folder("deep"), file("keep.rs")],
};

describe("what a branch changed, in the explorer", () => {
  it("marks each file with what the branch did to it and each folder with how many it holds", async () => {
    core(TOP, { now: CHANGED });
    draw();
    await userEvent.click(await named("^lib"));
    await userEvent.click(await named("^src"));

    expect(await named("^README.md")).toHaveAccessibleName("README.md changed");
    expect(await named("^new.rs")).toHaveAccessibleName("new.rs renamed from lib/old.rs");
    expect(await named("^src")).toHaveAccessibleName("src 2 changes");
    // The branch's own folder is the view's title, and what stands beside it carries its count
    // (#3343).
    const beside = document.querySelector('[data-section="files"] .head-beside');
    expect(beside).toHaveTextContent("svc · one");
    expect(beside?.querySelector(".change-mark")).toHaveAccessibleName("4 changes");
    expect(row("file:svc/one:src/keep.rs")).toHaveAccessibleName("keep.rs");
  });

  it("draws a file the branch deleted where it was, and it does not open", async () => {
    core(TOP, { now: CHANGED });
    draw();
    await userEvent.click(await named("^src"));

    const gone = await named("^gone.rs");

    expect(gone).toHaveAttribute("aria-disabled", "true");
    expect(gone).toHaveTextContent("deleted on this branch");
    expect(gone).toHaveAttribute("data-mark", "deleted");
  });

  it("collapses to what the branch changed, every folder of it open, with no folder read", async () => {
    const asked = core(TOP, { now: CHANGED });
    draw();
    await named("^README.md");
    // The branch's own folder and the clone's, which is held for a widen (R-559): both read.
    await waitFor(() => expect(asked.filter((one) => one === "tree:")).toHaveLength(2));
    const before = asked.length;

    await userEvent.click(screen.getByRole("button", { name: "Changed only" }));

    await waitFor(() =>
      expect(drawnNames()).toEqual([
        "file:svc/one:lib",
        "file:svc/one:lib/new.rs",
        "file:svc/one:src",
        "file:svc/one:src/deep",
        "file:svc/one:src/deep/new.rs",
        "file:svc/one:src/gone.rs",
        "file:svc/one:README.md",
      ]),
    );
    expect(asked.slice(before).filter((one) => one.startsWith("tree:"))).toEqual([]);
  });

  it("says when a branch changed nothing", async () => {
    core(TOP, {
      now: { changes: [], refused: [], folders: [], more: 0, base: "main" },
    });
    draw();
    await named("^README.md");
    await userEvent.click(screen.getByRole("button", { name: "Changed only" }));

    expect(await screen.findByText("Nothing changed")).toBeInTheDocument();
  });

  it("counts the changes past the most the core marks under Changed only", async () => {
    core(TOP, { now: { ...CHANGED, more: 12_345 } });
    draw();
    await named("^README.md");

    await userEvent.click(screen.getByRole("button", { name: "Changed only" }));

    expect(await screen.findByText("12,345 more changes not shown")).toBeInTheDocument();
  });
});

describe("a path the branch changed that purlis names and does not read (#704)", () => {
  const WHY =
    "Named and not read: a folder on its path is called .git, the name git keeps for its own folder.";
  const REFUSED: BranchStatus = {
    ...CHANGED,
    refused: [{ path: "vendor/.GIT/hooks/x", mark: "added", why: WHY, uncommitted: true }],
  };
  const refusedRows = () => screen.queryAllByTestId("explorer-refused-row");

  it("is drawn under the branch's files as a line, with its mark and why, and is no row to act on", async () => {
    core(TOP, { now: REFUSED });
    draw();

    const [one] = await screen.findAllByTestId("explorer-refused-row");
    expect(one).toHaveTextContent("vendor/.GIT/hooks/x");
    expect(one).toHaveTextContent("added");
    expect(one).toHaveTextContent("not committed");
    expect(one).toHaveTextContent(WHY);
    // A line of the tree (#2911): read by the arrows in its place, holding nothing to press,
    // open, drag or pick.
    expect(one).toHaveAttribute("data-line");
    expect(within(one).queryByRole("button")).toBeNull();
    expect(within(one).queryByRole("link")).toBeNull();
    expect(one).not.toHaveAttribute("data-pick");
    expect(one).not.toHaveAttribute("data-row");
    expect(drawnNames()).not.toContain("file:svc/one:vendor");
  });

  it("is drawn under Changed only too, and a branch whose only change it is did not change nothing", async () => {
    core(TOP, {
      now: { changes: [], refused: REFUSED.refused, folders: [], more: 0, base: "main" },
    });
    draw();
    await named("^README.md");
    await userEvent.click(screen.getByRole("button", { name: "Changed only" }));

    await waitFor(() => expect(refusedRows()).toHaveLength(1));
    expect(screen.queryByText("Nothing changed")).toBeNull();
  });

  it("is narrowed by the filter like a file row", async () => {
    core(TOP, { now: REFUSED });
    draw();
    await screen.findAllByTestId("explorer-refused-row");

    await userEvent.type(screen.getByLabelText("Filter files"), "readme");

    await waitFor(() => expect(refusedRows()).toHaveLength(0));
    // On a picked branch the box narrows its tree (D-3343-1): the file that matches is still a
    // row of it, the folders that hold none are gone, and the tree's toggles stay.
    expect(await named("^README.md")).toBeInTheDocument();
    expect(row("file:svc/one:README.md")).toBeInTheDocument();
    expect(tree().querySelector('[data-row="file:svc/one:lib"]')).toBeNull();
    expect(screen.queryByRole("grid", { name: "Files found" })).toBeNull();
    expect(screen.getByRole("button", { name: "Changed only" })).toBeInTheDocument();
  });

  it("draws the first fifty and counts the rest", async () => {
    const many = Array.from({ length: 53 }, (_, at) => ({
      path: `v/.git/${String(at).padStart(2, "0")}`,
      mark: "added" as const,
      why: WHY,
      uncommitted: false,
    }));
    core(TOP, { now: { ...CHANGED, refused: many } });
    draw();

    await waitFor(() => expect(refusedRows()).toHaveLength(50));
    expect(screen.getByText("3 more named and not read")).toBeInTheDocument();
  });
});
