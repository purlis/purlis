// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { Explorer, type Spot } from "./Explorer";
import { ChatsHere, fixedChats, nothingKnown } from "./chatState";
import type {
  ExtensionTheme,
  FolderEntry,
  Panels as PanelsModel,
  Piece,
  PlaneId,
} from "./bindings";
import { forgetProjectThemes } from "./projectTheme";
import type { Place } from "./pieceViews";
import type { WorkspaceState } from "./workspaceState";
import type { Offer } from "./actions";
import { drawnWith } from "./cascade.testkit";
import { forgetLastRead, readAt } from "./editor/lastRead";
import { rowName } from "./menus.testkit";

/**
 * **A branch's files in the explorer** (FM-1): the render states the real-app scenario
 * (`workspace-explorer.e2e.ts`) does not reach on its fixture — a file charter refuses, what git
 * ignores, and a folder read again when the core says it moved. The core is mocked here; what it
 * answers for a real branch is `a_branch_expands_into_its_files.rs`'s.
 */

afterEach(() => {
  cleanup();
  clearMocks();
  forgetProjectThemes();
  forgetLastRead();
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

const entry = (name: string, on: Partial<FolderEntry> = {}): FolderEntry => ({
  name,
  kind: "file",
  ignored: false,
  refused: null,
  ...on,
});

/** The core, as the tree asks it: what each folder holds, by `<piece>:<folder>`. */
function core(
  folders: Record<string, FolderEntry[]>,
  more: Record<string, number> = {},
  icons: { pick: string | null; offered: ExtensionTheme[] } = { pick: null, offered: [] },
) {
  const asked: string[] = [];
  mockIPC(
    (cmd, args) => {
      const a = args as Record<string, string | null>;
      if (cmd === "branch_tree") {
        const key = `${a.piece ?? ""}:${a.folder}`;
        asked.push(key);
        return { entries: folders[key] ?? [], more: more[key] ?? 0 };
      }
      if (cmd === "files_watch") return null;
      if (cmd === "project_icons_drawn") return icons.pick;
      if (cmd === "extension_icon_themes") return icons.offered;
      throw new Error(`unexpected ${cmd}`);
    },
    { shouldMockEvents: true },
  );
  return asked;
}

/** The workspace with a second repo: each repo's own folder is a row of its own (#3343). */
const TWO_REPOS: WorkspaceState = {
  ...STATE,
  panels: { ...PANELS, repos: ["svc", "tool"] },
  pieces: { svc: [ONE], tool: [] },
};

/** Branch `one`, picked: the *Files* section draws its files (#1677). */
const PICKED: Spot = { repo: "svc", piece: "one", path: ONE.path };

function draw(
  onOpenFile = vi.fn(),
  onPress: (offer: Offer) => void = () => {},
  /** `null` for the workspace itself, nothing picked. */
  spot: Spot | null = PICKED,
  state: WorkspaceState = STATE,
) {
  render(
    <ChatsHere.Provider value={fixedChats(nothingKnown)}>
      <Explorer
        plane={PLANE}
        workspace="alpha"
        state={state}
        chats={[]}
        spot={spot ?? undefined}
        onPick={() => {}}
        offers={new Map()}
        onPress={onPress}
        onReadAgain={() => {}}
        onOpenFile={onOpenFile}
      />
    </ChatsHere.Provider>,
  );
  return onOpenFile;
}

const tree = () => screen.getByRole("treegrid", { name: /^Files of / });
const row = (id: string) => {
  const found = tree().querySelector<HTMLElement>(`[data-row="${id}"]`);
  if (found === null) throw new Error(`no row ${id}`);
  return found;
};
const named = (name: string) => within(tree()).findByRole("row", { name: new RegExp(name) });

/** The reads of the picked branch's folders: the workspace's one clone's own folder (`:`), which
 *  the window holds while it is narrowed so a widen reads it not again (R-559), left out. */
const ofTheBranch = (asked: readonly string[]) => asked.filter((key) => !key.startsWith(":"));

describe("a branch's files in the explorer", () => {
  it("reads a folder only when it is opened, and opens a file in its tab", async () => {
    const asked = core({
      "one:": [entry("src", { kind: "folder" }), entry("README.md")],
      "one:src": [entry("lib.rs")],
    });
    const opened = draw();
    // The picked branch's own folder is the section's first level, read at once.
    await named("^src");
    expect(ofTheBranch(asked)).toEqual(["one:"]);
    // The wide view's own first level, held while narrowed, is read once (R-559).
    await waitFor(() => expect(asked.filter((key) => key === ":")).toEqual([":"]));

    await userEvent.click(await named("^src"));
    await userEvent.click(await named("^lib.rs"));

    expect(ofTheBranch(asked)).toEqual(["one:", "one:src"]);
    expect(opened).toHaveBeenCalledWith(
      { workspace: "alpha", repo: "svc", piece: "one" },
      "src/lib.rs",
    );
  });

  it("draws a folder's chevron in a box centred on its row, closed or open, at every depth (qw358)", async () => {
    // The operator's screenshot: each folder's `>` stood above its name. The box is the tree
    // family's twist (`ui/tree`), as high as its row, with its chevron in its middle.
    core({
      "one:": [entry("src", { kind: "folder" }), entry("docs", { kind: "folder" })],
      "one:src": [entry("deep", { kind: "folder" })],
    });
    draw();
    await userEvent.click(await named("^src"));
    await named("^deep");

    const folders = ["file:svc/one:src", "file:svc/one:docs", "file:svc/one:src/deep"].map(row);
    expect(folders.map((one) => one.getAttribute("aria-expanded"))).toEqual([
      "true",
      "false",
      "false",
    ]);
    expect(folders.map((one) => one.getAttribute("aria-level"))).toEqual(["1", "1", "2"]);
    for (const folder of folders) {
      const twist = folder.querySelector<HTMLElement>('[data-part="twist"]');
      if (twist === null) throw new Error(`no twist on ${folder.dataset.row}`);
      expect(folder).toHaveAttribute("data-scope", "tree");
      expect(drawnWith(folder, "align-items")).toBe("center");
      // React Aria's toggle, named for what it does, and never a Tab stop.
      expect(twist.tagName).toBe("BUTTON");
      expect(twist).toHaveAttribute("tabindex", "-1");
      expect(twist.querySelector(":scope > svg")).not.toBeNull();
      expect(drawnWith(twist, "display")).toBe("inline-flex");
      expect(drawnWith(twist, "block-size")).toBe("100%");
      expect(drawnWith(twist, "inset-block")).toBe("0");
      expect(drawnWith(twist, "align-items")).toBe("center");
    }
  });

  it("opens a file of the repo's own folder as the repo's, with no branch folder named", async () => {
    core({ ":": [entry("README.md")] });
    // With the workspace itself picked, each of its repos' own folders is a row (#3343).
    const opened = draw(vi.fn(), () => {}, null, TWO_REPOS);

    await userEvent.click(row("file:svc/:"));
    await userEvent.click(await named("^README.md"));

    expect(opened).toHaveBeenCalledWith(
      { workspace: "alpha", repo: "svc", piece: null },
      "README.md",
    );
  });

  it("draws a file purlis will not open with its reason, and pressing it opens nothing", async () => {
    core({
      "one:": [
        entry("away.txt", {
          kind: "link",
          refused: "a link out of the branch's folder, so purlis does not follow it",
        }),
      ],
    });
    const opened = draw();

    const away = await named("^away.txt");
    await userEvent.click(away);

    expect(away).toHaveTextContent("a link out of the branch's folder");
    expect(away).toHaveAttribute("aria-disabled", "true");
    expect(opened).not.toHaveBeenCalled();
  });

  it("hides what git ignores until asked, then draws it dimmed and never opens it", async () => {
    core({
      "one:": [
        entry("target", { kind: "folder", ignored: true }),
        entry(".env", { ignored: true, refused: "ignored by git, so purlis does not open it" }),
        entry("README.md"),
      ],
    });
    const opened = draw();
    await named("^README.md");

    expect(within(tree()).queryByRole("row", { name: /^\.env/ })).toBeNull();
    expect(within(tree()).queryByRole("row", { name: /^target/ })).toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Show ignored files" }));
    const env = await named("^\\.env");
    await userEvent.click(env);

    expect(screen.getByRole("button", { name: "Show ignored files" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(env).toHaveAttribute("data-ignored");
    expect(await named("^target")).toBeInTheDocument();
    expect(opened).not.toHaveBeenCalled();
  });

  it("reads an open folder again when the core says it moved", async () => {
    const folders: Record<string, FolderEntry[]> = { "one:": [entry("README.md")] };
    const asked = core(folders);
    draw();
    await named("^README.md");

    folders["one:"] = [entry("README.md"), entry("new.rs")];
    await act(() =>
      emit("files-changed", {
        folders: [{ plane: PLANE, workspace: "alpha", repo: "svc", piece: "one", folder: "" }],
      }),
    );

    expect(await named("^new.rs")).toBeInTheDocument();
    expect(ofTheBranch(asked)).toEqual(["one:", "one:"]);

    // And a file removed goes.
    folders["one:"] = [entry("new.rs")];
    await act(() =>
      emit("files-changed", {
        folders: [{ plane: PLANE, workspace: "alpha", repo: "svc", piece: "one", folder: "" }],
      }),
    );

    await vi.waitFor(() =>
      expect(within(tree()).queryByRole("row", { name: /^README.md/ })).toBeNull(),
    );
  });

  it("says a branch is not watched for changes until the core watches it again", async () => {
    // #1727: the reader paused the branch, so the core could not find its folder to watch. The
    // tree would look live while nothing it drew could move: it says so once, on the branch's
    // topmost open folder, until the core says the folders are watched again.
    core({
      "one:": [entry("src", { kind: "folder" }), entry("README.md")],
      "one:src": [entry("lib.rs")],
    });
    draw();
    await userEvent.click(await named("^src"));
    await named("^lib.rs");
    const at = (folder: string) => ({
      plane: PLANE,
      workspace: "alpha",
      repo: "svc",
      piece: "one",
      folder,
    });
    const said = () => within(tree()).queryAllByText(/not shown yet/);
    expect(said()).toHaveLength(0);

    await act(() => emit("files-unwatched", { folders: [at(""), at("src")], refused: [] }));

    await waitFor(() => expect(said()).toHaveLength(1));
    expect(said()[0]).toHaveTextContent(
      "Changes on disk are not shown yet: purlis watches this branch again once it can read it.",
    );

    await act(() => emit("files-unwatched", { folders: [], refused: [] }));

    await vi.waitFor(() => expect(said()).toHaveLength(0));
  });

  it("says a folder the platform would not watch, where it is, and how to try again", async () => {
    // #1160: the platform refused one watch and took the rest. Only that folder cannot move, so
    // the tree says it there, not as the whole branch, and names the way to ask again.
    core({
      "one:": [entry("src", { kind: "folder" }), entry("README.md")],
      "one:src": [entry("lib.rs")],
    });
    draw();
    await userEvent.click(await named("^src"));
    await named("^lib.rs");
    const src = { plane: PLANE, workspace: "alpha", repo: "svc", piece: "one", folder: "src" };
    const said = () => within(tree()).queryAllByTestId("unwatched");

    await act(() => emit("files-unwatched", { folders: [src], refused: [src] }));

    await waitFor(() => expect(said()).toHaveLength(1));
    expect(said()[0]).toHaveTextContent(
      "Changes on disk in this folder are not shown: the system would not watch it. Close and open it to try again.",
    );
    expect(within(tree()).queryByText(/once it can read it/)).toBeNull();

    await act(() => emit("files-unwatched", { folders: [], refused: [] }));

    await vi.waitFor(() => expect(said()).toHaveLength(0));
  });

  it("says the platform would not watch a branch's every open folder, not that the branch waits", async () => {
    // #1160: the core says which folders the platform refused. Every open folder of the branch
    // refused is not a branch the core is still finding: the tree says the folder sentence,
    // once, on the topmost, rather than guessing "branch" from how much is unwatched.
    core({
      "one:": [entry("src", { kind: "folder" }), entry("README.md")],
      "one:src": [entry("lib.rs")],
    });
    draw();
    await userEvent.click(await named("^src"));
    await named("^lib.rs");
    const at = (folder: string) => ({
      plane: PLANE,
      workspace: "alpha",
      repo: "svc",
      piece: "one",
      folder,
    });
    const said = () => within(tree()).queryAllByTestId("unwatched");

    const both = [at(""), at("src")];
    await act(() => emit("files-unwatched", { folders: both, refused: both }));

    await waitFor(() => expect(said()).toHaveLength(1));
    expect(said()[0]).toHaveTextContent(
      "Changes on disk in this folder are not shown: the system would not watch it. Close and open it to try again.",
    );
    expect(within(tree()).queryByText(/once it can read it/)).toBeNull();
  });

  it("draws what a folder held once it was watched, when it changed before the watch held", async () => {
    // #1427: a folder made in a branch while its folder was being opened. Read before the core
    // watched it, the folder was drawn without the new one, and no event ever came for a change
    // made before the watch: the tree stayed wrong until something else moved there.
    const disk: Record<string, FolderEntry[]> = { "one:": [entry("README.md")] };
    const asked: string[] = [];
    const watches: (() => void)[] = [];
    mockIPC(
      (cmd, args) => {
        const a = args as Record<string, string | null>;
        if (cmd === "branch_tree") {
          const key = `${a.piece ?? ""}:${a.folder}`;
          asked.push(key);
          return { entries: disk[key] ?? [], more: 0 };
        }
        // The core answers once the folder is watched, which takes a moment.
        if (cmd === "files_watch")
          return new Promise<null>((held) => watches.push(() => held(null)));
        if (cmd === "project_icons_drawn") return null;
        if (cmd === "extension_icon_themes") return [];
        throw new Error(`unexpected ${cmd}`);
      },
      { shouldMockEvents: true },
    );
    draw();
    await vi.waitFor(() => expect(watches.length).toBeGreaterThan(0));

    // An agent makes a folder in the branch before the watch holds: no event will say so.
    disk["one:"] = [entry("README.md"), entry("shell-here", { kind: "folder" })];
    await act(async () => {
      for (const held of watches.splice(0)) held();
    });

    expect(await named("^shell-here")).toBeInTheDocument();
    expect(await named("^README.md")).toBeInTheDocument();
  });

  it("opens a folder whose name holds a line break", async () => {
    const asked = core({
      "one:": [entry("a\nb", { kind: "folder" })],
      "one:a\nb": [entry("inside.md")],
    });
    draw();
    // Found by its id: a selector cannot spell a line break as plainly.
    const folder = await waitFor(() => {
      const found = [...tree().querySelectorAll<HTMLElement>("[data-row]")].find(
        (one) => one.dataset.row === "file:svc/one:a\nb",
      );
      if (found === undefined) throw new Error("no row for the folder yet");
      return found;
    });
    await userEvent.click(folder);

    expect(await named("^inside.md")).toBeInTheDocument();
    expect(ofTheBranch(asked)).toEqual(["one:", "one:a\nb"]);
  });

  it("draws a folder's first entries and counts the rest it holds", async () => {
    core({ "one:": [entry("a.md")] }, { "one:": 12_345 });
    draw();

    expect(await screen.findByText("12,345 more not shown")).toBeInTheDocument();
  });

  it("Home and End reach the ends of the tree from a file row", async () => {
    core({ "one:": [entry("a.md"), entry("b.md")] });
    draw();
    await named("^b.md");

    row("file:svc/one:a.md").focus();
    await userEvent.keyboard("{End}");
    expect(row("file:svc/one:b.md")).toHaveFocus();
    await userEvent.keyboard("{Home}");
    expect(row("file:svc/one:a.md")).toHaveFocus();
  });

  it("says beside an ignored file why it does not open, once ignored files are shown", async () => {
    core({
      "one:": [
        entry(".env", { ignored: true, refused: "ignored by git, so purlis does not open it" }),
      ],
    });
    draw();
    await userEvent.click(await screen.findByRole("button", { name: "Show ignored files" }));

    expect(await named("^\\.env")).toHaveTextContent("ignored by git, so purlis does not open it");
  });

  it("moves through files with the arrows and opens one with Enter", async () => {
    core({ "one:": [entry("a.md"), entry("b.md")] });
    const opened = draw();
    await named("^b.md");

    row("file:svc/one:a.md").focus();
    await userEvent.keyboard("{ArrowDown}{Enter}");

    expect(opened).toHaveBeenCalledWith({ workspace: "alpha", repo: "svc", piece: "one" }, "b.md");
    // A first-level row has no parent row to climb to: the section's heading stands for it.
    await userEvent.keyboard("{ArrowLeft}");
    expect(row("file:svc/one:b.md")).toHaveFocus();
  });
});

/** The icon a row is drawn with: its symbol's name in the icon theme (FM-3). */
const iconOf = (row: HTMLElement) => row.querySelector("svg.file-icon")?.getAttribute("data-icon");

describe("a branch's files are drawn with the project's icon theme (FM-3)", () => {
  const FOLDERS = {
    "one:": [entry("src", { kind: "folder" }), entry("README.md"), entry("notes.zzz")],
    "one:src": [entry("lib.rs")],
  };

  it("draws charter's own icons for a file's type and a folder's name", async () => {
    core(FOLDERS);
    draw();
    const src = await named("^src");
    expect(iconOf(src)).toBe("folder-src");
    expect(iconOf(await named("^README.md"))).toBe("readme");
    expect(iconOf(await named("^notes.zzz"))).toBe("file");
    await userEvent.click(src);
    expect(iconOf(src)).toBe("folder-src-open");
    expect(iconOf(await named("^lib.rs"))).toBe("rust");
  });

  it("draws the icon theme an extension contributes when the project picks it", async () => {
    const square = { viewBox: "0 0 16 16", paths: [{ d: "M0 0h16v16H0z", tone: "icon.pink" }] };
    core(
      FOLDERS,
      {},
      {
        pick: "seti/Seti",
        offered: [
          {
            extension: "seti",
            name: "Seti",
            text: JSON.stringify({
              name: "Seti",
              symbols: { "seti-file": square, "seti-folder": square, "seti-md": square },
              file: "seti-file",
              folder: "seti-folder",
              extensions: { md: "seti-md" },
            }),
          },
        ],
      },
    );
    draw();
    await waitFor(async () => expect(iconOf(await named("^README.md"))).toBe("seti-md"));
    expect(iconOf(await named("^src"))).toBe("seti-folder");
    expect(iconOf(await named("^notes.zzz"))).toBe("seti-file");
  });
});

describe("a file or folder row's menu (FM-10)", () => {
  /** The rows of the menu a right-click on `name`'s row opens, by their names. */
  async function menuOf(name: string) {
    fireEvent.contextMenu(await named(`^${name}`));
    const menu = await screen.findByRole("menu");
    return within(menu).getAllByRole("menuitem").map(rowName);
  }

  it("offers a file its paths, a reveal and your editor, and nothing that writes", async () => {
    core({ "one:": [entry("src", { kind: "folder" }), entry("README.md")] });
    draw();

    const rows = await menuOf("README.md");

    expect(rows).toEqual([
      "Copy relative path",
      "Copy absolute path",
      expect.stringMatching(/^Reveal in /),
      "Open in your editor",
      "Start a chat here",
      "Add to a chat's context",
    ]);
  });

  it("hands Add to a chat's context the row's branch and path (#1151)", async () => {
    core({ "one:": [entry("src", { kind: "folder" }), entry("README.md")] });
    const pressed: Offer[] = [];
    draw(vi.fn(), (offer) => pressed.push(offer));

    await menuOf("README.md");
    await userEvent.click(screen.getByRole("menuitem", { name: "Add to a chat's context" }));

    expect(pressed.map((offer) => offer.does)).toEqual([
      {
        verb: "addToChat",
        rows: [
          {
            at: { workspace: "alpha", repo: "svc", piece: "one", path: "README.md" },
            folder: false,
          },
        ],
      },
    ]);
  });

  it("opens your editor at the line last read in the file's preview (#1143)", async () => {
    core({ "one:": [entry("README.md"), entry("NOTES.md")] });
    const pressed: Offer[] = [];
    draw(vi.fn(), (offer) => pressed.push(offer));
    act(() => readAt(PLANE, { workspace: "alpha", repo: "svc", piece: "one" }, "README.md", 42));

    await menuOf("README.md");
    await userEvent.click(screen.getByRole("menuitem", { name: "Open in your editor" }));
    await menuOf("NOTES.md");
    await userEvent.click(screen.getByRole("menuitem", { name: "Open in your editor" }));

    expect(pressed.map((offer) => offer.does)).toEqual([
      {
        verb: "openInEditor",
        at: { workspace: "alpha", repo: "svc", piece: "one", path: "README.md" },
        line: 42,
      },
      // A file whose preview was not read opens at its first line.
      {
        verb: "openInEditor",
        at: { workspace: "alpha", repo: "svc", piece: "one", path: "NOTES.md" },
        line: 1,
      },
    ]);
  });

  it("drags a file or folder row as a reference to it, onto a chat (FM-9)", async () => {
    core({ "one:": [entry("src", { kind: "folder" }), entry("README.md")] });
    draw();
    const set: Record<string, string> = {};
    // What a browser's drag carries, as far as the tree family's drag (React Aria's) writes it.
    const dataTransfer = {
      items: { add: (value: string, type: string) => (set[type] = value) },
      clearData: () => {},
      setDragImage: () => {},
      effectAllowed: "all",
    };

    fireEvent.dragStart(await screen.findByRole("row", { name: /README\.md/ }), {
      dataTransfer,
    });
    const file = JSON.parse(set["application/x-charter-reference"]) as unknown;
    fireEvent.dragStart(screen.getByRole("row", { name: /^src/ }), { dataTransfer });
    const folder = JSON.parse(set["application/x-charter-reference"]) as unknown;

    const branch = { plane: PLANE, workspace: "alpha", repo: "svc", piece: "one" };
    expect(file).toEqual({ ...branch, path: "README.md", folder: false });
    expect(folder).toEqual({ ...branch, path: "src", folder: true });
  });

  it("offers a folder a shell there, and hands back the row with the branch and path", async () => {
    core({ "one:": [entry("src", { kind: "folder" })] });
    const pressed: Offer[] = [];
    draw(vi.fn(), (offer) => pressed.push(offer));

    expect(await menuOf("src")).toContain("Open a shell here");
    await userEvent.click(screen.getByRole("menuitem", { name: "Open a shell here" }));

    expect(pressed.map((offer) => offer.does)).toEqual([
      {
        verb: "shellInFolder",
        at: { workspace: "alpha", repo: "svc", piece: "one", path: "src" },
      },
    ]);
  });

  it("gives a repo's own folder row its absolute path, a reveal and a shell (#1143)", async () => {
    core({ ":": [] });
    const pressed: Offer[] = [];
    draw(vi.fn(), (offer) => pressed.push(offer), null, TWO_REPOS);

    fireEvent.contextMenu(row("file:svc/:"));
    const menu = await screen.findByRole("menu");
    const rows = within(menu).getAllByRole("menuitem").map(rowName);

    // No relative path: the folder's path relative to itself says nothing (D-1143-1).
    expect(rows).toEqual([
      "Copy absolute path",
      expect.stringMatching(/^Reveal in /),
      "Open a shell here",
    ]);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Open a shell here" }));
    expect(pressed.map((offer) => offer.does)).toEqual([
      { verb: "shellInFolder", at: { workspace: "alpha", repo: "svc", piece: null, path: "" } },
    ]);
  });
});

describe("Show in Explorer in a workspace (#3308)", () => {
  /** The explorer on `spot`, then asked to show a repo skill's folder of the `svc` clone. */
  function revealing(
    spot: Spot | undefined,
    onPick = vi.fn(),
    piece?: string,
    more: {
      state?: WorkspaceState;
      focus?: Place;
      onFocus?: (focus: Place | undefined) => void;
    } = {},
  ) {
    const drawn = (reveal?: { repo: string; piece?: string; folder: string; asked: number }) => (
      <ChatsHere.Provider value={fixedChats(nothingKnown)}>
        <Explorer
          plane={PLANE}
          workspace="alpha"
          state={more.state ?? STATE}
          focus={more.focus}
          onFocus={more.onFocus}
          chats={[]}
          spot={spot}
          onPick={onPick}
          offers={new Map()}
          onPress={() => {}}
          onReadAgain={() => {}}
          reveal={reveal}
        />
      </ChatsHere.Provider>
    );
    const { rerender } = render(drawn());
    rerender(drawn({ repo: "svc", piece, folder: ".claude/skills/lint-rs", asked: 1 }));
    return onPick;
  }

  it("opens the clone's folders down to a repo skill's, and gives its row the keyboard", async () => {
    const asked = core({
      ":": [entry(".claude", { kind: "folder" })],
      ":.claude": [entry("skills", { kind: "folder" })],
      ":.claude/skills": [entry("lint-rs", { kind: "folder" })],
    });
    revealing(undefined);

    await waitFor(() => expect(row("file:svc/:.claude/skills/lint-rs")).toHaveFocus());
    expect(asked).toEqual(expect.arrayContaining([":", ":.claude", ":.claude/skills"]));
  });

  it("picks the workspace itself first where Files are of another branch", async () => {
    core({ "one:": [] });
    const onPick = revealing(PICKED);
    await vi.waitFor(() => expect(onPick).toHaveBeenCalledWith(undefined));
    // Once: the person staying on their branch is not undone again on each draw.
    await userEvent.click(tree());
    await new Promise((settle) => setTimeout(settle, 50));
    expect(onPick).toHaveBeenCalledTimes(1);
  });

  it("picks the branch folder a repo skill of its branch is in (#4326)", async () => {
    core({ ":": [] });
    const onPick = revealing(undefined, vi.fn(), "one");
    await vi.waitFor(() => expect(onPick).toHaveBeenCalledWith(PICKED));
  });

  it("waits for the clone's branch folders before it picks one (#4326)", async () => {
    core({ ":": [] });
    const onPick = revealing(undefined, vi.fn(), "one", { state: { ...STATE, pieces: {} } });
    await new Promise((settle) => setTimeout(settle, 50));
    expect(onPick).not.toHaveBeenCalled();
  });

  it("lapses an ask of a branch folder that is gone (#4326)", async () => {
    core({ ":": [] });
    const onPick = revealing(undefined, vi.fn(), "gone");
    await new Promise((settle) => setTimeout(settle, 50));
    expect(onPick).not.toHaveBeenCalled();
  });

  it("moves a cockpit on another branch to the branch folder asked for (#4326)", async () => {
    core({ ":": [], "one:": [] });
    const onFocus = vi.fn();
    revealing(undefined, vi.fn(), "two", {
      state: { ...STATE, pieces: { svc: [ONE, { ...ONE, piece: "two" }] } },
      focus: { workspace: "alpha", repo: "svc", piece: "one" },
      onFocus,
    });
    await waitFor(() =>
      expect(onFocus).toHaveBeenCalledWith({ workspace: "alpha", repo: "svc", piece: "two" }),
    );
  });

  it("opens a branch folder's folders down to a repo skill's once picked (#4326)", async () => {
    const asked = core({
      "one:": [entry(".claude", { kind: "folder" })],
      "one:.claude": [entry("skills", { kind: "folder" })],
      "one:.claude/skills": [entry("lint-rs", { kind: "folder" })],
    });
    revealing(PICKED, vi.fn(), "one");

    await waitFor(() => expect(row("file:svc/one:.claude/skills/lint-rs")).toHaveFocus());
    expect(asked).toEqual(expect.arrayContaining(["one:.claude", "one:.claude/skills"]));
  });
});
