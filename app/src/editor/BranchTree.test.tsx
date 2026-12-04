// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { ASK_AGAIN_MS, BranchTree } from "./BranchTree";
import { drawnWith } from "../cascade.testkit";
import { ReferenceChats, type ChatsForReferences } from "../references";
import type {
  ChatTouching,
  FolderEntry,
  OpenChat,
  Panels as PanelsModel,
  Piece,
  PlaneId,
} from "../bindings";
import type { Place } from "../pieceViews";
import { countReactsCommits, counts, renderedBy } from "../reactCommits.testkit";
import { onTheWire } from "../chatEvents.testkit";
import { theFrameNow } from "../frame.testkit";

/**
 * **The file tab's tree carries the live marker too** (#1154, FM-6's follow-up): a chat touching a
 * file of the branch marks the file and its folders, as the explorer's rows do. The tab asks
 * where its branch is and which chats are open only once a chat touches something, so a quiet
 * project costs it nothing. The core is mocked; the marks themselves are `Explorer.touching`'s.
 */

countReactsCommits();

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

const PLANE = "/plane" as unknown as PlaneId;
const CUT: Place = { workspace: "alpha", repo: "svc", piece: "one" };
const REPO: Place = { workspace: "alpha", repo: "svc", piece: null };

const ONE: Piece = {
  piece: "one",
  path: "/plane/workspaces/alpha/.worktrees/svc/one",
  branch: "one",
  name: "one",
  wired: true,
  stale: false,
  said: "",
};

const PANELS = {
  workspace: "alpha",
  repos: ["svc"],
  paths: { svc: "/plane/workspaces/alpha/svc" },
} as unknown as PanelsModel;

const chat = (session: number, name: string, cwd: string): OpenChat =>
  ({ session, name, cwd, harness: "claude-code", profile: null, persona: null }) as OpenChat;

const entry = (name: string, kind: FolderEntry["kind"] = "file"): FolderEntry => ({
  name,
  kind,
  ignored: false,
  refused: null,
});

/** The core as the tab asks it; returns what it was asked, by command. `open` is read at each
 *  ask, so a test can add a chat to it later; the first `folderFails` folder lookups fail. */
function core(open: OpenChat[], folderFails = 0) {
  let lookups = 0;
  const asked: string[] = [];
  mockIPC(
    (cmd, args) => {
      const a = args as Record<string, string | null>;
      if (cmd === "branch_tree") {
        if (a.folder === "")
          return { entries: [entry("src", "folder"), entry("README.md")], more: 0 };
        return { entries: [], more: 0 };
      }
      if (cmd === "files_watch") return null;
      if (cmd === "project_icons_drawn") return null;
      if (cmd === "extension_icon_themes") return [];
      asked.push(cmd);
      if (cmd === "opened_chats") return [...open];
      if (cmd === "worktree_list") {
        lookups += 1;
        if (lookups <= folderFails) throw new Error("the listing is busy");
        return [ONE];
      }
      if (cmd === "workspace_panels") return PANELS;
      throw new Error(`unexpected ${cmd}`);
    },
    { shouldMockEvents: true },
  );
  return asked;
}

const touch = (session: number, path: string, plane: PlaneId = PLANE) =>
  act(async () => {
    await emit(...onTheWire("chat-touching", { plane, session, path } satisfies ChatTouching));
    // The touches are drawn at the next frame (`heldStore.ts`); this draws it now.
    theFrameNow();
  });

const markOn = (id: string) =>
  document.querySelector(`[data-row="${id}"] .touch-mark`)?.getAttribute("aria-label") ?? undefined;

