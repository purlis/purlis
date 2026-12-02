// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A window's narrowing, on a stage** (N1 #8178; R-376, R-377, R-458, R-559): the real Explorer,
 * its Files part in the sidebar and its Repos part in the Panel, over a workspace read from a
 * typed `ReposModel` fixture, with each workspace's narrowing held by the window's own hooks
 * (`useNarrowings`, `useNarrowed`, `useNarrowingsSaid`) and the sidebar by the window's own
 * arrangement rules (`showing`, `openView`). Until X1 mounts the Repos view, this is how the
 * stories and the cost test narrow: through `narrow` on the real Explorer.
 *
 * The core is a stand-in (`aNarrowingCore`): it answers each folder's files, counts every ask by
 * name, and keeps what `window_focus` was told, which `reopened_focuses` answers after a
 * relaunch, as the record does.
 */
import { useCallback, useEffect, useMemo, useState } from "react";
import { mockIPC } from "@tauri-apps/api/mocks";
import type {
  FolderEntry,
  Panels as PanelsModel,
  Piece,
  PlaneId,
  ReposModel,
  WorkspaceRepos,
} from "./bindings";
import { commands } from "./bindings";
import { ChatsHere, fixedChats, nothingKnown } from "./chatState";
import { Explorer, type Spot } from "./Explorer";
import type { Offer } from "./actions";
import {
  narrowingsKept,
  useNarrowed,
  useNarrowings,
  useNarrowingsSaid,
} from "./narrowing";
import type { Place } from "./pieceViews";
import { DEFAULT_ARRANGEMENT, openView, showing, type Arrangement } from "./regions";
import type { ViewId } from "./regions";
import type { WorkspaceState } from "./workspaceState";
import { Button } from "./ui/button/Button";
import { Panel, PanelTitle } from "./ui/panel/Panel";
import { aFolder, aModel, aRepo, aWorkspace, FINISHED, UNFINISHED } from "./ReposView.fixtures";

export const STAGE_PLANE = "/Users/dev/charter" as unknown as PlaneId;

/** Where the sidebar is as a story starts: put away, on Search, or on Files. */
export type SidebarAt = "hidden" | "search" | "files";

/** The window's arrangement with the sidebar where `at` says, by the window's own rules. */
function sidebarAt(at: SidebarAt): Arrangement {
  if (at === "files") return showing(DEFAULT_ARRANGEMENT, "explorer");
  const onSearch = showing(DEFAULT_ARRANGEMENT, "search");
  return at === "search"
    ? onSearch
    : onSearch.map((one) => (one.id === "navigation" ? { ...one, collapsed: true } : one));
}

/** A folder's own path, in `workspace`. */
const pathIn = (workspace: string, repo: string, branch: string) =>
  `/Users/dev/charter/workspaces/${workspace}/.worktrees/${repo}/${branch}`;

/** One workspace's part of a model: `repo`'s folders, one per branch, each its own path. */
function aWorkspaceOf(workspace: string, repos: Record<string, string[]>): WorkspaceRepos {
  return aWorkspace(
    Object.entries(repos).map(([repo, branches]) =>
      aRepo(
        repo,
        branches.map((branch, n) => ({
          ...aFolder(repo, branch, n % 2 === 0 ? FINISHED : UNFINISHED),
          path: pathIn(workspace, repo, branch),
        })),
      ),
    ),
    undefined,
    workspace,
  );
}

/** **Two workspaces**: `smart-ide`, two repos and three branch folders, and `docs`, one repo
 *  and one folder. The narrowing stories' model. */
export function twoWorkspaces(): ReposModel {
  return aModel([
    aWorkspaceOf("smart-ide", {
      purlis: ["narrow-the-explorer", "repos-view-rows"],
      site: ["docs-pages"],
    }),
    aWorkspaceOf("docs", { handbook: ["spring-edits"] }),
  ]);
}

/** **`folders` branch folders in one workspace**, `smart-ide`'s two repos: what R-559 counts a
 *  narrow and a widen over, at 2 and at 168. */
export function foldersOf(folders: number): ReposModel {
  const site = Math.round((folders * 18) / 168);
  const branches = Array.from({ length: folders }, (_, n) => `folder-${String(n).padStart(3, "0")}`);
  return aModel([
    aWorkspaceOf("smart-ide", {
      purlis: branches.slice(0, folders - site),
      site: branches.slice(folders - site),
    }),
  ]);
}

/** The window's read of `workspace` from `model`: its repos, their own folders, and each
 *  branch folder as git lists it. */
