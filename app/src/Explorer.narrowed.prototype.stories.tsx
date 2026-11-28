// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **PROTOTYPE, never merged** (#7998, map #7990, decision #7994 as amended on 2026-11-29),
 * round 2: ONE design for the narrowed file list a branch click opens, and its edge stories.
 * Round 1's three variants and its switcher are gone; the critique
 * (`work/repos-view/reviews/proto-1/7998-critique.md`) picked A's shape with C's exit, B's tab
 * chip and today's cockpit.
 *
 * **The one value**: a window holds, per workspace, the cockpit `focus` (today's
 * `focusedBranch`): a branch folder, a repo's own folder (`piece: null`), or none. It is what
 * Files lists, where the next chat starts (today only the pick, `spot`, says that) and what the
 * header is of; the pick retires. A click on a row in Repos sets it and opens the sidebar on
 * Files if it was hidden or on another view; another click replaces it (no stack); it is kept
 * with the window's views (Machine tier, device-bound), and forgotten silently once the
 * workspace's listing answers without its folder.
 *
 * **What the sidebar draws while narrowed**, inside the REAL `Explorer`'s cockpit `nav` (through
 * a prototype-only `cockpitHead` hook, so the Explorer's Esc and its moves of the keyboard hold
 * for it): one block, then the tree.
 *
 * 1. A line: the breadcrumb (`smart-ide › purlis`, the workspace widening, the repo narrowing to
 *    the repo's own folder), ending in the exit, `Whole workspace` with its key, Esc, drawn on
 *    it. There is no sentence about Esc (the amendment of #7994: the key moves onto the button).
 * 2. The REAL `CockpitHeader`: the name once (the task title, or the branch without its tail,
 *    two lines at most), the full branch on a quiet line whose Copy button carries it as its
 *    tooltip, ahead/behind and changes, then Merge, Done and New chat here.
 * 3. The chats started in the branch, as rows, when there are any.
 *
 * **Esc** widens only from Files, in the bubble phase, after anything inside took it (the
 * filter clearing itself, a menu closing): it is the Explorer's own handler. It never acts from
 * Repos (where React Aria's Esc clears a choice of many) or from a chat pane (where it is the
 * harness's, and interrupts a turn). An exit from Files keeps the keyboard in Files; the
 * workspace's row in Repos keeps it in Repos. Nothing looks a Repos row up by selector.
 *
 * **Where the next chat starts is said where chats are started**, always, sidebar or not: the
 * New chat button keeps its width and carries a branch mark, and its name and tooltip say where.
 * A chat started narrowed carries the branch on its tab.
 *
 * Actions are stubs: they print what they would do in the log beside the window.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useEffect, useMemo, useReducer, useRef, useState } from "react";
import { useArgs } from "storybook/preview-api";
import { expect, waitFor } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import {
  ChevronRight,
  Copy,
  FolderGit2,
  FolderOpen,
  Files,
  GitBranch,
  MessageSquare,
  MessagesSquare,
  PanelBottom,
  Plus,
} from "lucide-react";
import { Explorer } from "./Explorer";
import { CockpitHeader, useAheadBehind } from "./Cockpit";
import type { Offer } from "./actions";
import type { StatusRead } from "./branchStatus";
import { ChatsHere, fixedChats, nothingKnown } from "./chatState";
import type { FolderEntry, Panels as PanelsModel, Piece, PlaneId } from "./bindings";
import type { WorkspaceState } from "./workspaceState";
import { Notice } from "./Notice";
import { Panel, PanelTitle } from "./ui/panel/Panel";
import { HeadActions } from "./viewHead";
import { Button, IconButton, ToggleButton } from "./ui/button/Button";
import { List, ListRow, type Selection } from "./ui/list/List";
import { RowLabel, RowLead, RowTrail } from "./ui/list/Row";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { TextField } from "./ui/field/Field";
import { untilFocusWithin } from "./stories.testkit";

// ---------------------------------------------------------------------------------------------
// Data: two workspaces, two repos, 160 branch folders, long names, mixed states.

const PLANE = "/plane" as unknown as PlaneId;
const WORKSPACES = ["smart-ide", "release-train"] as const;
const REPOS = ["purlis", "theme-lab"] as const;

type Branch = {
  repo: string;
  piece: string;
  /** The owning task's or chat's title, when one exists (#7994's rows). */
  title?: string;
  changes: number;
  ahead: number;
  behind: number;
};

const TITLES = [
  "Prototype the narrowed file list",
  "Repos view: the needs-you badge",
  "Clear build outputs of landed folders",
  "Fault suite B1 proves the negative",
  "Run grant: keep execline's programs out",
  "Hibernate the longest-rested chat",
  "Hold chat starts while a prerequisite is open",
  "Guard: a path is no program",
  "Measure folder sizes with du",
  "Closed-PR list per repo, ETag-conditional",
  "Theme specimen: dark contrast floors",
  "Settings: the proxy page",
  "Inbox: Dismiss all with Undo",
  "Chat pane band rows",
  undefined,
  undefined,
];

/** A stable small number from a name. */
function hash(text: string): number {
  let h = 7;
  for (const c of text) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return h;
}

const slug = (text: string) =>
  text
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");

const tail = (n: number) => (n.toString(36) + "k3m9q2zt").slice(0, 8);

const BRANCH_X: Branch = {
  repo: "purlis",
  piece: "prototype-the-narrowed-file-list-7998-2pk32emk",
  title: "Prototype the narrowed file list",
  changes: 4,
  ahead: 3,
  behind: 1,
};
const BRANCH_Y: Branch = {
  repo: "theme-lab",
  piece: "theme-specimen-dark-contrast-floors-7871-q8r2v6sd",
  title: "Theme specimen: dark contrast floors",
  changes: 12,
  ahead: 9,
  behind: 27,
};
const BRANCH_LONG: Branch = {
  repo: "purlis",
  piece:
    "when-a-person-clicks-a-branch-in-the-repos-view-the-sidebar-file-list-opens-narrowed-to-that-branch-folder-and-says-so-7998-zz81mm4q",
  changes: 1,
  ahead: 1,
  behind: 0,
};

const BRANCHES: Branch[] = (() => {
  const made: Branch[] = [BRANCH_X, BRANCH_Y, BRANCH_LONG];
  for (let i = 0; made.length < 160; i++) {
    const repo = i % 4 === 0 ? "theme-lab" : "purlis";
    const title = TITLES[i % TITLES.length];
    const words = title ?? `chat-${i}-scratch-branch`;
    const piece = `${slug(words)}-${7000 + i * 7}-${tail(hash(words) + i)}`;
    const h = hash(piece);
    made.push({
      repo,
      piece,
      title: i % 3 === 0 ? undefined : title,
      changes: h % 9,
      ahead: h % 14,
      behind: (h >> 4) % 40,
    });
  }
  return made;
})();

const byKey = new Map(BRANCHES.map((b) => [`${b.repo}/${b.piece}`, b]));

/** What the window is narrowed to: a branch folder, or a repo's own folder (`piece: null`). */
type Focus = { repo: string; piece: string | null };
const keyOf = (f: Focus) => `${f.repo}/${f.piece ?? ""}`;
const same = (a: Focus | undefined, b: Focus | undefined) =>
  a !== undefined && b !== undefined && keyOf(a) === keyOf(b);
const branchOf = (f: Focus | undefined) =>
  f === undefined || f.piece === null ? undefined : byKey.get(keyOf(f));

/** **One naming rule** (#7994, critique 3.7): the task title, or the branch without its tail. */
function nameOf(f: Focus): string {
  if (f.piece === null) return f.repo;
  return branchOf(f)?.title ?? f.piece.replace(/-[a-z0-9]{8}$/, "");
}

/** Middle-ellipsised to `most` characters. */
function middle(text: string, most: number): string {
  if (text.length <= most) return text;
  const keep = most - 1;
  return `${text.slice(0, Math.ceil(keep / 2))}…${text.slice(text.length - Math.floor(keep / 2))}`;
}

const pathOf = (ws: string, f: Focus) =>
  f.piece === null
    ? `/plane/workspaces/${ws}/repos/${f.repo}`
    : `/plane/workspaces/${ws}/.worktrees/${f.repo}/${f.piece}`;

const entry = (name: string, folder = false): FolderEntry => ({
  name,
  kind: folder ? "folder" : "file",
  ignored: false,
  refused: null,
});
const TOP: FolderEntry[] = [
  entry("app", true),
  entry("crates", true),
  entry("docs", true),
  entry("tools", true),
  entry(".gitignore"),
  entry("Cargo.toml"),
  entry("CLAUDE.md"),
  entry("README.md"),
];
const UNDER: Record<string, FolderEntry[]> = {
  app: [entry("src", true), entry("package.json"), entry("vite.config.ts")],
  "app/src": [
    entry("ui", true),
    entry("App.tsx"),
    entry("Explorer.tsx"),
    entry("Cockpit.tsx"),
    entry("PlaneView.tsx"),
  ],
  docs: [entry("adr", true), entry("spec.md"), entry("plane-format.md")],
};
const OWN: FolderEntry[] = [
  { ...entry("memory", true), managed: true },
  entry("notes", true),
  { ...entry("sessions", true), managed: true },
  { ...entry("workspace.md"), managed: true },
];

/** Folders removed, by `workspace:repo/piece`: their reads are refused, as a removed one's is. */
let GONE: ReadonlySet<string> = new Set();
const goneKey = (ws: string, f: Focus) => `${ws}:${keyOf(f)}`;

/** The core, as the views ask it. */
function core() {
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      const key = `${String(a.repo)}/${String(a.piece ?? "")}`;
      const b = byKey.get(key);
      if (cmd === "workspace_tree") {
        const folder = String(a.folder ?? "");
        return {
          entries: folder === "" ? OWN : [],
          more: 0,
          repos: folder === "" ? REPOS.map((name) => ({ name, inside_repos: true })) : [],
        };
      }
      if (cmd === "branch_tree") {
        if (GONE.has(`${String(a.workspace)}:${key}`)) throw new Error("The folder is gone.");
        const folder = String(a.folder ?? "");
        return { entries: folder === "" ? TOP : (UNDER[folder] ?? []), more: 0 };
      }
      if (cmd === "repos_changed")
        return (a.repos as string[]).map((repo) => ({ repo, changes: null, trouble: null }));
      if (cmd === "branch_status") {
        const count = b?.changes ?? 0;
        return {
          refused: [],
          changes: [],
          folders: count === 0 ? [] : [{ folder: "", mark: "changed", count }],
          more: 0,
          base: "main",
        };
      }
      if (cmd === "branch_ahead_behind")
        return b === undefined
          ? { ahead: 0, behind: 0, base: null }
          : { ahead: b.ahead, behind: b.behind, base: "main" };
      if (cmd === "find_files") return { files: [], branches: 0, refused: [], partial: [] };
      return null;
    },
    { shouldMockEvents: true },
  );
}