describe("the file tab's live marker", () => {
  it("marks the file a chat in the branch touches, and the folders above it", async () => {
    const asked = core([chat(3, "fix login", ONE.path)]);
    render(<BranchTree plane={PLANE} place={CUT} onPick={() => {}} />);
    await screen.findByRole("row", { name: /^README\.md/ });
    // Nothing touched yet: nothing asked beyond the tree.
    expect(asked).toEqual([]);

    await touch(3, "src/lib.rs");

    const said = "fix login is working here now";
    await screen.findByRole("img", { name: said });
    expect(markOn("file:svc/one:src")).toBe(said);
    expect(markOn("file:svc/one:README.md")).toBeUndefined();
    expect(asked.sort()).toEqual(["opened_chats", "worktree_list"]);

    // A second touch by a chat already known asks nothing again.
    await touch(3, "README.md");
    expect(markOn("file:svc/one:README.md")).toBe(said);
    expect(asked).toHaveLength(2);
  });

  it("names the chat as its tab does, where the window lends the names", async () => {
    core([chat(3, "7", ONE.path)]);
    const lent: ChatsForReferences = {
      plane: PLANE,
      chats: [{ session: 3, name: "fix login" }],
      hand: () => {},
    };
    render(
      <ReferenceChats.Provider value={lent}>
        <BranchTree plane={PLANE} place={CUT} onPick={() => {}} />
      </ReferenceChats.Provider>,
    );
    await screen.findByRole("row", { name: /^README\.md/ });

    await touch(3, "README.md");

    await screen.findByRole("img", { name: "fix login is working here now" });
  });

  it("marks a repo's own folder by the clone's path", async () => {
    const asked = core([chat(4, "steward 4", PANELS.paths.svc)]);
    render(<BranchTree plane={PLANE} place={REPO} onPick={() => {}} />);
    await screen.findByRole("row", { name: /^README\.md/ });

    await touch(4, "README.md");

    await screen.findByRole("img", { name: "steward 4 is working here now" });
    expect(asked.sort()).toEqual(["opened_chats", "workspace_panels"]);
  });

  it("marks nothing for a chat elsewhere or another project's touch", async () => {
    const asked = core([chat(4, "steward 4", "/plane/workspaces/alpha/svc")]);
    render(<BranchTree plane={PLANE} place={CUT} onPick={() => {}} />);
    await screen.findByRole("row", { name: /^README\.md/ });

    await touch(3, "README.md", "/another" as unknown as PlaneId);
    expect(asked).toEqual([]);
    await touch(4, "README.md");
    // Let the asks answer, then see nothing marked.
    await act(async () => {
      await new Promise((done) => setTimeout(done, 20));
    });

    expect(asked.sort()).toEqual(["opened_chats", "worktree_list"]);
    expect(document.querySelector(".touch-mark")).toBeNull();
  });

  it("is not drawn again for a touch outside its branch, once it knows where that chat is (#4730)", async () => {
    core([chat(3, "fix login", ONE.path), chat(4, "steward 4", "/plane/workspaces/alpha/svc")]);
    render(<BranchTree plane={PLANE} place={CUT} onPick={() => {}} />);
    await screen.findByRole("row", { name: /^README\.md/ });
    // The first touches ask where the branch is and which chats are open.
    await touch(3, "README.md");
    await touch(4, "README.md");
    await act(async () => {
      await new Promise((done) => setTimeout(done, 20));
    });
    expect(markOn("file:svc/one:README.md")).toBe("fix login is working here now");

    Object.assign(counts, { rendered: 0, mounted: 0, unmounted: 0, commits: 0 });
    renderedBy.clear();
    await touch(4, "src/lib.rs");
    await touch(4, "Cargo.toml");

    expect(renderedBy.get("BranchTree") ?? 0).toBe(0);
    expect(counts.rendered).toBe(0);

    // A touch inside it still marks its row.
    await touch(3, "src/main.rs");
    expect(markOn("file:svc/one:src")).toBe("fix login is working here now");
  });

  /** The clock the window reads, moved by hand. */
  const clock = () => {
    let now = 1_000_000;
    vi.spyOn(Date, "now").mockImplementation(() => now);
    return (ms: number) => {
      now += ms;
    };
  };

  /** Lets the asks answer. */
  const settle = () =>
    act(async () => {
      await new Promise((done) => setTimeout(done, 20));
    });

  it("asks again, on a later touch, for a chat the open chats did not list yet (#1605)", async () => {
    const pass = clock();
    const open: OpenChat[] = [];
    const asked = core(open);
    render(<BranchTree plane={PLANE} place={CUT} onPick={() => {}} />);
    await screen.findByRole("row", { name: /^README\.md/ });

    // The chat touches a file before the list has it.
    await touch(3, "README.md");
    await settle();
    expect(asked.filter((cmd) => cmd === "opened_chats")).toHaveLength(1);
    expect(document.querySelector(".touch-mark")).toBeNull();

    // The list has it now. A touch right away does not ask again…
    open.push(chat(3, "fix login", ONE.path));
    await touch(3, "src/lib.rs");
    await settle();
    expect(asked.filter((cmd) => cmd === "opened_chats")).toHaveLength(1);

    // …and one a pause later does, and marks it.
    pass(ASK_AGAIN_MS);
    await touch(3, "README.md");

    await screen.findAllByRole("img", { name: "fix login is working here now" });
    expect(asked.filter((cmd) => cmd === "opened_chats")).toHaveLength(2);
  });

  it("asks again, on a later touch, for a folder it could not find (#1605)", async () => {
    const pass = clock();
    const asked = core([chat(3, "fix login", ONE.path)], 1);
    render(<BranchTree plane={PLANE} place={CUT} onPick={() => {}} />);
    await screen.findByRole("row", { name: /^README\.md/ });

    await touch(3, "README.md");
    await settle();
    expect(asked.filter((cmd) => cmd === "worktree_list")).toHaveLength(1);
    expect(document.querySelector(".touch-mark")).toBeNull();

    // Not on every touch: only one a pause after the lookup that failed.
    await touch(3, "src/lib.rs");
    await settle();
    expect(asked.filter((cmd) => cmd === "worktree_list")).toHaveLength(1);

    pass(ASK_AGAIN_MS);
    await touch(3, "README.md");

    await screen.findAllByRole("img", { name: "fix login is working here now" });
    expect(asked.filter((cmd) => cmd === "worktree_list")).toHaveLength(2);
    // A folder found is kept: later touches ask nothing more.
    pass(ASK_AGAIN_MS);
    await touch(3, "src/lib.rs");
    await settle();
    expect(asked.filter((cmd) => cmd === "worktree_list")).toHaveLength(2);
  });
});