export function stateFrom(model: ReposModel, workspace: string): WorkspaceState {
  const ws = model.workspaces.find((one) => one.workspace === workspace);
  const repos = ws?.repos.map((one) => one.repo) ?? [];
  const panels: PanelsModel = {
    workspace,
    repos,
    paths: Object.fromEntries(
      repos.map((repo) => [repo, `/Users/dev/charter/workspaces/${workspace}/repos/${repo}`]),
    ),
    absent: [],
    refused: [],
    todos: [],
    done_todos: [],
    todos_refused: null,
    personas: [],
    persona: null,
    sessions: [],
    contributed: [],
  };
  const pieces: Record<string, Piece[]> = Object.fromEntries(
    (ws?.repos ?? []).map((repo) => [
      repo.repo,
      repo.folders.map(
        (row): Piece => ({
          piece: row.piece ?? row.id,
          path: row.path ?? "",
          branch: row.branch,
          wired: true,
          stale: false,
          said: "",
        }),
      ),
    ]),
  );
  return {
    panels,
    repos: {
      workspace,
      repos: repos.map((name) => ({ name, branch: "main" })),
      cache_refused: null,
    } as unknown as WorkspaceState["repos"],
    pieces,
    piecesRefused: {},
    reading: false,
  };
}

/** The file each folder holds, named for it, so a list shows whose files it is. */
export const fileOf = (repo: string, piece: string | null) => `${piece ?? repo}.md`;

/** A file entry. */
const file = (name: string): FolderEntry => ({ name, kind: "file", ignored: false, refused: null });

/** What a new branch's cut answers: the folder `worktree_add` made. */
export const CUT = {
  piece: "new-branch-0000",
  branch: "new-branch",
  path: pathIn("smart-ide", "purlis", "new-branch"),
  warnings: [],
};

/**
 * **The stand-in core**: each folder's one file, a workspace's own folder with its repos, the
 * counts git would answer, a new branch's cut, and the record, which keeps what `window_focus`
 * says for `reopened_focuses` to answer. Every ask is counted by its command's name.
 */
export function aNarrowingCore(kept: Place[] = []) {
  const asked = new Map<string, number>();
  const said: { focus: Place | null; focuses: Place[] }[] = [];
  let record = kept;
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      asked.set(cmd, (asked.get(cmd) ?? 0) + 1);
      if (cmd === "reopened_focuses") return record;
      if (cmd === "window_focus") {
        const told = { focus: a.focus as Place | null, focuses: a.focuses as Place[] };
        said.push(told);
        record = told.focuses;
        return null;
      }
      if (cmd === "worktree_add") return CUT;
      if (cmd === "folder_recut") return null;
      if (cmd === "branch_tree") {
        const piece = (a.piece as string | null) ?? null;
        return {
          entries: a.folder === "" ? [file(fileOf(String(a.repo), piece))] : [],
          more: 0,
        };
      }
      if (cmd === "workspace_tree")
        return {
          entries: a.folder === "" ? [file("workspace.md")] : [],
          more: 0,
          repos: [],
        };
      if (cmd === "branch_status")
        return { refused: [], changes: [], folders: [], more: 0, base: "main" };
      if (cmd === "branch_ahead_behind") return { ahead: 0, behind: 0, base: "main" };
      if (cmd === "repos_changed")
        return (a.repos as string[]).map((repo) => ({ repo, changes: null, trouble: null }));
      return null;
    },
    { shouldMockEvents: true },
  );
  return {
    /** How many times `cmd` was asked. */
    asked: (cmd: string) => asked.get(cmd) ?? 0,
    /** Every ask so far, by command. */
    asks: () => new Map(asked),
    /** What the window told `window_focus`, in order. */
    said,
  };
}

/** The workspace's clone menu as the catalogue offers it: Focus on its own folder. */
function offersOf(repos: readonly string[]): ReadonlyMap<string, Offer> {
  return new Map(
    repos.map((repo): [string, Offer] => [
      `clone.focus:${repo}`,
      {
        id: `clone.focus:${repo}`,
        title: `Focus on repo ${repo}`,
        available: true,
        reason: "",
        does: { verb: "focusRepo", repo },
      },
    ]),
  );
}

/** What a stage is told: its model, where the sidebar starts and which workspace is in front. */
export type StageProps = {
  model: ReposModel;
  sidebar: SidebarAt;
  front?: string;
  /** Hears each `narrow(ws, place)`, whoever called it. */
  onNarrow?: (workspace: string, place: Place) => void;
};

/**
 * **The stage**: a window of one sidebar and one Panel. Relaunch draws it again from nothing, so
 * each workspace comes back from what the record kept.
 */
