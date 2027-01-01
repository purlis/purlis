// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { Explorer, fileFold } from "./Explorer";
import { keepTreeFolds } from "./explorerFolds";
import { forgetProjectViews } from "./projectViews";
import { ChatsHere, fixedChats, nothingKnown } from "./chatState";
import type {
  AheadBehind,
  BranchStatus,
  OpenChat,
  Panels as PanelsModel,
  Piece,
  PlaneId,
} from "./bindings";
import type { Catalogued, Offer } from "./actions";
import type { Place } from "./pieceViews";
import type { WorkspaceState } from "./workspaceState";
import { tipOf } from "./ui/tooltip/tooltip.testkit";

/**
 * **The branch cockpit** (FM-5, #1108): the render states the real-app scenario
 * (`workspace-explorer.e2e.ts`) does not reach on its fixture — a branch ahead of and behind its
 * base, a refused read, a Merge the catalogue cannot run, the chats working in the branch. The
 * core is mocked; what it answers for a real branch is `a_branch_says_how_far_it_is_from_its_base.rs`'s.
 */

afterEach(() => {
  cleanup();
  clearMocks();
  forgetProjectViews();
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
  branch: "fix/one",
  name: "fix/one",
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

const STATUS: BranchStatus = {
  refused: [],
  changes: [
    { path: "README.md", mark: "changed", from: null, uncommitted: true },
    { path: "src/new.rs", mark: "added", from: null, uncommitted: false },
  ],
  folders: [
    { folder: "", mark: "changed", count: 2 },
    { folder: "src", mark: "added", count: 1 },
  ],
  more: 0,
  base: "main",
};

const chat = (session: number, name: string, cwd: string): OpenChat =>
  ({ session, name, cwd, harness: "claude-code", profile: null, persona: null }) as OpenChat;

const WORKING = chat(3, "steward 3", "/plane/workspaces/alpha/.worktrees/svc/one/src");
const ELSEWHERE = chat(4, "steward 4", "/plane/workspaces/alpha/svc");

/** The core, answering how far the branch is with `apart`, or refusing with a string. */
function core(apart: AheadBehind | string, status: unknown = STATUS) {
  mockIPC(
    (cmd, args) => {
      // The branch's own folder holds src/ and README.md; src/ holds main.rs.
      if (cmd === "branch_tree")
        return (args as { folder?: string } | undefined)?.folder === "src"
          ? { entries: [{ name: "main.rs", kind: "file", ignored: false, refused: null }], more: 0 }
          : {
              entries: [
                { name: "src", kind: "folder", ignored: false, refused: null },
                { name: "README.md", kind: "file", ignored: false, refused: null },
              ],
              more: 0,
            };
      if (cmd === "branch_status") {
        if (typeof status === "string") throw status;
        return status;
      }
      if (cmd === "branch_ahead_behind") {
        if (typeof apart === "string") throw apart;
        return apart;
      }
      if (cmd === "files_watch" || cmd === "branch_watch") return null;
      throw new Error(`unexpected ${cmd}`);
    },
    { shouldMockEvents: true },
  );
}

const FOCUS: Place = { workspace: "alpha", repo: "svc", piece: "one" };

function offer(id: string, title: string, available = true): Offer {
  return {
    id,
    title,
    available,
    reason: available ? "" : "purlis found no project, so it cannot reach a branch.",
    does: { verb: "openProject" },
  };
}

function draw({
  offers = new Map(),
  onPress = () => {},
  onFocus = () => {},
  plane = PLANE,
  state = STATE,
}: {
  offers?: Catalogued;
  onPress?: (offer: Offer) => void;
  onFocus?: (focus: Place | undefined) => void;
  plane?: PlaneId;
  state?: WorkspaceState;
} = {}) {
  return render(cockpit({ offers, onPress, onFocus, plane, state }));
}

/** The cockpit as `draw` draws it, for drawing it again with other props. */
function cockpit({
  offers = new Map(),
  onPress = () => {},
  onFocus = () => {},
  plane,
  state = STATE,
}: {
  offers?: Catalogued;
  onPress?: (offer: Offer) => void;
  onFocus?: (focus: Place | undefined) => void;
  plane: PlaneId | undefined;
  state?: WorkspaceState;
}) {
  return (
    <ChatsHere.Provider value={fixedChats(nothingKnown)}>
      <Explorer
        plane={plane}
        workspace="alpha"
        state={state}
        chats={[WORKING, ELSEWHERE]}
        spot={undefined}
        onPick={() => {}}
        offers={offers}
        onPress={onPress}
        onReadAgain={() => {}}
        onOpenFile={() => {}}
        focus={FOCUS}
        onFocus={onFocus}
      />
    </ChatsHere.Provider>
  );
}

/** The narrowed head (N2.1, R-380): its surface, named for the place. */
const header = () => screen.getByRole("region", { name: "Explorer: only fix/one, svc" });
/** Line two's facts (R-381, R-440's later part). */
const facts = () => header().querySelector('[data-part-of="facts"]');

describe("the branch cockpit", () => {
  it("narrows the explorer to the branch: its state, then its folder's own rows with no lone Files row, and no chat (#1673, R-382)", async () => {
    core({ ahead: 2, behind: 1, base: "main" });
    draw();

    expect(screen.queryByRole("treegrid", { name: "Repos and branches" })).toBeNull();
    expect(
      within(header()).getByRole("heading", { name: "Explorer: only fix/one, svc" }),
    ).toHaveTextContent("Only fix/one");
    await waitFor(() => expect(facts()).toHaveTextContent("svc · ↑2 ↓1 · 2 changes"));

    const tree = screen.getByRole("treegrid", { name: "Files of fix/one in svc" });
    const rows = within(tree).getAllByRole("row");
    // Its files, open with nothing clicked. The chat working in it is the Chats view's.
    expect(rows.some((row) => row.textContent?.includes("steward"))).toBe(false);
    // No lone Files row (R-382): the folder's own rows start the tree, at its first level.
    const readme = await within(tree).findByRole("row", { name: /README\.md/ });
    const first = within(tree).getAllByRole("row")[0];
    expect(first).toHaveAccessibleName(/^src/);
    expect(first).toHaveAttribute("aria-level", "1");
    expect(readme).toHaveAttribute("aria-level", "1");
    expect(within(tree).queryByRole("row", { name: /^Files/ })).toBeNull();
  });

  it("draws no workspaces above the cockpit, and its head's way back out is Whole workspace (qw358, R-381)", async () => {
    core({ ahead: 0, behind: 0, base: "main" });
    draw();

    expect(screen.queryByRole("tree", { name: "Workspaces of this project" })).toBeNull();
    expect(screen.queryByRole("treegrid", { name: "Repos and branches" })).not.toBeInTheDocument();
    // No breadcrumb: the head names the place once (D8.13).
    expect(screen.queryByRole("navigation", { name: "Breadcrumb" })).toBeNull();
    expect(within(header()).getByRole("button", { name: "Whole workspace" })).toBeTruthy();
  });

  it("opens the narrowed folder whatever fold was kept for its row before (#8810)", async () => {
    // A branch row closed in an earlier cockpit, which drew it as its Files row: the narrowed
    // view draws no row for it, so nothing could open it again.
    keepTreeFolds(PLANE, {
      shut: new Set([fileFold("alpha", { repo: "svc", piece: "one", folder: "" })]),
    });
    core({ ahead: 0, behind: 0, base: "main" });
    draw();

    const tree = screen.getByRole("treegrid", { name: "Files of fix/one in svc" });
    await within(tree).findByRole("row", { name: /README\.md/ });
    expect(screen.queryByText(/^Reading the files of/)).toBeNull();
  });

  it("copies git's branch from the head (R-381)", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    core({ ahead: 0, behind: 0, base: "main" });
    draw();

    await userEvent.click(within(header()).getByRole("button", { name: "Copy branch name" }));
    expect(writeText).toHaveBeenCalledWith("fix/one");
  });

  it("names the place by the folder's name core made, and copies git's branch (#8804, D28.37)", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    core({ ahead: 0, behind: 0, base: "main" });
    const branch = "8804-narrow-the-head-to-the-folder-s-name-t7dxtpke";
    draw({
      state: {
        ...STATE,
        pieces: { svc: [{ ...ONE, branch, name: "Narrow the head to the folder's name" }] },
      },
    });

    const head = screen.getByRole("region", {
      name: "Explorer: only Narrow the head to the folder's name, svc",
    });
    await userEvent.click(within(head).getByRole("button", { name: "Copy branch name" }));
    expect(writeText).toHaveBeenCalledWith(branch);
  });

  it("never draws the folder's raw name before its repo's listing comes, only the repo's (#9089)", async () => {
    core({ ahead: 0, behind: 0, base: "main" });
    const view = draw({ state: { ...STATE, pieces: {} } });

    // The listing is still to come: the head names the repo alone, not `one`, the folder's own
    // name, which core would then word and so make the head flip.
    expect(screen.getByRole("region", { name: "Explorer: only svc" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: /only one/ })).toBeNull();

    view.rerender(
      cockpit({
        plane: PLANE,
        state: { ...STATE, pieces: { svc: [{ ...ONE, name: "Fix one" }] } },
      }),
    );
    expect(screen.getByRole("region", { name: "Explorer: only Fix one, svc" })).toBeInTheDocument();
  });

  it("copies nothing on a detached HEAD, never the folder's name (#8810)", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    core({ ahead: 0, behind: 0, base: "main" });
    // Core names a folder on no branch by its own name, as words (D28.37).
    draw({ state: { ...STATE, pieces: { svc: [{ ...ONE, branch: null, name: "One" }] } } });

    const head = screen.getByRole("region", { name: "Explorer: only One, svc" });
    const copy = within(head).getByRole("button", { name: "Copy branch name" });
    expect(copy).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(copy);
    expect(writeText).not.toHaveBeenCalled();
  });

  it("says both troubles when how far it is and what it changed both fail to read (#8810)", async () => {
    core("git could not count the branch", "git could not read the status");
    draw();

    const said = await within(header()).findByRole("alert");
    expect(said).toHaveTextContent("git could not count the branch");
    expect(said).toHaveTextContent("git could not read the status");
  });

  it("reads a status the core answers with null as no changes read yet, and draws on (#8810)", async () => {
    core({ ahead: 2, behind: 1, base: "main" }, null);
    draw();

    await waitFor(() => expect(facts()).toHaveTextContent(/^svc · ↑2 ↓1$/));
    expect(screen.getByRole("treegrid", { name: "Files of fix/one in svc" })).toBeInTheDocument();
  });

  it("says a branch with no base recorded has none, rather than a count", async () => {
    core({ ahead: 0, behind: 0, base: null });
    draw();

    await waitFor(() => expect(facts()).toHaveTextContent("svc · No base recorded"));
  });

  it("says a count the core stopped past its cap as that many or more (#1152)", async () => {
    core({ ahead: 10_001, behind: 1234, base: "main" });
    draw();

    await waitFor(() => expect(facts()).toHaveTextContent("svc · ↑10,000+ ↓1,234"));
  });

  it("says a count of exactly the cap as it is (#1152)", async () => {
    core({ ahead: 3, behind: 10_000, base: "main" });
    draw();

    await waitFor(() => expect(facts()).toHaveTextContent("svc · ↑3 ↓10,000"));
  });

  it("says why it could not read how far the branch is", async () => {
    core("charter could not read the branch: it took too long");
    draw();

    expect(await within(header()).findByRole("alert")).toHaveTextContent(/it took too long/);
  });

  it("runs the explorer's own Merge into main and Mark done rows from its head", async () => {
    core({ ahead: 1, behind: 0, base: "main" });
    const merge = offer("worktree.merge:svc/one", "Merge branch fix/one into svc…");
    const done = offer("worktree.done:svc/one", "Mark branch fix/one done", false);
    const onPress = vi.fn();
    draw({
      offers: new Map([
        [merge.id, merge],
        [done.id, done],
      ]),
      onPress,
    });

    await userEvent.click(within(header()).getByRole("button", { name: "Merge into main…" }));
    const doneButton = within(header()).getByRole("button", { name: "Mark done" });

    expect(onPress).toHaveBeenCalledWith(merge);
    // A row the catalogue cannot run is drawn, disabled, with why.
    expect(doneButton).toHaveAttribute("aria-disabled", "true");
    expect(tipOf(doneButton)).toContain("no project");
  });

  it("steps back out on Esc and on Whole workspace", async () => {
    core({ ahead: 0, behind: 0, base: "main" });
    const onFocus = vi.fn();
    draw({ onFocus });

    await userEvent.click(within(header()).getByRole("button", { name: "Whole workspace" }));
    expect(onFocus).toHaveBeenLastCalledWith(undefined);

    onFocus.mockClear();
    (await screen.findByRole("row", { name: /README\.md/ })).focus();
    await userEvent.keyboard("{Escape}");
    expect(onFocus).toHaveBeenLastCalledWith(undefined);
  });

  it("steps back out on one Esc from a file's row the keyboard is on", async () => {
    core({ ahead: 0, behind: 0, base: "main" });
    const onFocus = vi.fn();
    draw({ onFocus });
    const tree = screen.getByRole("treegrid", { name: "Files of fix/one in svc" });
    const readme = await within(tree).findByRole("row", { name: /README\.md/ });

    within(tree).getByRole("row", { name: /^src/ }).focus();
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(readme).toHaveFocus());
    // A file's path is the pointer's tooltip alone: no tooltip is up to spend the Esc on.
    expect(screen.queryByRole("tooltip")).toBeNull();
    await userEvent.keyboard("{Escape}");
    expect(onFocus).toHaveBeenLastCalledWith(undefined);
  });

  it("keeps its tree when the plane's read lands and its rows start dragging (#3532)", async () => {
    core({ ahead: 0, behind: 0, base: "main" });
    // Drawn before the window knows its plane: nothing is read, and no row is dragged yet. With
    // no lone Files row (R-382), the folder's rows come with the read.
    const { rerender } = render(cockpit({ plane: undefined }));
    const tree = screen.getByRole("treegrid", { name: "Files of fix/one in svc" });

    // The plane arrives: the tree is the same tree, and its rows can be dragged onto a chat.
    rerender(cockpit({ plane: PLANE }));
    const readme = await within(tree).findByRole("row", { name: /README\.md/ });
    expect(screen.getByRole("treegrid", { name: "Files of fix/one in svc" })).toBe(tree);
    act(() => readme.focus());
    expect(readme).toHaveFocus();
    expect(readme.getAttribute("draggable")).toBe("true");
  });

  it("moves between its rows with the arrows", async () => {
    core({ ahead: 0, behind: 0, base: "main" });
    draw();
    const tree = screen.getByRole("treegrid", { name: "Files of fix/one in svc" });
    const filesRow = await within(tree).findByRole("row", { name: /^src/ });
    const readme = await within(tree).findByRole("row", { name: /README\.md/ });

    filesRow.focus();
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(readme);
    await userEvent.keyboard("{ArrowUp}");
    expect(document.activeElement).toBe(filesRow);
  });

  it("closes a folder on ArrowLeft, and it stays closed", async () => {
    core({ ahead: 0, behind: 0, base: "main" });
    const cockpit = (chats: OpenChat[]) => (
      <ChatsHere.Provider value={fixedChats(nothingKnown)}>
        <Explorer
          plane={PLANE}
          workspace="alpha"
          state={STATE}
          chats={chats}
          spot={undefined}
          onPick={() => {}}
          offers={new Map()}
          onPress={() => {}}
          onReadAgain={() => {}}
          onOpenFile={() => {}}
          focus={FOCUS}
          onFocus={() => {}}
        />
      </ChatsHere.Provider>
    );
    const { rerender } = render(cockpit([WORKING, ELSEWHERE]));
    const tree = screen.getByRole("treegrid", { name: "Files of fix/one in svc" });
    const filesRow = () => within(tree).getByRole("row", { name: /^src/ });
    await within(tree).findByRole("row", { name: /^src/ });

    filesRow().focus();
    await userEvent.keyboard("{ArrowRight}");
    await within(tree).findByRole("row", { name: /main\.rs/ });
    await userEvent.keyboard("{ArrowLeft}");

    expect(filesRow().getAttribute("aria-expanded")).toBe("false");
    // Drawn again with what the window now says — a chat ended — and still closed.
    rerender(cockpit([ELSEWHERE]));
    expect(filesRow().getAttribute("aria-expanded")).toBe("false");
    expect(within(tree).queryByRole("row", { name: /main\.rs/ })).toBeNull();
  });

  it("lands the keyboard on the branch's row when Esc steps back out", async () => {
    core({ ahead: 0, behind: 0, base: "main" });
    function Focusable() {
      const [focus, setFocus] = useState<Place | undefined>(FOCUS);
      return (
        <Explorer
          plane={PLANE}
          workspace="alpha"
          state={STATE}
          chats={[WORKING, ELSEWHERE]}
          spot={undefined}
          onPick={() => {}}
          offers={new Map()}
          onPress={() => {}}
          onReadAgain={() => {}}
          onOpenFile={() => {}}
          focus={focus}
          onFocus={setFocus}
        />
      );
    }
    render(
      <ChatsHere.Provider value={fixedChats(nothingKnown)}>
        <Focusable />
      </ChatsHere.Provider>,
    );

    (await screen.findByRole("row", { name: /README\.md/ })).focus();
    await userEvent.keyboard("{Escape}");

    await screen.findByRole("treegrid", { name: "Repos and branches" });
    // The tree family draws its rows a moment after it knows of them.
    await waitFor(() =>
      expect((document.activeElement as HTMLElement | null)?.dataset.row).toBe("piece:svc/one"),
    );
  });

  it("stays when an open row menu takes the Esc", async () => {
    core({ ahead: 0, behind: 0, base: "main" });
    const onFocus = vi.fn();
    draw({ onFocus });
    const tree = screen.getByRole("treegrid", { name: "Files of fix/one in svc" });

    fireEvent.contextMenu(await within(tree).findByRole("row", { name: /README\.md/ }));
    const menu = await screen.findByRole("menu");
    within(menu).getAllByRole("menuitem")[0].focus();
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    expect(onFocus).not.toHaveBeenCalled();
    expect(screen.getByRole("treegrid", { name: "Files of fix/one in svc" })).toBeTruthy();
  });

  it("is drawn while its repo is still listed, and not once the repo is gone, refused or lists no such branch", () => {
    core({ ahead: 0, behind: 0, base: "main" });
    const drawWith = (state: WorkspaceState) =>
      render(
        <ChatsHere.Provider value={fixedChats(nothingKnown)}>
          <Explorer
            plane={PLANE}
            workspace="alpha"
            state={state}
            chats={[]}
            spot={undefined}
            onPick={() => {}}
            offers={new Map()}
            onPress={() => {}}
            onReadAgain={() => {}}
            focus={FOCUS}
            onFocus={() => {}}
          />
        </ChatsHere.Provider>,
      );
    const cockpitDrawn = () => screen.queryByRole("region", { name: /^Explorer: only / }) !== null;

    drawWith({ ...STATE, pieces: {}, piecesRefused: { svc: "git refused" } });
    expect(cockpitDrawn()).toBe(false);
    cleanup();
    drawWith({ ...STATE, panels: { ...PANELS, repos: [] }, pieces: {} });
    expect(cockpitDrawn()).toBe(false);
    cleanup();
    drawWith({ ...STATE, pieces: { svc: [] } });
    expect(cockpitDrawn()).toBe(false);
    cleanup();
    // Its repo's branches still on their way: the cockpit, named by its folder until then.
    drawWith({ ...STATE, pieces: {} });
    expect(cockpitDrawn()).toBe(true);
  });
});