describe("the file tab's tree, the tree family's (#2911)", () => {
  it("draws the file it shows chosen, and its folders' levels with a guide", async () => {
    core([]);
    render(<BranchTree plane={PLANE} place={CUT} picked="README.md" onPick={() => {}} />);
    const file = await screen.findByRole("row", { name: /^README\.md/ });
    const tree = screen.getByRole("treegrid", { name: /^Files of/ });
    expect(tree).toHaveAttribute("data-scope", "tree");

    expect(file.getAttribute("aria-selected")).toBe("true");
    expect(drawnWith(file, "background-color")).toBe("var(--list-selected)");
    expect(drawnWith(file, "box-shadow")).toContain("var(--list-selected-edge)");
    const folder = screen.getByRole("row", { name: /^src/ });
    // A folder is never chosen: a press on it opens or closes it.
    expect(folder).not.toHaveAttribute("aria-selected", "true");
    expect(drawnWith(folder, "background-color", { hover: true })).toBe("var(--surface-hover)");
    // A level is a step in by its depth, and each level above it draws a guide.
    for (const row of [file, folder]) {
      expect(row).toHaveAttribute("data-scope", "tree");
      expect(row).toHaveAttribute("aria-level", "1");
      expect(drawnWith(row, "padding-inline-start")).toContain("var(--tree-step)");
    }
  });

  it("picks a file on a press and on Enter, and opens a folder on one", async () => {
    core([]);
    const picked: string[] = [];
    render(<BranchTree plane={PLANE} place={CUT} onPick={(path) => picked.push(path)} />);
    const readme = await screen.findByRole("row", { name: /^README\.md/ });
    await userEvent.click(readme);
    expect(picked).toEqual(["README.md"]);
    // Enter on it picks it too, and Enter on the file shown shows it again.
    await userEvent.keyboard("{Enter}");
    expect(readme).toHaveFocus();
    expect(picked).toEqual(["README.md", "README.md"]);
    const src = screen.getByRole("row", { name: /^src/ });
    await userEvent.click(src);
    expect(src).toHaveAttribute("aria-expanded", "true");
    expect(picked).toEqual(["README.md", "README.md"]);
    // Enter on a folder closes it, and picks nothing.
    await userEvent.keyboard("{Enter}");
    expect(src).toHaveAttribute("aria-expanded", "false");
    expect(picked).toEqual(["README.md", "README.md"]);
  });

  it("shows the file shown again on a press, and stops the Tab on it", async () => {
    core([]);
    const picked: string[] = [];
    render(
      <BranchTree
        plane={PLANE}
        place={CUT}
        picked="README.md"
        onPick={(path) => picked.push(path)}
      />,
    );
    const readme = await screen.findByRole("row", { name: /^README\.md/ });
    await userEvent.tab();
    expect(readme).toHaveFocus();
    await userEvent.keyboard("{ArrowUp}");
    // The arrows never show a file.
    expect(picked).toEqual([]);
    await userEvent.click(readme);
    expect(picked).toEqual(["README.md"]);
  });
});