export function NarrowingStage(props: StageProps) {
  const [launch, setLaunch] = useState(0);
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "0.5rem" }}>
      <Window key={launch} {...props} />
      <div>
        <Button size="sm" onPress={() => setLaunch((n) => n + 1)}>
          Relaunch
        </Button>
      </div>
    </div>
  );
}

function Window({ model, sidebar, front: first, onNarrow }: StageProps) {
  const workspaces = model.workspaces.map((one) => one.workspace);
  const [front, setFront] = useState(first ?? workspaces[0]);
  const [arrangement, setArrangement] = useState(() => sidebarAt(sidebar));
  const show = useCallback((view: ViewId) => setArrangement((was) => showing(was, view)), []);
  const held = useNarrowings(show);
  const { narrowings, setNarrowings, widen, newBranch } = held;
  const narrow = useCallback(
    (workspace: string, place: Place) => {
      onNarrow?.(workspace, place);
      held.narrow(workspace, place);
    },
    [held, onNarrow],
  );
  // A launch reads the record back before it says anything (`PlaneView`'s rule).
  const [heard, setHeard] = useState(false);
  useEffect(() => {
    void commands.reopenedFocuses(STAGE_PLANE).then((answer) => {
      if (answer.status === "ok") setNarrowings(narrowingsKept(answer.data));
      setHeard(true);
    });
  }, [setNarrowings]);
  useNarrowingsSaid(STAGE_PLANE, front, narrowings, heard);

  const state = useMemo(() => stateFrom(model, front), [model, front]);
  const { place, spot } = useNarrowed(held, front, state);
  const onPick = (next: Spot | undefined) =>
    next === undefined
      ? widen(front)
      : narrow(front, { workspace: front, repo: next.repo, piece: next.piece ?? null });
  const onFocus = (next: Place | undefined) =>
    next === undefined ? widen(front) : narrow(next.workspace, next);
  const onPress = (offer: Offer) => {
    if (offer.does.verb === "focusRepo")
      narrow(front, { workspace: front, repo: offer.does.repo, piece: null });
  };
  const navigation = arrangement.find((one) => one.id === "navigation");
  const open = navigation === undefined || navigation.collapsed ? undefined : openView(navigation);
  const explorer = (part: "explorer" | "repos") => (
    <ChatsHere.Provider value={fixedChats(nothingKnown)}>
      <Explorer
        part={part}
        plane={STAGE_PLANE}
        workspace={front}
        state={state}
        chats={[]}
        spot={spot}
        onPick={onPick}
        focus={place}
        onFocus={onFocus}
        offers={offersOf(state.panels?.repos ?? [])}
        onPress={onPress}
        onReadAgain={() => {}}
        onOpenFile={() => {}}
        onSearchContents={() => {}}
      />
    </ChatsHere.Provider>
  );
  return (
    <div style={{ display: "flex", gap: "0.5rem", blockSize: "26rem" }}>
      {open !== undefined && (
        <Panel variant="side" role="region" aria-label="Sidebar">
          <div style={{ inlineSize: "300px", blockSize: "100%", overflow: "auto" }}>
            <PanelTitle className="side-title">{open === "explorer" ? "Explorer" : "Search"}</PanelTitle>
            {open === "explorer" ? (
              explorer("explorer")
            ) : (
              <p className="ui-text-secondary" data-testid="search-view">
                Search
              </p>
            )}
          </div>
        </Panel>
      )}
      <Panel variant="side" role="region" aria-label="Panel">
        <div style={{ inlineSize: "260px", blockSize: "100%", overflow: "auto" }}>
          <PanelTitle className="side-title">{front}</PanelTitle>
          {explorer("repos")}
          <div style={{ display: "flex", flexWrap: "wrap", gap: "0.25rem" }}>
            <Button size="sm" onPress={() => show("search")}>
              Open Search
            </Button>
            <Button
              size="sm"
              onPress={() =>
                void commands
                  .worktreeAdd(STAGE_PLANE, front, "purlis", null)
                  .then((answer) => {
                    if (answer.status !== "ok") return;
                    onNarrow?.(front, { workspace: front, repo: "purlis", piece: answer.data.piece });
                    newBranch(front, "purlis", answer.data);
                  })
              }
            >
              New branch in purlis
            </Button>
            {workspaces
              .filter((one) => one !== front)
              .map((one) => (
                <Button key={one} size="sm" onPress={() => setFront(one)}>
                  {`Go to ${one}`}
                </Button>
              ))}
          </div>
        </div>
      </Panel>
    </div>
  );
}