/** The workspace as the window reads it; before git answers (`listed` false), no branch yet. */
function stateOf(ws: string, gone: ReadonlySet<string>, listed: boolean): WorkspaceState {
  const panels = {
    workspace: ws,
    repos: [...REPOS],
    paths: Object.fromEntries(REPOS.map((r) => [r, `/plane/workspaces/${ws}/repos/${r}`])),
    absent: [],
    refused: [],
    todos: [],
    done_todos: [],
    todos_refused: null,
    personas: [],
    persona: null,
    sessions: [],
    contributed: [],
  } as PanelsModel;
  const pieces: Record<string, Piece[]> = listed
    ? Object.fromEntries(
        REPOS.map((repo) => [
          repo,
          BRANCHES.filter((b) => b.repo === repo && !gone.has(goneKey(ws, b))).map(
            (b) =>
              ({
                piece: b.piece,
                path: pathOf(ws, b),
                branch: b.piece,
                wired: true,
                stale: false,
                said: "",
                unclaimed: null,
                changed: b.changes,
              }) as unknown as Piece,
          ),
        ]),
      )
    : {};
  return {
    panels,
    repos: {
      workspace: ws,
      repos: REPOS.map((name) => ({ name, branch: "main" })),
      cache_refused: null,
    } as unknown as WorkspaceState["repos"],
    pieces,
    piecesRefused: {},
    reading: !listed,
  };
}

// ---------------------------------------------------------------------------------------------
// The window's state.

type SideView = "files" | "chats" | "hidden";
type Chat = { id: number; title: string; ws: string; where: string; focus?: Focus };

type Win = {
  /** The workspace in front, on the strip. */
  ws: string;
  /** The one value, per workspace: what each is narrowed to. */
  focus: Record<string, Focus | undefined>;
  side: SideView;
  /** Whether the Panel (where Repos is) is open. */
  panel: boolean;
  chats: Chat[];
  gone: ReadonlySet<string>;
  /** Whether git has answered the workspace's listing since launch. */
  listed: boolean;
  /** The folder that went while narrowed: one quiet line, cleared by the next act in Files. */
  went?: { ws: string; name: string };
  said: string;
  log: string[];
};