/**
 * **A repo's own folder has a cockpit too, without Merge and Done** (#1152, D-1152-3): the
 * explorer narrowed to the clone itself — the branch it has checked out and how far that is from
 * its upstream, the chats working in it, and its files. Merge and Done act on a branch folder
 * purlis cut, so the header has neither, whatever the catalogue holds.
 */
describe("a repo's own folder's cockpit (#1152)", () => {
  const REPO: Place = { workspace: "alpha", repo: "svc", piece: null };
  const SVC = "/plane/workspaces/alpha/svc";
  const REPO_STATE: WorkspaceState = {
    ...STATE,
    panels: { ...PANELS, paths: { svc: SVC } },
    repos: {
      workspace: "alpha",
      cache_refused: null,
      repos: [
        {
          name: "svc",
          branch: "main",
          unborn: false,
          detached: null,
          upstream: "origin/main",
          ahead: 1,
          behind: 0,
          tracked: 0,
          untracked: 0,
          unreadable: null,
          ci: null,
          change: null,
          sigil: null,
          fetched_seconds_ago: null,
          not_fetched: "nothing has fetched this checkout",
        },
      ],
    },
  };
  const drawRepo = (state: WorkspaceState, offers: Catalogued = new Map()) =>
    render(
      <ChatsHere.Provider value={fixedChats(nothingKnown)}>
        <Explorer
          plane={PLANE}
          workspace="alpha"
          state={state}
          chats={[WORKING, ELSEWHERE]}
          spot={undefined}
          onPick={() => {}}
          offers={offers}
          onPress={() => {}}
          onReadAgain={() => {}}
          onOpenFile={() => {}}
          focus={REPO}
          onFocus={() => {}}
        />
      </ChatsHere.Provider>,
    );

  it("opens the repo's own folder when its row was closed in the one-repo workspace (#8810)", async () => {
    // The repo's row in a workspace of one repo, closed there: the same fold as the narrowed top.
    keepTreeFolds(PLANE, {
      shut: new Set([fileFold("alpha", { repo: "svc", piece: null, folder: "" })]),
    });
    core({ ahead: 1, behind: 0, base: "origin/main" });
    drawRepo(REPO_STATE);

    const tree = screen.getByRole("treegrid", { name: "Files of svc" });
    await within(tree).findByRole("row", { name: /README\.md/ });
    expect(screen.queryByText(/^Reading the files of/)).toBeNull();
  });

  it("narrows the explorer to the clone: its branch, its files, and no Merge or Done", async () => {
    core({ ahead: 1, behind: 0, base: "origin/main" });
    const merge = offer("worktree.merge:svc/one", "Merge branch fix/one into svc…");
    drawRepo(REPO_STATE, new Map([[merge.id, merge]]));

    const head = screen.getByRole("region", { name: "Explorer: only svc" });
    expect(within(head).getByRole("heading", { name: "Explorer: only svc" })).toBeTruthy();
    // A repo's own folder reads "on main", with none of Merge, Done and Copy branch name (R-381).
    await waitFor(() =>
      expect(head.querySelector('[data-part-of="facts"]')).toHaveTextContent(/^svc · on main/),
    );
    for (const name of ["Merge into main…", "Mark done", "Copy branch name"])
      expect(within(head).queryByRole("button", { name })).toBeNull();

    const tree = screen.getByRole("treegrid", { name: "Files of svc" });
    const rows = within(tree).getAllByRole("row");
    expect(rows.some((row) => row.textContent?.includes("steward"))).toBe(false);
    await within(tree).findByRole("row", { name: /README\.md/ });
  });

  it("stands while the workspace holds the repo, and not once it is gone", () => {
    core({ ahead: 0, behind: 0, base: null });
    drawRepo(REPO_STATE);
    expect(screen.queryByRole("region", { name: "Explorer: only svc" })).not.toBeNull();
    cleanup();

    drawRepo({ ...REPO_STATE, panels: { ...PANELS, repos: [] } });
    expect(screen.queryByRole("region", { name: "Explorer: only svc" })).toBeNull();
  });
});