/** What a relaunch reads back: the window's views file (Machine tier, device-bound). */
type Kept = { ws: string; focus: Record<string, Focus | undefined>; side: SideView };
const FIRST: Kept = { ws: WORKSPACES[0], focus: {}, side: "files" };
let ON_DISK: Kept = FIRST;

type Act =
  | { type: "narrow"; to: Focus; how: string }
  | { type: "widen"; how: string }
  | { type: "side"; to: SideView }
  | { type: "panel"; open: boolean }
  | { type: "ws"; to: string }
  | { type: "newChat"; how: string }
  | { type: "removeFolder" }
  | { type: "listed" }
  | { type: "settled" }
  | { type: "log"; line: string };

/** Today's rule (`PlaneView.tsx`, #1152): a focus whose folder the answered listing lacks is
 *  forgotten, silently; never while the listing is still being read. */
function forgetGone(win: Win): Win {
  if (!win.listed) return win;
  const f = win.focus[win.ws];
  if (f === undefined || f.piece === null || !win.gone.has(goneKey(win.ws, f))) return win;
  return {
    ...win,
    focus: { ...win.focus, [win.ws]: undefined },
    log: [...win.log, `forgot ${keyOf(f)}: the listing answered without its folder (silently)`],
  };
}

function reduce(win: Win, act: Act): Win {
  const log = (line: string) => [...win.log.slice(-13), line];
  const f = win.focus[win.ws];
  switch (act.type) {
    case "narrow": {
      act = { ...act, to: { repo: act.to.repo, piece: act.to.piece } };
      const opened = win.side !== "files";
      if (same(f, act.to) && !opened)
        return { ...win, log: log(`${act.how} ${keyOf(act.to)}: already narrowed to it`) };
      return {
        ...win,
        focus: { ...win.focus, [win.ws]: act.to },
        side: "files",
        went: undefined,
        said: `Files shows only ${nameOf(act.to)}.`,
        log: log(
          `${act.how}: narrow ${win.ws} to ${keyOf(act.to)}${opened ? ` (sidebar was ${win.side}: opened on Files)` : ""}`,
        ),
      };
    }
    case "widen":
      if (f === undefined) return win;
      return {
        ...win,
        focus: { ...win.focus, [win.ws]: undefined },
        said: "Files shows the whole workspace.",
        log: log(`widen ${win.ws} by ${act.how}`),
      };
    case "side":
      return { ...win, side: act.to, log: log(`sidebar: ${act.to}`) };
    case "panel":
      return { ...win, panel: act.open, log: log(`Panel ${act.open ? "opened" : "closed"}`) };
    case "ws":
      return { ...win, ws: act.to, went: undefined, log: log(`workspace strip: ${act.to}`) };
    case "newChat": {
      const id = win.chats.length + 1;
      const where = f !== undefined ? pathOf(win.ws, f) : `/plane/workspaces/${win.ws}`;
      return {
        ...win,
        chats: [...win.chats, { id, title: `New chat ${id}`, ws: win.ws, where, focus: f }],
        log: log(`${act.how}: would start a chat in ${where}`),
      };
    }
    case "removeFolder": {
      if (f === undefined || f.piece === null) return win;
      return {
        ...win,
        gone: new Set(win.gone).add(goneKey(win.ws, f)),
        focus: { ...win.focus, [win.ws]: undefined },
        went: { ws: win.ws, name: nameOf(f) },
        // The Notice says it; the live region does not say it again (B6).
        said: "",
        log: log(`${keyOf(f)} landed; its branch and folder were removed (#7992): widened`),
      };
    }
    case "listed":
      return forgetGone({ ...win, listed: true, log: log("git answered the listing") });
    case "settled":
      return win.went === undefined ? win : { ...win, went: undefined };
    case "log":
      return { ...win, log: log(act.line) };
  }
}

// ---------------------------------------------------------------------------------------------
// The window.

function offersFor(f: Focus | undefined): ReadonlyMap<string, Offer> {
  if (f === undefined || f.piece === null) return new Map();
  const at = keyOf(f);
  const row = (id: string, title: string): [string, Offer] => [
    id,
    { id, title, available: true, reason: "", does: { verb: "stub" } } as unknown as Offer,
  ];
  return new Map([
    row(`worktree.merge:${at}`, `Merge ${f.piece} into main`),
    row(`worktree.done:${at}`, `Mark ${f.piece} done`),
  ]);
}

function statusOf(f: Focus | undefined): StatusRead | undefined {
  if (f === undefined) return undefined;
  const changes = branchOf(f)?.changes ?? 0;
  return {
    status: {
      refused: [],
      changes: [],
      folders: changes === 0 ? [] : [{ folder: "", mark: "changed", count: changes }],
      more: 0,
      base: "main",
    },
  } as unknown as StatusRead;
}

/** Click beside multi-select (#7994's rows, critique 3.4): React Aria's two ways a row chooses. */
type RowsChoose = "toggle" | "replace";

function Window({
  win,
  dispatch,
  rowsChoose,
}: {
  win: Win;
  dispatch: (act: Act) => void;
  rowsChoose: RowsChoose;
}) {
  const ws = win.ws;
  const f = win.focus[ws];
  const [head, setHead] = useState<HTMLElement | null>(null);
  const state = useMemo(() => stateOf(ws, win.gone, win.listed), [ws, win.gone, win.listed]);
  const apart = useAheadBehind(PLANE, ws, f, undefined);
  const offers = useMemo(() => offersFor(f), [f]);
  const sideRef = useRef<HTMLDivElement>(null);
  const [chosen, setChosen] = useState<Selection>(new Set());
  const [composer, setComposer] = useState("");

  /** **An exit from Files keeps the keyboard in Files** (critique 7): on the tree's first row,
   *  looked for a few frames, since the tree draws a row a moment after it knows of it. */
  const landInFiles = () => {
    let tries = 0;
    const land = () => {
      const row = sideRef.current?.querySelector<HTMLElement>('[role="treegrid"] [role="row"]');
      if (row !== null && row !== undefined) row.focus();
      else if ((tries += 1) < 30) requestAnimationFrame(land);
    };
    requestAnimationFrame(land);
  };
  const keyboardInFiles = () => {
    const at = document.activeElement;
    return at === null || at === document.body || (sideRef.current?.contains(at) ?? false);
  };
  const widen = (how: string) => {
    const inFiles = keyboardInFiles();
    dispatch({ type: "widen", how });
    if (inFiles) landInFiles();
  };
  // The folder went under the keyboard: its row is gone, so the keyboard is nowhere (B5).
  const went = win.went;
  useEffect(() => {
    if (went !== undefined && keyboardInFiles()) landInFiles();
  }, [went]);

  const here = f === undefined ? [] : win.chats.filter((c) => c.ws === ws && same(c.focus, f));
  const cockpitHead = f !== undefined && (
    <div className="np-head">
      <div className="np-crumbs-line">
        <nav className="cockpit-crumbs" aria-label="Breadcrumb">
          <ol className="ui-text-meta">
            <li>
              <Button
                size="sm"
                variant="ghost"
                tooltip="Files of the whole workspace"
                onPress={() => widen("the breadcrumb's workspace")}
              >
                {ws}
              </Button>
            </li>
            <li>
              <ChevronRight className="node-icon" aria-hidden="true" />
              {f.piece === null ? (
                <span aria-current="location">{f.repo}</span>
              ) : (
                <Button
                  size="sm"
                  variant="ghost"
                  tooltip={`Files of ${f.repo}'s own folder`}
                  onPress={() =>
                    dispatch({
                      type: "narrow",
                      to: { repo: f.repo, piece: null },
                      how: "the breadcrumb's repo",
                    })
                  }
                >
                  {f.repo}
                </Button>
              )}
            </li>
          </ol>
        </nav>
        <Button
          size="sm"
          variant="ghost"
          shortcut="Esc"
          aria-keyshortcuts="Escape"
          onPress={() => widen("the Whole workspace button")}
        >
          Whole workspace
        </Button>
      </div>
      <CockpitHeader
        // For a repo's own folder, the branch it has checked out, as today's header says it.
        name={f.piece === null ? "main" : nameOf(f)}
        repo={f.repo}
        piece={f.piece}
        apart={apart}
        status={statusOf(f)}
        offers={offers}
        onPress={(o) => dispatch({ type: "log", line: `would run ${o.id}` })}
        full={
          f.piece !== null && (
            <p className="np-full ui-text-meta">
              <span className="np-full-name">{middle(f.piece, 46)}</span>
              <IconButton
                size="sm"
                variant="ghost"
                aria-label={`Copy the branch name, ${f.piece}`}
                tooltip={f.piece}
                onPress={() => dispatch({ type: "log", line: `would copy ${f.piece}` })}
                icon={<Copy className="node-icon" aria-hidden="true" />}
              />
            </p>
          )
        }
        more={
          <Button
            size="sm"
            onPress={() => dispatch({ type: "newChat", how: "New chat here" })}
            icon={<Plus className="node-icon" aria-hidden="true" />}
          >
            New chat here
          </Button>
        }
      />
      {here.length > 0 && (
        <div className="np-chats-here">
          <List
            aria-label={`Chats in ${nameOf(f)}`}
            size="sm"
            onAction={(key) =>
              dispatch({ type: "log", line: `would bring chat ${String(key)} forward` })
            }
          >
            {here.map((c) => (
              <ListRow key={c.id} id={String(c.id)} textValue={c.title}>
                <RowLead>
                  <MessageSquare className="node-icon" aria-hidden="true" />
                </RowLead>
                <RowLabel>{c.title}</RowLabel>
              </ListRow>
            ))}
          </List>
        </div>
      )}
    </div>
  );

  const explorer = (
    <HeadActions.Provider value={head}>
      <ChatsHere.Provider value={fixedChats(nothingKnown)}>
        <Explorer
          part="explorer"
          plane={PLANE}
          workspace={ws}
          state={state}
          chats={[]}
          spot={undefined}
          onPick={(to) =>
            dispatch({ type: "log", line: `Explorer asked to pick ${JSON.stringify(to)}` })
          }
          focus={f === undefined ? undefined : { workspace: ws, ...f }}
          onFocus={(to) =>
            to === undefined
              ? widen("Esc in Files")
              : dispatch({ type: "narrow", to, how: "the Explorer" })
          }
          cockpitHead={cockpitHead || undefined}
          offers={offers}
          onPress={(o) => dispatch({ type: "log", line: `would run ${o.id}` })}
          onReadAgain={() => {}}
          onOpenFile={(_, path) => dispatch({ type: "log", line: `would open ${path}` })}
          onSearchContents={(kind, at, query) =>
            dispatch({
              type: "log",
              line: `would search ${kind} ${at.repo}/${at.piece ?? ""} for "${query}"`,
            })
          }
        />
      </ChatsHere.Provider>
    </HeadActions.Provider>
  );

  const startsIn =
    f === undefined
      ? `${ws}'s own folder`
      : f.piece === null
        ? `${f.repo}'s own folder`
        : `${nameOf(f)} (${f.repo})`;
  const groups = REPOS.map((repo) => ({
    repo,
    rows: win.listed
      ? BRANCHES.filter((x) => x.repo === repo && !win.gone.has(goneKey(ws, x)))
      : [],
  }));
  const chosenCount = chosen === "all" ? -1 : chosen.size;
  const filesShown = win.side === "files";

  return (
    <div className="np-window">
      <div className="np-strip" role="group" aria-label="Workspaces">
        {WORKSPACES.map((name) => (
          <ToggleButton
            key={name}
            size="sm"
            variant="ghost"
            isSelected={ws === name}
            onChange={() => dispatch({ type: "ws", to: name })}
          >
            {name}
          </ToggleButton>
        ))}
      </div>

      <nav className="np-rail" aria-label="Views">
        <ToggleButton
          size="md"
          variant="ghost"
          aria-label="Files"
          tooltip={f === undefined ? "Files" : `Files: only ${nameOf(f)}`}
          isSelected={win.side === "files"}
          onChange={(on) => dispatch({ type: "side", to: on ? "files" : "hidden" })}
          icon={<Files className="node-icon" aria-hidden="true" />}
        />
        <ToggleButton
          size="md"
          variant="ghost"
          aria-label="Chats"
          isSelected={win.side === "chats"}
          onChange={(on) => dispatch({ type: "side", to: on ? "chats" : "hidden" })}
          icon={<MessagesSquare className="node-icon" aria-hidden="true" />}
        />
        <span className="np-rail-end">
          <ToggleButton
            size="md"
            variant="ghost"
            aria-label="Panel"
            isSelected={win.panel}
            onChange={(open) => dispatch({ type: "panel", open })}
            icon={<PanelBottom className="node-icon" aria-hidden="true" />}
          />
        </span>
      </nav>

      <Panel
        variant="side"
        aria-label="Sidebar"
        role="region"
        className="np-side"
        hidden={win.side === "hidden"}
      >
        <div className="np-side-body" ref={sideRef}>
          {win.side === "files" && (
            <>
              <div className="side-head" data-side="left">
                <PanelTitle className="side-title">{ws}</PanelTitle>
                <span className="view-actions" ref={setHead} />
              </div>
              {win.went !== undefined && win.went.ws === ws && (
                <div className="np-went">
                  <Notice
                    cause={`narrowed-folder-gone:${win.went.name}`}
                    tone="news"
                    link={{
                      label: "Removed today",
                      onPress: () =>
                        dispatch({ type: "log", line: "would open Repos at Removed today" }),
                    }}
                    onDismiss={() => dispatch({ type: "settled" })}
                  >
                    {`${win.went.name}'s folder was removed, so Files shows the whole workspace.`}
                  </Notice>
                </div>
              )}
              <div
                className="region-view"
                // The line goes with the next thing the person does in Files.
                onPointerDown={() => dispatch({ type: "settled" })}
                onKeyDown={(e) => e.key !== "Tab" && dispatch({ type: "settled" })}
              >
                {explorer}
              </div>
            </>
          )}
          {win.side === "chats" && (
            <>
              <div className="side-head" data-side="left">
                <PanelTitle className="side-title">Chats</PanelTitle>
              </div>
              <EmptyState
                variant="panel"
                headline="The Chats view"
                body="Stands for any other view."
              />
            </>
          )}
        </div>
      </Panel>

      <main
        className="np-main"
        aria-label="Chats"
        onKeyDown={(e) => {
          if (e.key === "Escape")
            dispatch({
              type: "log",
              line: "Esc in a chat pane: the harness's (it would interrupt the turn); Files stays as it is",
            });
        }}
      >
        <div className="np-main-head">
          <ul className="np-tabs" aria-label="Open chats">
            {win.chats.filter((c) => c.ws === ws).length === 0 && (
              <li className="ui-text-meta">No chats open.</li>
            )}
            {win.chats
              .filter((c) => c.ws === ws)
              .map((c) => (
                <li key={c.id} className="np-tab ui-text-meta">
                  <MessageSquare className="node-icon" aria-hidden="true" />
                  <span className="ui-text-body">{c.title}</span>
                  {c.focus !== undefined && (
                    <span className="np-tab-where">
                      {c.focus.piece === null ? (
                        <FolderGit2 className="node-icon" aria-hidden="true" />
                      ) : (
                        <GitBranch className="node-icon" aria-hidden="true" />
                      )}{" "}
                      {nameOf(c.focus)}
                    </span>
                  )}
                </li>
              ))}
          </ul>
          <Button
            size="sm"
            variant="primary"
            className="np-new-chat"
            data-narrowed={f === undefined ? undefined : ""}
            aria-label={`New chat, starts in ${startsIn}`}
            tooltip={`Starts in ${startsIn}`}
            onPress={() => dispatch({ type: "newChat", how: "the New chat button" })}
            icon={<Plus className="node-icon" aria-hidden="true" />}
          >
            New chat
            <GitBranch className="node-icon np-new-chat-mark" aria-hidden="true" />
          </Button>
        </div>
        <TextField
          label="Message"
          value={composer}
          onChange={setComposer}
          placeholder="A chat pane's composer: Esc here is the chat's"
        />
      </main>

      <section className="np-panel" aria-label="Panel" hidden={!win.panel}>
        <div className="np-panel-head">
          <FolderOpen className="node-icon" aria-hidden="true" />
          <PanelTitle>Repos</PanelTitle>
          <span className="ui-text-meta">
            {win.listed ? `${BRANCHES.length} branch folders` : "Reading the branches…"}
          </span>
          {chosenCount !== 0 && (
            <span className="np-chosen ui-text-meta" role="group" aria-label="Chosen rows">
              {chosenCount === -1 ? "All chosen" : `${chosenCount} chosen`}
              <Button size="sm" variant="ghost" onPress={() => setChosen(new Set())}>
                Clear
              </Button>
            </span>
          )}
        </div>
        <div className="np-panel-body">
          <List
            aria-label={`${ws}, the whole workspace`}
            size="sm"
            onAction={() => widen("the workspace's row in Repos")}
          >
            <ListRow id="ws" textValue={`${ws}, the whole workspace`}>
              <RowLabel>{ws}</RowLabel>
              <RowTrail>
                {f === undefined && filesShown ? "In Files · whole workspace" : "whole workspace"}
              </RowTrail>
            </ListRow>
          </List>
          {groups.map(({ repo, rows }) => (
            <div key={repo}>
              <h3 className="np-group-head ui-text-meta ui-text-strong">{repo}</h3>
              <List
                aria-label={`${repo}: its folder and branches`}
                size="sm"
                selectionMode="multiple"
                selectionBehavior={rowsChoose}
                selectedKeys={chosen}
                onSelectionChange={(keys) => {
                  setChosen(keys);
                  dispatch({
                    type: "log",
                    line: `Repos choice: ${keys === "all" ? "all" : `${keys.size} chosen`}`,
                  });
                }}
                onAction={(key) => {
                  const [r, ...p] = String(key).split("/");
                  const piece = p.join("/");
                  dispatch({
                    type: "narrow",
                    to: { repo: r, piece: piece === "" ? null : piece },
                    how: "a click on its row",
                  });
                }}
              >
                {[{ repo, piece: null } as Focus, ...rows].map((row) => {
                  const key = keyOf(row);
                  const at = same(f, row);
                  const x = branchOf(row);
                  return (
                    <ListRow
                      key={key}
                      id={key}
                      data-key={key}
                      // React Aria hands a row no aria-current, so it is written on the row.
                      ref={(el: HTMLDivElement | null) => {
                        if (at) el?.setAttribute("aria-current", "location");
                        else el?.removeAttribute("aria-current");
                      }}
                      textValue={row.piece === null ? `${repo}, its own folder` : nameOf(row)}
                      tip={`${row.piece ?? `${repo}'s own folder`}\n${pathOf(ws, row)}`}
                    >
                      <RowLead>
                        {at ? (
                          <Files className="node-icon np-at" aria-hidden="true" />
                        ) : row.piece === null ? (
                          <FolderGit2 className="node-icon" aria-hidden="true" />
                        ) : (
                          <GitBranch className="node-icon" aria-hidden="true" />
                        )}
                      </RowLead>
                      <RowLabel>
                        {row.piece === null ? `${repo} (its own folder)` : middle(nameOf(row), 60)}
                      </RowLabel>
                      <RowTrail>
                        {[
                          at && filesShown ? "In Files" : "",
                          x === undefined || x.changes === 0 ? "" : `${x.changes} changed`,
                        ]
                          .filter(Boolean)
                          .join(" · ")}
                      </RowTrail>
                    </ListRow>
                  );
                })}
              </List>
            </div>
          ))}
        </div>
      </section>

      <div className="np-said" role="status" aria-live="polite">
        {win.said}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------
// The prototype's chrome: the scenario's steps, the rules, the state and the log.

type Scenario = {
  title: string;
  /** What to look at, one or two sentences. */
  look: string;
};

const RULES = [
  "One value per workspace: the cockpit focus. It sets Files, where the next chat starts and the header. The pick retires.",
  "A click on a row narrows (and opens the sidebar on Files); another click replaces it. No stack.",
  "Esc widens only from Files, after anything inside took it. Never from Repos, never from a chat pane. It never touches the sidebar's view.",
  "An exit from Files keeps the keyboard in Files; the workspace's row keeps it in Repos.",
  "New chat says where it starts, always, at a fixed width; a chat started narrowed carries the branch on its tab.",
  "Folder gone while narrowed: widen, keyboard stays in Files, one quiet line that goes with the next act there. Gone while closed: widen silently.",
  "Kept per workspace with the window's views (Machine tier, device-bound). It stands while the listing is read.",
];

type PrototypeProps = {
  scenario: Scenario;
  start?: Partial<Win>;
  kept?: Kept;
  slowListing?: boolean;
  rowsChoose: RowsChoose;
  onRowsChoose: (to: RowsChoose) => void;
};

/** A relaunch is a new session: nothing in memory survives it, only what was kept on disk. */
function Prototype(props: PrototypeProps) {
  const [launch, setLaunch] = useState(0);
  return (
    <Session key={launch} {...props} launch={launch} onRelaunch={() => setLaunch((n) => n + 1)} />
  );
}

function Session({
  scenario,
  start,
  slowListing = false,
  rowsChoose,
  onRowsChoose,
  launch,
  onRelaunch,
}: PrototypeProps & { launch: number; onRelaunch: () => void }) {
  const fresh = (): Win =>
    forgetGone({
      ws: ON_DISK.ws,
      focus: ON_DISK.focus,
      side: ON_DISK.side,
      panel: true,
      chats: [],
      gone: GONE,
      listed: !slowListing,
      said: "",
      log: launch === 0 ? ["launch"] : [`relaunch #${launch}: read ${JSON.stringify(ON_DISK)}`],
      ...(launch === 0 ? start : {}),
    });
  const [win, dispatch] = useReducer(reduce, undefined, fresh);
  // What git answers, a moment after launch when the listing is slow.
  useEffect(() => {
    if (win.listed) return;
    const soon = window.setTimeout(() => dispatch({ type: "listed" }), 2500);
    return () => window.clearTimeout(soon);
  }, [win.listed]);
  // Kept on every change, as the window's views are.
  useEffect(() => {
    ON_DISK = { ws: win.ws, focus: win.focus, side: win.side };
  }, [win.ws, win.focus, win.side]);
  useEffect(() => {
    GONE = win.gone;
  }, [win.gone]);
  const f = win.focus[win.ws];
  const narrow = (to: Focus) => dispatch({ type: "narrow", to, how: "a step" });
  return (
    <div className="np-stage">
      <Window win={win} dispatch={dispatch} rowsChoose={rowsChoose} />
      <aside className="np-notes" aria-label="Prototype notes">
        <section>
          <h2 className="ui-text-lg ui-text-strong">{scenario.title}</h2>
          <p className="ui-text-body">{scenario.look}</p>
          <div className="np-steps">
            <Button size="sm" onPress={() => narrow(BRANCH_X)}>
              Click branch X
            </Button>
            <Button size="sm" onPress={() => narrow(BRANCH_Y)}>
              Click branch Y
            </Button>
            <Button size="sm" onPress={() => narrow(BRANCH_LONG)}>
              Click the long one
            </Button>
            <Button
              size="sm"
              isDisabled={f === undefined || f.piece === null}
              // In two seconds, so the keyboard can be put back in the tree first: a branch
              // lands while the person works.
              onPress={() => window.setTimeout(() => dispatch({ type: "removeFolder" }), 2000)}
            >
              Land it in 2 s (its folder goes)
            </Button>
            <Button
              size="sm"
              onPress={() =>
                dispatch({
                  type: "log",
                  line:
                    f === undefined
                      ? "⌘P would look in the whole workspace"
                      : `⌘P and ⌘⇧F would look in ${keyOf(f)} first, then the workspace`,
                })
              }
            >
              Search files (⌘P)
            </Button>
            <Button
              size="sm"
              onPress={() => {
                dispatch({ type: "narrow", to: BRANCH_Y, how: "Show in Explorer of a file in Y" });
              }}
            >
              Show in Explorer: a file in Y
            </Button>
            <Button size="sm" onPress={onRelaunch}>
              Relaunch the app
            </Button>
          </div>
          <div className="np-steps" role="group" aria-label="How a Repos row chooses">
            <ToggleButton
              size="sm"
              isSelected={rowsChoose === "toggle"}
              onChange={() => onRowsChoose("toggle")}
            >
              Rows choose: toggle
            </ToggleButton>
            <ToggleButton
              size="sm"
              isSelected={rowsChoose === "replace"}
              onChange={() => onRowsChoose("replace")}
            >
              Rows choose: replace
            </ToggleButton>
          </div>
        </section>
        <section>
          <h3 className="ui-text-body ui-text-strong">The rules it draws</h3>
          <ul className="ui-text-meta">
            {RULES.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </ul>
        </section>
        <section>
          <h3 className="ui-text-body ui-text-strong">State</h3>
          <pre className="ui-text-meta" data-testid="np-state">
            {JSON.stringify(
              {
                workspace: win.ws,
                focus: win.focus,
                sidebar: win.side,
                panel: win.panel,
                listed: win.listed,
                kept: { ws: win.ws, focus: win.focus, side: win.side },
                chats: win.chats.map((c) => `${c.title} in ${c.where}`),
              },
              null,
              1,
            )}
          </pre>
        </section>
        <section>
          <h3 className="ui-text-body ui-text-strong">What it would do</h3>
          <pre className="ui-text-meta" data-testid="np-log">
            {win.log.join("\n")}
          </pre>
        </section>
      </aside>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------
// Stories: one design; one story per scenario, each walking its step in `play`.

type Args = {
  scenario: Scenario;
  start?: Partial<Win>;
  kept?: Kept;
  gone?: string[];
  slowListing?: boolean;
  rowsChoose: RowsChoose;
};

const meta = {
  title: "Prototypes/Narrowed file list (#7998)",
  parameters: { layout: "fullscreen" },
  // A story function, where Storybook's hooks may be called: the toggles write `rowsChoose`.
  render: function Render(args) {
    const [, setArgs] = useArgs<Args>();
    return <Prototype {...args} onRowsChoose={(to) => setArgs({ rowsChoose: to })} />;
  },
  args: { rowsChoose: "toggle" },
  argTypes: { rowsChoose: { control: "inline-radio", options: ["toggle", "replace"] } },
  beforeEach: ({ args }) => {
    ON_DISK = args.kept ?? FIRST;
    GONE = new Set(args.gone ?? []);
    core();
    return () => clearMocks();
  },
  // Free play and the walks: no picture is drawn for a prototype.
  tags: ["!test"],
} satisfies Meta<Args>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The row of `f` in the Repos view. */
const rowOf = (root: HTMLElement, f: Focus) =>
  waitFor(() => {
    const row = [...root.querySelectorAll<HTMLElement>("[data-key]")].find(
      (el) => el.dataset.key === keyOf(f),
    );
    if (row === undefined) throw new Error(`no row for ${keyOf(f)}`);
    return row;
  });

const X_KEY = `${WORKSPACES[0]}:${keyOf(BRANCH_X)}`;
const AT_X: Focus = { repo: BRANCH_X.repo, piece: BRANCH_X.piece };

export const FreePlay: Story = {
  args: {
    scenario: {
      title: "Free play",
      look: "Click any row in Repos, under the chats: a branch, or a repo's own folder at the top of its group. The steps here do the rest.",
    },
  },
};

export const FromAHiddenSidebar: Story = {
  args: {
    scenario: {
      title: "The sidebar was hidden when the person clicked",
      look: "The click on X opens the sidebar on Files, narrowed; the keyboard stays on the row in Repos. Esc in Files only widens: the sidebar stays open (round 1's A closed it again, which went stale).",
    },
    start: { side: "hidden" },
  },
  play: async ({ canvasElement, userEvent }) => {
    await userEvent.click(await rowOf(canvasElement, BRANCH_X));
    await waitFor(() =>
      expect(canvasElement.querySelector(".np-side")).not.toHaveAttribute("hidden"),
    );
  },
};

export const FromAnotherView: Story = {
  args: {
    scenario: {
      title: "The sidebar showed another view (Chats)",
      look: "The click on X switches the sidebar to Files, narrowed. Going back to Chats is the rail's, not Esc's.",
    },
    start: { side: "chats" },
  },
  play: async ({ canvasElement, userEvent }) => {
    await userEvent.click(await rowOf(canvasElement, BRANCH_X));
  },
};

export const NarrowedWithTheSidebarElsewhere: Story = {
  args: {
    scenario: {
      title: "Narrowed while the sidebar is hidden or on Chats",
      look: "Narrowed to X, the sidebar on Chats. The mode still decides where the next chat starts, so it shows where chats start: the New chat button keeps its width and carries a branch mark; its name and tooltip say “starts in Prototype the narrowed file list (purlis)”. X's row in Repos keeps its mark and aria-current, and drops “In Files”, since Files is not on screen. The Files rail button's tooltip says it too. Hide the sidebar with the rail to see the same.",
    },
    start: { side: "chats", focus: { [WORKSPACES[0]]: AT_X } },
  },
};

export const FromXToY: Story = {
  args: {
    scenario: {
      title: "From branch X to branch Y",
      look: "Narrowed to X with “md” in the filter, then Y in the other repo. Y replaces X (no stack, so Esc goes to the whole workspace, never back to X), the header reads Y's counts, and the filter is empty: it belonged to X's scope (B14).",
    },
    start: { focus: { [WORKSPACES[0]]: AT_X } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await userEvent.type(await canvas.findByRole("searchbox"), "md");
    await userEvent.click(await rowOf(canvasElement, BRANCH_Y));
    await waitFor(() => expect(canvas.getByRole("searchbox")).toHaveValue(""));
  },
};

export const WaysBackOut: Story = {
  args: {
    scenario: {
      title: "Esc and the other ways back out",
      look: "Narrowed to X, the keyboard on README.md in the tree, then Esc: the whole workspace, and the keyboard on the tree's first row, still in Files. The other ways: Whole workspace (Esc drawn on it), the breadcrumb's workspace (or its repo, for the repo's own folder), and the workspace's row at the top of Repos, which keeps the keyboard in Repos.",
    },
    start: { focus: { [WORKSPACES[0]]: AT_X } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    const row = await canvas.findByRole("row", { name: /^README\.md/ });
    row.focus();
    await userEvent.keyboard("{Escape}");
    await untilFocusWithin(
      () => canvasElement.querySelector(".np-side"),
      "the keyboard back in Files",
    );
  },
};

export const EscInAChatPane: Story = {
  args: {
    scenario: {
      title: "Esc in a chat pane does not widen",
      look: "Narrowed to X, the keyboard in a chat's composer, Esc. Files stays narrowed: Esc there is the harness's, which interrupts a turn (B1). That is why no line promises “Esc for the whole workspace” any more; the key is drawn on the exit button only.",
    },
    start: { focus: { [WORKSPACES[0]]: AT_X } },
  },
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(canvas.getByRole("textbox", { name: "Message" }));
    await userEvent.keyboard("{Escape}");
    await expect(canvas.getByRole("button", { name: "Whole workspace" })).toBeInTheDocument();
  },
};

export const ANewChatWhileNarrowed: Story = {
  args: {
    scenario: {
      title: "A new chat started while narrowed",
      look: "Narrowed to X, New chat here in the header. It starts in X's folder (the log says the path); its tab carries X's name, and it is listed under the header as a chat in this branch. The main New chat button says the same before the press.",
    },
    start: { focus: { [WORKSPACES[0]]: AT_X } },
  },
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(await canvas.findByRole("button", { name: "New chat here" }));
    await canvas.findByRole("grid", { name: /^Chats in / });
  },
};

export const TheReposOwnFolder: Story = {
  args: {
    scenario: {
      title: "Narrowed to a repo's own folder",
      look: "The first row of a repo's group is its own folder (its checkout of main). The breadcrumb ends at the repo, the header has no Merge or Done, and New chat says it starts in purlis.",
    },
  },
  play: async ({ canvasElement, userEvent }) => {
    await userEvent.click(await rowOf(canvasElement, { repo: "purlis", piece: null }));
  },
};

export const ClickBesideMultiSelect: Story = {
  args: {
    scenario: {
      title: "A click narrows, beside #7994's multi-select",
      look: "Repos rows choose many (⌘/⇧-click, Space, ⌘A in a group) and a click narrows. Here Space chooses X, then a click on Y. With “toggle”, React Aria's default for a list that acts: while nothing is chosen a click narrows, and once something is chosen a click adds to the choice and narrows nothing, until Clear or Esc in Repos. With “replace”: a click chooses, and only a double click or Enter narrows. Flip the toggle above and try both. Esc in Repos is now free for clearing the choice, since it no longer widens.",
    },
  },
  play: async ({ canvasElement, userEvent }) => {
    (await rowOf(canvasElement, BRANCH_X)).focus();
    await userEvent.keyboard(" ");
    await userEvent.click(await rowOf(canvasElement, BRANCH_Y));
  },
};

export const TheFolderDisappears: Story = {
  args: {
    scenario: {
      title: "The branch lands and its folder goes, while narrowed",
      look: "Under #7992 a landed branch is deleted with its folder, so this is the common case. Narrowed to X, the keyboard in its tree, X lands: Files widens at once, the keyboard stays in Files, and one quiet line says so with a link to Removed today. It is said once (no second live message), it makes no claim about the branch, and it goes with the next thing done in Files.",
    },
    start: { focus: { [WORKSPACES[0]]: AT_X } },
  },
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(canvas.getByRole("button", { name: "Land it in 2 s (its folder goes)" }));
    (await canvas.findByRole("row", { name: /^README\.md/ })).focus();
    await canvas.findByText(/folder was removed, so Files shows the whole workspace/, undefined, {
      timeout: 4000,
    });
  },
};

export const Relaunch: Story = {
  args: {
    scenario: {
      title: "Relaunch: what is remembered",
      look: "Narrowed to Y, then the app relaunches: it opens narrowed to Y, with the sidebar on the view it was on. The chats and the log are not kept.",
    },
  },
  play: async ({ canvasElement, canvas, userEvent }) => {
    await userEvent.click(await rowOf(canvasElement, BRANCH_Y));
    await userEvent.click(canvas.getByRole("button", { name: "Relaunch the app" }));
  },
};

export const RelaunchAfterTheFolderWentWhileClosed: Story = {
  args: {
    scenario: {
      title: "Relaunch after the folder was removed while the app was closed",
      look: "The window was kept narrowed to X, and X's folder went while purlis was closed. It opens on the whole workspace, silently: the listing answers without X, and the focus is forgotten (today's rule), so nothing points at a folder whose read is refused. The log says it.",
    },
    kept: { ws: WORKSPACES[0], focus: { [WORKSPACES[0]]: AT_X }, side: "files" },
    gone: [X_KEY],
  },
};

export const RelaunchWhileTheListingIsRead: Story = {
  args: {
    scenario: {
      title: "Relaunch while git has not answered yet",
      look: "Kept narrowed to X, whose folder went while closed, and git is slow (2.5 s). Until it answers the narrowing stands: the header and the breadcrumb are there, and the tree waits. Then it widens silently. A folder that is still there simply stays. Finding: for those seconds the tree shows its refused read, because the Explorer reads the folder at once; the fold-in should hold the tree's read (“Reading…”) until the listing has answered.",
    },
    kept: { ws: WORKSPACES[0], focus: { [WORKSPACES[0]]: AT_X }, side: "files" },
    gone: [X_KEY],
    slowListing: true,
  },
};

export const TwoWorkspaces: Story = {
  args: {
    scenario: {
      title: "Two workspaces, each with its own narrowing",
      look: "smart-ide is narrowed to X; release-train to nothing. Switch on the strip at the top: each keeps its own, and a relaunch reopens both as they were. New chat follows the workspace in front.",
    },
    start: { focus: { [WORKSPACES[0]]: AT_X } },
  },
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(canvas.getByRole("button", { name: WORKSPACES[1] }));
    await userEvent.click(canvas.getByRole("button", { name: WORKSPACES[0] }));
  },
};

export const LeavingWithThePanelClosed: Story = {
  args: {
    scenario: {
      title: "Leaving while the Panel is closed",
      look: "The Panel (and Repos with it) is closed. Esc in the tree widens and the keyboard lands on the tree's first row: an exit never looks for a row in Repos, which may be closed, or virtualised and not drawn (B4).",
    },
    start: { focus: { [WORKSPACES[0]]: AT_X }, panel: false },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    (await canvas.findByRole("row", { name: /^README\.md/ })).focus();
    await userEvent.keyboard("{Escape}");
    await untilFocusWithin(
      () => canvasElement.querySelector(".np-side"),
      "the keyboard back in Files",
    );
  },
};

export const KeyboardOnly: Story = {
  args: {
    scenario: {
      title: "Keyboard only",
      look: "Into Repos, ↓ to a branch, Enter narrows: the keyboard stays in Repos, the row is marked current, and a screen reader hears “Files shows only …” (no Esc promise). Shift+Tab reaches the sidebar: the breadcrumb, Whole workspace, the header, the filter, the tree. Esc in Repos does nothing to the narrowing.",
    },
  },
  play: async ({ canvasElement, userEvent }) => {
    (await rowOf(canvasElement, BRANCH_X)).focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(canvasElement.querySelector('[role="status"].np-said')).toHaveTextContent(
        /^Files shows only Prototype the narrowed file list\.$/,
      ),
    );
  },
};

export const AVeryLongBranchName: Story = {
  args: {
    scenario: {
      title: "A very long branch name, with no title",
      look: "130 characters and no task title. The name (the branch without its tail) is said once, clamped to two lines; the full branch is a quiet line cut in the middle, whose Copy button carries it whole as its tooltip, on focus too. Its Repos row cuts in the middle.",
    },
  },
  play: async ({ canvasElement, userEvent }) => {
    await userEvent.click(await rowOf(canvasElement, BRANCH_LONG));
  },
};