describe("the cockpit beside the Repos view (#1737)", () => {
  const TROUBLED: WorkspaceState = { ...STATE, trouble: "git status timed out in svc" };
  const drawn = (part: "whole" | "explorer" | "repos") => (
    <Explorer
      part={part}
      plane={PLANE}
      workspace="alpha"
      state={TROUBLED}
      chats={[WORKING, ELSEWHERE]}
      spot={undefined}
      onPick={() => {}}
      offers={new Map()}
      onPress={() => {}}
      onReadAgain={() => {}}
      onOpenFile={() => {}}
      focus={FOCUS}
      onFocus={() => {}}
    />
  );
  const said = () => document.querySelectorAll('[data-cause="workspace-read:alpha"]').length;

  it("says the workspace's refused read once, in the Repos view, as the window draws both", () => {
    core({ ahead: 0, behind: 0, base: "main" });
    render(
      <ChatsHere.Provider value={fixedChats(nothingKnown)}>
        {drawn("explorer")}
        {drawn("repos")}
      </ChatsHere.Provider>,
    );
    // The cockpit is Explorer's; the Repos view keeps its tree, and the trouble with it.
    expect(screen.getByRole("region", { name: "Explorer: only fix/one, svc" })).toBeTruthy();
    expect(screen.getByRole("treegrid", { name: "Repos and branches" })).toBeTruthy();
    expect(said()).toBe(1);
    expect(
      within(screen.getByTestId("repos-view")).getByText("git status timed out in svc"),
    ).toBeTruthy();
  });

  it("still says it in the cockpit of an Explorer drawn whole", () => {
    core({ ahead: 0, behind: 0, base: "main" });
    render(
      <ChatsHere.Provider value={fixedChats(nothingKnown)}>{drawn("whole")}</ChatsHere.Provider>,
    );
    expect(said()).toBe(1);
  });
});
