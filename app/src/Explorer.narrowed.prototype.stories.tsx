// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **PROTOTYPE, never merged** (#7998, map #7990, decision #7994 as amended; D8.9-13), round 3:
 * ONE design for the narrowed file list a branch click opens, and its edge stories. Critiques:
 * `work/repos-view/reviews/proto-1/7998-critique.md` and `proto-2/7998-critique.md`.
 *
 * **The one value**: a window holds, per workspace, the cockpit `focus`: a branch folder, a
 * repo's own folder (`piece: null`), or none. It is what Files lists, where the next chat starts
 * and what the head is of; the pick (`spot`) retires. A click on a row in Repos sets it and opens
 * the sidebar on Files if it was hidden or on another view; another click replaces it (no
 * stack); a reveal elsewhere (Show in Explorer) moves it too, and says so. It is kept with the
 * window's views (Machine tier, device-bound).
 *
 * **The head is minimal and says "only"** (D8.13: the first file row about 120 px down):
 *
 * 1. The sidebar's title row reads `Only <name>` (the task title, or the branch without its tail,
 *    cut at a word's end), with the branch's chats as a count that opens them, and Collapse all
 *    back on it. No head-beside (D8.13).
 * 2. One line of facts (repo · ahead · behind · changes), then Merge, Done and Copy branch name.
 * 3. New chat here, then the exit, `Whole workspace`, whose key cap (Esc) is drawn only while the
 *    keyboard is in Files, where Esc does it.
 *
 * Then the folder's own rows, with no lone Files row. The title row and the head share one quiet
 * surface, so narrowed and wide differ before a word is read.
 *
 * **Esc** widens only from Files, after anything inside took it: the Explorer's own handler.
 * Never from Repos (where it clears a choice of rows) or a chat pane (where it interrupts a turn).
 * **One focus rule, in the Explorer**: an exit from Files lands on the branch's row where the wide
 * tree draws it, else on its first row; the keyboard on nothing moves only if it was last in
 * Files. The workspace's row in Repos keeps it in Repos.
 *
 * **Where the next chat starts is said in words where chats are started**: the New chat button
 * holds the place's name in a fixed-width slot after its mark (a branch, or a folder for a repo's
 * own folder or the workspace), and the live message says "New chats start there".
 *
 * Every story's `play` asserts the state, the keyboard and the words that matter. Actions are
 * stubs: they print what they would do in the log beside the window.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useEffect, useMemo, useReducer, useState } from "react";
import { expect, waitFor } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import {
  ArrowDown,
  ArrowUp,
  CircleCheck,
  Copy,
  FolderGit2,
  FolderOpen,
  Files,
  GitBranch,
  GitMerge,
  MessageSquare,
  MessagesSquare,
  PanelBottom,
  Plus,
} from "lucide-react";
import { Explorer } from "./Explorer";
import { commitsSaid, useAheadBehind } from "./Cockpit";
import type { Offer } from "./actions";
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
import { Menu, MenuItem, MenuTrigger } from "./ui/menu/Menu";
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

/** **Cut only at a word's end** (D8.8): at the last space or hyphen that fits in `most`,
 *  with an ellipsis; the whole name is in the tooltip. */
function wordCut(text: string, most: number): string {
  if (text.length <= most) return text;
  const room = text.slice(0, most - 1);
  const end = Math.max(room.lastIndexOf(" "), room.lastIndexOf("-"));
  return `${(end > most / 3 ? room.slice(0, end) : room).replace(/[\s-]+$/, "")}…`;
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
  /** Whether a narrowed head has been drawn since launch: what a later widening has to explain. */
  drawn: boolean;
  /** The folder that went while it was on screen: one quiet line, until the scope changes, a
   *  file opens or Dismiss. */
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
  | { type: "opened"; path: string }
  | { type: "settled" }
  | { type: "log"; line: string };

const startsThere = (f: Focus) => `Files shows only ${nameOf(f)}. New chats start there.`;

/** A focus whose folder the answered listing lacks is forgotten (today's rule, #1152). Said
 *  with the quiet line only if its head was on screen; otherwise silently. */
function forgetGone(win: Win): Win {
  if (!win.listed) return win;
  const f = win.focus[win.ws];
  if (f === undefined || f.piece === null || !win.gone.has(goneKey(win.ws, f))) return win;
  const seen = win.drawn && win.side === "files";
  return {
    ...win,
    focus: { ...win.focus, [win.ws]: undefined },
    went: seen ? { ws: win.ws, name: nameOf(f) } : undefined,
    log: [
      ...win.log,
      `forgot ${keyOf(f)}: the listing answered without its folder (${seen ? "said, since its head was drawn" : "silently"})`,
    ],
  };
}

function reduce(win: Win, act: Act): Win {
  const log = (line: string) => [...win.log.slice(-13), line];
  const f = win.focus[win.ws];
  switch (act.type) {
    case "narrow": {
      const to: Focus = { repo: act.to.repo, piece: act.to.piece };
      const opened = win.side !== "files";
      if (same(f, to) && !opened)
        return { ...win, log: log(`${act.how} ${keyOf(to)}: already narrowed to it`) };
      return {
        ...win,
        focus: { ...win.focus, [win.ws]: to },
        side: "files",
        drawn: true,
        went: undefined,
        said:
          act.how === "Show in Explorer"
            ? `Show in Explorer narrowed Files to ${nameOf(to)}. New chats start there.`
            : startsThere(to),
        log: log(
          `${act.how}: narrow ${win.ws} to ${keyOf(to)}${opened ? ` (sidebar was ${win.side}: opened on Files)` : ""}`,
        ),
      };
    }
    case "widen":
      if (f === undefined) return win;
      return {
        ...win,
        focus: { ...win.focus, [win.ws]: undefined },
        went: undefined,
        said: "Files shows the whole workspace. New chats start in its own folder.",
        log: log(`widen ${win.ws} by ${act.how}`),
      };
    case "side":
      return {
        ...win,
        side: act.to,
        drawn: win.drawn || (act.to === "files" && f !== undefined),
        log: log(`sidebar: ${act.to}`),
      };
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
        // Said only where it was seen: on Chats, or hidden, Files just opens wide later.
        went: win.side === "files" ? { ws: win.ws, name: nameOf(f) } : undefined,
        // The Notice says it; the live region does not say it again.
        said: "",
        log: log(
          `${keyOf(f)} landed; its branch and folder were removed (#7992): widened${win.side === "files" ? "" : " (Files not on screen: no line)"}`,
        ),
      };
    }
    case "listed":
      return forgetGone({ ...win, listed: true, log: log("git answered the listing") });
    case "opened":
      return { ...win, went: undefined, log: log(`would open ${act.path}`) };
    case "settled":
      return win.went === undefined ? win : { ...win, went: undefined, log: log("Dismiss") };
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
    row(`worktree.merge:${at}`, `Merge into main`),
    row(`worktree.done:${at}`, `Mark done`),
  ]);
}

const WAITING = "Waiting for git's list of branches";

function Window({ win, dispatch }: { win: Win; dispatch: (act: Act) => void }) {
  const ws = win.ws;
  const f = win.focus[ws];
  const [head, setHead] = useState<HTMLElement | null>(null);
  const state = useMemo(() => stateOf(ws, win.gone, win.listed), [ws, win.gone, win.listed]);
  const apart = useAheadBehind(PLANE, ws, f, undefined);
  const offers = useMemo(() => offersFor(f), [f]);
  /** Each repo's choice of rows: ⌘A chooses within its own group. */
  const [chosen, setChosen] = useState<Record<string, Selection>>({});
  const [composer, setComposer] = useState("");
  /** Whether the keyboard is in Files, where Esc widens: only then is its key drawn. */
  const [inFiles, setInFiles] = useState(false);
  const waiting = f !== undefined && f.piece !== null && !win.listed;

  const widen = (how: string) => dispatch({ type: "widen", how });

  const x = branchOf(f);
  const here = f === undefined ? [] : win.chats.filter((c) => c.ws === ws && same(c.focus, f));
  const facts =
    f === undefined ? null : waiting ? (
      <span>{WAITING}…</span>
    ) : (
      <>
        <span>{f.repo}</span>
        {f.piece === null ? (
          <span>on main</span>
        ) : apart?.trouble !== undefined ? (
          <span role="alert">{apart.trouble}</span>
        ) : apart?.apart === undefined ? (
          <span>Counting…</span>
        ) : (
          <span
            className="np-apart"
            aria-label={`${commitsSaid(apart.apart.ahead)} ahead, ${commitsSaid(apart.apart.behind)} behind ${apart.apart.base ?? "its base"}`}
          >
            <ArrowUp className="node-icon" aria-hidden="true" />
            {apart.apart.ahead}
            <ArrowDown className="node-icon" aria-hidden="true" />
            {apart.apart.behind}
          </span>
        )}
        <span>
          {x === undefined || x.changes === 0
            ? "no changes"
            : `${x.changes} change${x.changes === 1 ? "" : "s"}`}
        </span>
      </>
    );
  const stub = (id: string) => () => dispatch({ type: "log", line: `would run ${id}` });
  const cockpitHead = f !== undefined && (
    <section className="np-head" aria-label={`Only ${nameOf(f)}, ${f.repo}`}>
      <div className="np-line">
        <p className="np-facts ui-text-meta">{facts}</p>
        {f.piece !== null && (
          <span className="np-line-end">
            {[
              [`worktree.merge:${keyOf(f)}`, "Merge into main", GitMerge] as const,
              [`worktree.done:${keyOf(f)}`, "Mark done", CircleCheck] as const,
            ].map(([id, label, Icon]) => (
              <IconButton
                key={id}
                size="sm"
                variant="ghost"
                aria-label={label}
                tooltip={waiting ? `${label}: ${WAITING.toLowerCase()}` : label}
                isDisabled={waiting || offers.get(id) === undefined}
                onPress={stub(id)}
                icon={<Icon className="node-icon" aria-hidden="true" />}
              />
            ))}
            <IconButton
              size="sm"
              variant="ghost"
              aria-label="Copy branch name"
              tooltip={`Copy branch name\n${f.piece}`}
              onPress={() => dispatch({ type: "log", line: `would copy ${f.piece}` })}
              icon={<Copy className="node-icon" aria-hidden="true" />}
            />
          </span>
        )}
      </div>
      <div className="np-line">
        <Button
          size="sm"
          isDisabled={waiting}
          tooltip={waiting ? WAITING : undefined}
          onPress={() => dispatch({ type: "newChat", how: "New chat here" })}
          icon={<Plus className="node-icon" aria-hidden="true" />}
        >
          New chat here
        </Button>
        <Button
          size="sm"
          variant="ghost"
          shortcut="Esc"
          shortcutOff={!inFiles}
          aria-keyshortcuts={inFiles ? "Escape" : undefined}
          onPress={() => widen("the Whole workspace button")}
        >
          Whole workspace
        </Button>
      </div>
    </section>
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
          onOpenFile={(_, path) => dispatch({ type: "opened", path })}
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
  const slot = f === undefined ? ws : nameOf(f);
  const SlotIcon = f === undefined || f.piece === null ? FolderGit2 : GitBranch;
  const groups = REPOS.map((repo) => ({
    repo,
    rows: win.listed
      ? BRANCHES.filter((b) => b.repo === repo && !win.gone.has(goneKey(ws, b)))
      : [],
  }));
  const chosenCount = groups.reduce((sum, { repo, rows }) => {
    const keys = chosen[repo];
    return sum + (keys === undefined ? 0 : keys === "all" ? rows.length + 1 : keys.size);
  }, 0);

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
        <div
          className="np-side-body"
          data-narrowed={win.side === "files" && f !== undefined ? "" : undefined}
          onFocus={() => setInFiles(win.side === "files")}
          onBlur={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setInFiles(false);
          }}
        >
          {win.side === "files" && (
            <>
              <div className="side-head" data-side="left">
                {f === undefined ? (
                  <PanelTitle className="side-title">{ws}</PanelTitle>
                ) : (
                  <PanelTitle
                    className="side-title np-only"
                    aria-label={`Files: only ${nameOf(f)}${f.piece === null ? "" : `, ${f.repo}`}`}
                  >
                    {f.piece === null ? (
                      <FolderGit2 className="node-icon" aria-hidden="true" />
                    ) : (
                      <GitBranch className="node-icon" aria-hidden="true" />
                    )}
                    <span>Only {wordCut(nameOf(f), 26)}</span>
                  </PanelTitle>
                )}
                {here.length > 0 && (
                  <MenuTrigger>
                    <Button
                      size="sm"
                      variant="ghost"
                      aria-label={`${here.length} chat${here.length === 1 ? "" : "s"} in this branch`}
                      icon={<MessageSquare className="node-icon" aria-hidden="true" />}
                    >
                      {here.length}
                    </Button>
                    <Menu
                      aria-label={`Chats in ${f === undefined ? "" : nameOf(f)}`}
                      onAction={(key) =>
                        dispatch({ type: "log", line: `would bring chat ${String(key)} forward` })
                      }
                    >
                      {here.map((c) => (
                        <MenuItem key={c.id} id={String(c.id)}>
                          {c.title}
                        </MenuItem>
                      ))}
                    </Menu>
                  </MenuTrigger>
                )}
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
              <div className="region-view">{explorer}</div>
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
                      {wordCut(nameOf(c.focus), 24)}
                    </span>
                  )}
                </li>
              ))}
          </ul>
          <Button
            size="sm"
            variant="primary"
            className="np-new-chat"
            isDisabled={waiting}
            aria-label={
              waiting ? `New chat: ${WAITING.toLowerCase()}` : `New chat, starts in ${startsIn}`
            }
            tooltip={waiting ? WAITING : `Starts in ${startsIn}`}
            onPress={() => dispatch({ type: "newChat", how: "the New chat button" })}
            icon={<Plus className="node-icon" aria-hidden="true" />}
          >
            New chat
            <span className="np-new-chat-slot">
              <SlotIcon className="node-icon" aria-hidden="true" />
              <span className="np-new-chat-name">{wordCut(slot, 14)}</span>
            </span>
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
          {chosenCount > 0 && (
            <span className="np-chosen ui-text-meta" role="group" aria-label="Chosen rows">
              <span data-testid="np-chosen">
                {chosenCount} chosen · a click chooses while rows are chosen
              </span>
              <Button size="sm" variant="ghost" onPress={() => setChosen({})}>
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
            <ListRow id="ws" data-key="ws" textValue={`${ws}, the whole workspace`}>
              <RowLabel>{ws}</RowLabel>
              <RowTrail>whole workspace</RowTrail>
            </ListRow>
          </List>
          {groups.map(({ repo, rows }) => (
            <div key={repo}>
              <h3 className="np-group-head ui-text-meta ui-text-strong">{repo}</h3>
              <List
                aria-label={`${repo}: its folder and branches`}
                size="sm"
                // #7994's rows choose many; a click narrows while nothing is chosen, and chooses
                // once something is (React Aria's "toggle", decided in round 3).
                selectionMode="multiple"
                selectionBehavior="toggle"
                selectedKeys={chosen[repo] ?? new Set()}
                onSelectionChange={(keys) => {
                  setChosen((was) => ({ ...was, [repo]: keys }));
                  dispatch({
                    type: "log",
                    line: `Repos choice in ${repo}: ${keys === "all" ? "all" : `${keys.size} chosen`}`,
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
                  const b = branchOf(row);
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
                        {row.piece === null ? `${repo} (its own folder)` : wordCut(nameOf(row), 44)}
                      </RowLabel>
                      <RowTrail>
                        {[
                          at ? "Narrowed" : "",
                          b === undefined || b.changes === 0 ? "" : `${b.changes} changed`,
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
  "One value per workspace: the cockpit focus. It sets Files, where the next chat starts and the head. The pick retires.",
  "A click on a row narrows and opens the sidebar on Files; another click replaces it (no stack). While rows are chosen, a click chooses.",
  "The head is three lines: “Only <name>” on the title row, the facts with Merge, Done and Copy, then New chat here and Whole workspace. One quiet surface.",
  "Esc widens only from Files, after anything inside took it; its key is drawn only while the keyboard is there. Never from Repos, never from a chat pane.",
  "An exit from Files lands on the branch's row if the wide tree draws it, else the first row. The workspace's row keeps the keyboard in Repos.",
  "New chat says where it starts in words, in a fixed slot; the live message says “New chats start there”.",
  "Folder gone while seen: widen, one quiet line until the scope changes, a file opens or Dismiss. Not seen: widen silently.",
  "Until git lists the branches, the head stands, the tree reads “Reading…” and Merge, Done and New chat wait.",
];

type PrototypeProps = { scenario: Scenario; start?: Partial<Win>; slowListing?: boolean };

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
  launch,
  onRelaunch,
}: PrototypeProps & { launch: number; onRelaunch: () => void }) {
  const fresh = (): Win => {
    const opened: Win = {
      ws: ON_DISK.ws,
      focus: ON_DISK.focus,
      side: ON_DISK.side,
      panel: true,
      chats: [],
      gone: GONE,
      listed: !slowListing,
      drawn: false,
      said: "",
      log: launch === 0 ? ["launch"] : [`relaunch #${launch}: read ${JSON.stringify(ON_DISK)}`],
      ...(launch === 0 ? start : {}),
    };
    // A listing already answered: nothing narrowed has been drawn yet, so a gone one goes silently.
    const checked = forgetGone(opened);
    return {
      ...checked,
      drawn: checked.side === "files" && checked.focus[checked.ws] !== undefined,
    };
  };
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
  const narrow = (to: Focus, how = "a step") => dispatch({ type: "narrow", to, how });
  return (
    <div className="np-stage">
      <Window win={win} dispatch={dispatch} />
      <aside className="np-notes" aria-label="Prototype notes">
        <section>
          <h2 className="ui-text-lg ui-text-strong">{scenario.title}</h2>
          <p className="ui-text-body">{scenario.look}</p>
          <div className="np-steps">
            <Button size="sm" onPress={() => narrow(AT_X)}>
              Click branch X
            </Button>
            <Button size="sm" onPress={() => narrow(AT_Y)}>
              Click branch Y
            </Button>
            <Button size="sm" onPress={() => narrow(AT_LONG)}>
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
                      ? "⌘P and ⌘⇧F would look in the whole workspace"
                      : `⌘P and ⌘⇧F would look in ${keyOf(f)} first, then the whole workspace`,
                })
              }
            >
              Search files (⌘P)
            </Button>
            <Button size="sm" onPress={() => narrow(AT_Y, "Show in Explorer")}>
              Show in Explorer: a file in Y
            </Button>
            <Button size="sm" onPress={onRelaunch}>
              Relaunch the app
            </Button>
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
// Stories: one design; one story per scenario, each walking its step and asserting what matters.

type Args = {
  scenario: Scenario;
  start?: Partial<Win>;
  kept?: Kept;
  gone?: string[];
  slowListing?: boolean;
};

const meta = {
  title: "Prototypes/Narrowed file list (#7998)",
  parameters: { layout: "fullscreen" },
  render: (args) => <Prototype {...args} />,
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

const AT_X: Focus = { repo: BRANCH_X.repo, piece: BRANCH_X.piece };
const AT_Y: Focus = { repo: BRANCH_Y.repo, piece: BRANCH_Y.piece };
const AT_LONG: Focus = { repo: BRANCH_LONG.repo, piece: BRANCH_LONG.piece };
const OWN_PURLIS: Focus = { repo: "purlis", piece: null };
const X_KEY = `${WORKSPACES[0]}:${keyOf(AT_X)}`;
const NAMED_X = "Prototype the narrowed file list";

/** The row of `f` in the Repos view. */
const rowOf = (root: HTMLElement, f: Focus | "ws") =>
  waitFor(() => {
    const want = f === "ws" ? "ws" : keyOf(f);
    const row = [...root.querySelectorAll<HTMLElement>('[role="row"][data-key]')].find(
      (el) => el.dataset.key === want,
    );
    if (row === undefined) throw new Error(`no row for ${want}`);
    return row;
  });

/** What the window holds, as the state panel prints it. */
const winOf = (root: HTMLElement) =>
  JSON.parse(root.querySelector('[data-testid="np-state"]')?.textContent ?? "{}") as {
    workspace: string;
    focus: Record<string, Focus | undefined>;
    sidebar: SideView;
    listed: boolean;
    chats: string[];
  };
const focusOf = (root: HTMLElement) => {
  const w = winOf(root);
  return w.focus[w.workspace] ?? null;
};
const sideOf = (root: HTMLElement) => root.querySelector<HTMLElement>(".np-side");
const saidOf = (root: HTMLElement) => root.querySelector(".np-said")?.textContent ?? "";
const titleOf = (root: HTMLElement) =>
  root.querySelector(".np-side .side-title")?.textContent ?? "";
const newChatOf = (root: HTMLElement) =>
  root.querySelector(".np-new-chat")?.getAttribute("aria-label") ?? "";
const currentOf = (root: HTMLElement) =>
  [...root.querySelectorAll<HTMLElement>('[role="row"][aria-current]')].map((el) => el.dataset.key);
/** The keyboard is on a file row of the sidebar's tree. */
const onAFileRow = async (root: HTMLElement) => {
  await untilFocusWithin(
    () => sideOf(root)?.querySelector('[role="treegrid"]') ?? null,
    "the keyboard on a row of the wide tree",
  );
};
const fileRow = (canvas: { findByRole: (r: string, o: object) => Promise<HTMLElement> }) =>
  canvas.findByRole("row", { name: /^README\.md/ });

export const FreePlay: Story = {
  args: {
    scenario: {
      title: "Free play",
      look: "Click any row in Repos, under the chats: a branch, or a repo's own folder at the top of its group. The steps here do the rest.",
    },
  },
  play: async ({ canvasElement }) => {
    await expect(focusOf(canvasElement)).toBeNull();
    await expect(titleOf(canvasElement)).toBe(WORKSPACES[0]);
    await expect(newChatOf(canvasElement)).toBe("New chat, starts in smart-ide's own folder");
    await expect(currentOf(canvasElement)).toEqual([]);
  },
};

export const FromAHiddenSidebar: Story = {
  args: {
    scenario: {
      title: "The sidebar was hidden when the person clicked",
      look: "The click on X opens the sidebar on Files, narrowed, and the title row says “Only Prototype the narrowed…”. The keyboard stays on the row in Repos. Esc in Files only widens; the sidebar stays open.",
    },
    start: { side: "hidden" },
  },
  play: async ({ canvasElement, userEvent }) => {
    const row = await rowOf(canvasElement, AT_X);
    await userEvent.click(row);
    await waitFor(() => expect(sideOf(canvasElement)).not.toHaveAttribute("hidden"));
    await expect(focusOf(canvasElement)).toEqual(AT_X);
    await expect(titleOf(canvasElement)).toMatch(/^Only Prototype the narrowed/);
    await expect(document.activeElement).toBe(row);
    await expect(saidOf(canvasElement)).toBe(`Files shows only ${NAMED_X}. New chats start there.`);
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
    await userEvent.click(await rowOf(canvasElement, AT_X));
    await waitFor(() => expect(winOf(canvasElement).sidebar).toBe("files"));
    await expect(titleOf(canvasElement)).toMatch(/^Only /);
  },
};

export const NarrowedWithTheSidebarElsewhere: Story = {
  args: {
    scenario: {
      title: "Narrowed while the sidebar is hidden or on Chats",
      look: "Narrowed to X, the sidebar on Chats. The mode still decides where the next chat starts, so New chat says it in words: its slot holds “Prototype the…” after a branch mark, and its name says “starts in Prototype the narrowed file list (purlis)”. X's row in Repos keeps “Narrowed” and aria-current.",
    },
    start: { side: "chats", focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvasElement }) => {
    await expect(newChatOf(canvasElement)).toBe(`New chat, starts in ${NAMED_X} (purlis)`);
    await waitFor(() => expect(currentOf(canvasElement)).toEqual([keyOf(AT_X)]));
    await expect((await rowOf(canvasElement, AT_X)).textContent).toMatch(/Narrowed/);
  },
};

export const FromXToY: Story = {
  args: {
    scenario: {
      title: "From branch X to branch Y",
      look: "Narrowed to X with “md” in the filter, then Y in the other repo. Y replaces X (no stack, so Esc goes to the whole workspace, never back to X), the head reads Y's counts, and the filter is empty: it belonged to X's scope.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await userEvent.type(await canvas.findByRole("searchbox"), "md");
    await userEvent.click(await rowOf(canvasElement, AT_Y));
    await waitFor(() => expect(focusOf(canvasElement)).toEqual(AT_Y));
    await waitFor(() => expect(canvas.getByRole("searchbox")).toHaveValue(""));
    await expect(currentOf(canvasElement)).toEqual([keyOf(AT_Y)]);
    await expect(titleOf(canvasElement)).toMatch(/^Only Theme specimen/);
  },
};

export const WaysBackOut: Story = {
  args: {
    scenario: {
      title: "Esc in the tree",
      look: "Narrowed to X, the keyboard on README.md, Esc: the whole workspace, and the keyboard on the tree's first row, still in Files. The live message says so, and where chats start now.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    (await fileRow(canvas)).focus();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(focusOf(canvasElement)).toBeNull());
    await onAFileRow(canvasElement);
    await expect(saidOf(canvasElement)).toBe(
      "Files shows the whole workspace. New chats start in its own folder.",
    );
    await expect(titleOf(canvasElement)).toBe(WORKSPACES[0]);
  },
};

export const OutByTheButton: Story = {
  args: {
    scenario: {
      title: "Whole workspace, by the pointer",
      look: "Narrowed to X, the person clicks Whole workspace: the keyboard lands in the wide tree, never in Repos.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await userEvent.click(await canvas.findByRole("button", { name: /^Whole workspace/ }));
    await waitFor(() => expect(focusOf(canvasElement)).toBeNull());
    await onAFileRow(canvasElement);
  },
};

export const OutByTheWorkspaceRow: Story = {
  args: {
    scenario: {
      title: "The workspace's row in Repos",
      look: "Narrowed to X, the keyboard in Repos: Enter on the workspace's row widens, and the keyboard stays on that row.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvasElement, userEvent }) => {
    const row = await rowOf(canvasElement, "ws");
    row.focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(focusOf(canvasElement)).toBeNull());
    await expect(document.activeElement).toBe(row);
  },
};

export const EscWithRowsChosen: Story = {
  args: {
    scenario: {
      title: "Esc in Files while rows are chosen in Repos",
      look: "Two rows chosen in Repos, narrowed to X, Esc in the tree: Files widens and the choice stands. Esc in Repos is the choice's: it clears it (the second press, while the row's tooltip takes the first), and never widens.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    const rows = await canvas.findAllByRole("row");
    const branchRows = rows.filter((el) => el.dataset.key?.startsWith("purlis/") === true);
    branchRows[2].focus();
    await userEvent.keyboard(" ");
    branchRows[3].focus();
    await userEvent.keyboard(" ");
    await waitFor(() => expect(canvas.getByTestId("np-chosen")).toHaveTextContent(/^2 chosen/));
    (await fileRow(canvas)).focus();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(focusOf(canvasElement)).toBeNull());
    await expect(canvas.getByTestId("np-chosen")).toHaveTextContent(/^2 chosen/);
    branchRows[3].focus();
    await userEvent.keyboard("{Escape}");
    // The row's tooltip, up while the keyboard is on the row, takes the first Esc (round 1's
    // finding, still open in the view's keyboard model).
    if (canvas.queryByTestId("np-chosen") !== null) await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(canvas.queryByTestId("np-chosen")).toBeNull());
    await expect(focusOf(canvasElement)).toBeNull();
  },
};

export const EscOnAHeadButton: Story = {
  args: {
    scenario: {
      title: "Esc on a head button whose tooltip is open",
      look: "Narrowed to X, the keyboard on Copy branch name, whose tooltip opens on focus. Esc: the first press is the tooltip's, if it is up; the next widens. The walk asserts it ends wide within two presses; a render says which (a finding for the keyboard model).",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    (await canvas.findByRole("button", { name: "Copy branch name" })).focus();
    await userEvent.keyboard("{Escape}");
    if (focusOf(canvasElement) !== null) await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(focusOf(canvasElement)).toBeNull());
    await onAFileRow(canvasElement);
  },
};

export const EscInAChatPane: Story = {
  args: {
    scenario: {
      title: "Esc in a chat pane does not widen",
      look: "Narrowed to X, the keyboard in a chat's composer, Esc. Files stays narrowed: Esc there is the harness's, which interrupts a turn. Whole workspace draws no key cap while the keyboard is out of Files, so nothing promises otherwise.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await userEvent.click(canvas.getByRole("textbox", { name: "Message" }));
    await userEvent.keyboard("{Escape}");
    await expect(focusOf(canvasElement)).toEqual(AT_X);
    await expect(canvas.getByRole("button", { name: /^Whole workspace/ })).not.toHaveAttribute(
      "aria-keyshortcuts",
    );
  },
};

export const TheKeyCapInFiles: Story = {
  args: {
    scenario: {
      title: "The key cap is drawn while the keyboard is in Files",
      look: "Narrowed to X, the keyboard on a file row: Whole workspace now draws Esc and says aria-keyshortcuts=Escape, because there Esc does it.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas }) => {
    (await fileRow(canvas)).focus();
    await waitFor(() =>
      expect(canvas.getByRole("button", { name: /^Whole workspace/ })).toHaveAttribute(
        "aria-keyshortcuts",
        "Escape",
      ),
    );
  },
};

export const ANewChatWhileNarrowed: Story = {
  args: {
    scenario: {
      title: "A new chat started while narrowed",
      look: "Narrowed to X, New chat here. It starts in X's folder (the log says the path); its tab carries X's name, and the title row gains “1”, the chats in this branch, which opens them.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await userEvent.click(await canvas.findByRole("button", { name: "New chat here" }));
    await waitFor(() =>
      expect(winOf(canvasElement).chats).toEqual([`New chat 1 in ${pathOf(WORKSPACES[0], AT_X)}`]),
    );
    await canvas.findByRole("button", { name: "1 chat in this branch" });
    await expect(canvas.getByRole("list", { name: "Open chats" })).toHaveTextContent(
      /Prototype the narrowed/,
    );
  },
};

export const TheReposOwnFolder: Story = {
  args: {
    scenario: {
      title: "Narrowed to a repo's own folder",
      look: "The first row of a repo's group is its own folder (its checkout of main). The title row says “Only purlis” with a folder mark, the head has no Merge, Done or Copy, and New chat's slot shows the folder mark and “purlis”.",
    },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await userEvent.click(await rowOf(canvasElement, OWN_PURLIS));
    await waitFor(() => expect(focusOf(canvasElement)).toEqual(OWN_PURLIS));
    await expect(titleOf(canvasElement)).toBe("Only purlis");
    await expect(canvas.queryByRole("button", { name: "Merge into main" })).toBeNull();
    await expect(newChatOf(canvasElement)).toBe("New chat, starts in purlis's own folder");
  },
};

export const ClickBesideMultiSelect: Story = {
  args: {
    scenario: {
      title: "A click narrows, beside #7994's multi-select",
      look: "Decided: React Aria's “toggle”. While nothing is chosen a click narrows; Space or ⌘-click chooses, and once a row is chosen a click chooses too, which the bar beside “N chosen” says. Clear (or Esc in Repos) and a click narrows again. Finding: each repo's list holds its own choice (so ⌘A stays in its group), and a click in another group still narrows while rows are chosen elsewhere; the fold-in has to say whether that is wanted.",
    },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    (await rowOf(canvasElement, AT_X)).focus();
    await userEvent.keyboard(" ");
    await userEvent.click(await rowOf(canvasElement, AT_LONG));
    await waitFor(() =>
      expect(canvas.getByTestId("np-chosen")).toHaveTextContent(
        "2 chosen · a click chooses while rows are chosen",
      ),
    );
    await expect(focusOf(canvasElement)).toBeNull();
    // Each repo's list holds its own choice, so a click in another group still narrows.
    await userEvent.click(await rowOf(canvasElement, AT_Y));
    await waitFor(() => expect(focusOf(canvasElement)).toEqual(AT_Y));
    await expect(canvas.getByTestId("np-chosen")).toHaveTextContent(/^2 chosen/);
    await userEvent.click(canvas.getByRole("button", { name: "Clear" }));
    await userEvent.click(await rowOf(canvasElement, AT_X));
    await waitFor(() => expect(focusOf(canvasElement)).toEqual(AT_X));
  },
};

export const SelectAllStaysInItsGroup: Story = {
  args: {
    scenario: {
      title: "⌘A chooses within its group",
      look: "⌘A on a theme-lab row chooses theme-lab's rows only, not purlis's: each repo's list holds its own choice.",
    },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    (await rowOf(canvasElement, AT_Y)).focus();
    await userEvent.keyboard("{Control>}a{/Control}");
    if (canvas.queryByTestId("np-chosen") === null) await userEvent.keyboard("{Meta>}a{/Meta}");
    const themeLab = BRANCHES.filter((b) => b.repo === "theme-lab").length + 1;
    await waitFor(() =>
      expect(canvas.getByTestId("np-chosen")).toHaveTextContent(new RegExp(`^${themeLab} chosen`)),
    );
  },
};

export const TheFolderDisappears: Story = {
  args: {
    scenario: {
      title: "The branch lands and its folder goes, while narrowed",
      look: "Under #7992 a landed branch is deleted with its folder, so this is the common case. Narrowed to X, the keyboard in its tree, X lands: Files widens, the keyboard stays in Files, and one quiet line says so with a link to Removed today. Arrow keys leave it; a change of scope, a file opened or Dismiss clear it.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await userEvent.click(canvas.getByRole("button", { name: "Land it in 2 s (its folder goes)" }));
    (await fileRow(canvas)).focus();
    await canvas.findByText(/folder was removed, so Files shows the whole workspace/, undefined, {
      timeout: 4000,
    });
    await expect(focusOf(canvasElement)).toBeNull();
    await onAFileRow(canvasElement);
    await userEvent.keyboard("{ArrowDown}");
    await expect(canvas.getByText(/folder was removed/)).toBeInTheDocument();
    await expect(saidOf(canvasElement)).toBe("");
  },
};

export const TheFolderGoesWhileFilesIsAway: Story = {
  args: {
    scenario: {
      title: "The folder goes while the sidebar is on Chats",
      look: "Narrowed to X, the sidebar on Chats, X lands. Opening Files later shows the whole workspace and no line: nobody saw the narrowing go.",
    },
    start: { side: "chats", focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await userEvent.click(canvas.getByRole("button", { name: "Land it in 2 s (its folder goes)" }));
    await waitFor(() => expect(focusOf(canvasElement)).toBeNull(), { timeout: 4000 });
    await userEvent.click(canvas.getByRole("button", { name: "Files" }));
    await waitFor(() => expect(titleOf(canvasElement)).toBe(WORKSPACES[0]));
    await expect(canvasElement.querySelector(".np-went")).toBeNull();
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
    await userEvent.click(await rowOf(canvasElement, AT_Y));
    await userEvent.click(canvas.getByRole("button", { name: "Relaunch the app" }));
    await waitFor(() => expect(canvas.getByTestId("np-log")).toHaveTextContent(/^relaunch #1/));
    await expect(focusOf(canvasElement)).toEqual(AT_Y);
    await expect(titleOf(canvasElement)).toMatch(/^Only Theme specimen/);
  },
};

export const RelaunchAfterTheFolderWentWhileClosed: Story = {
  args: {
    scenario: {
      title: "Relaunch after the folder was removed while the app was closed",
      look: "Kept narrowed to X, whose folder went while purlis was closed, and git answers at once. Nothing narrowed was ever drawn, so it opens on the whole workspace silently; the log says why.",
    },
    kept: { ws: WORKSPACES[0], focus: { [WORKSPACES[0]]: { ...AT_X } }, side: "files" },
    gone: [X_KEY],
  },
  play: async ({ canvas, canvasElement }) => {
    await expect(focusOf(canvasElement)).toBeNull();
    await expect(titleOf(canvasElement)).toBe(WORKSPACES[0]);
    await expect(canvasElement.querySelector(".np-went")).toBeNull();
    await expect(canvas.getByTestId("np-log")).toHaveTextContent(/forgot .*\(silently\)/);
  },
};

export const RelaunchWhileTheListingIsRead: Story = {
  args: {
    scenario: {
      title: "Relaunch while git has not answered yet",
      look: "Kept narrowed to X, whose folder went while closed, and git is slow (2.5 s). Until it answers the head stands, the tree reads “Reading the branches…”, and Merge, Done and both New chat controls wait, saying why. Then, since the head was on screen, Files widens with the quiet line.",
    },
    kept: { ws: WORKSPACES[0], focus: { [WORKSPACES[0]]: { ...AT_X } }, side: "files" },
    gone: [X_KEY],
    slowListing: true,
  },
  play: async ({ canvas, canvasElement }) => {
    await canvas.findByText("Reading the branches…", { selector: ".np-side *" });
    // The family keeps a disabled button focusable, so its tooltip says why: aria-disabled.
    await expect(canvas.getByRole("button", { name: "Merge into main" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await expect(canvas.getByRole("button", { name: "New chat here" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await expect(newChatOf(canvasElement)).toBe("New chat: waiting for git's list of branches");
    await canvas.findByText(/folder was removed, so Files shows the whole workspace/, undefined, {
      timeout: 4000,
    });
    await expect(focusOf(canvasElement)).toBeNull();
  },
};

export const TwoWorkspaces: Story = {
  args: {
    scenario: {
      title: "Two workspaces, each with its own narrowing",
      look: "smart-ide is narrowed to X; release-train to nothing. Switch on the strip at the top: each keeps its own, New chat follows the workspace in front, and a relaunch reopens both as they were.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await userEvent.click(canvas.getByRole("button", { name: WORKSPACES[1] }));
    await waitFor(() => expect(winOf(canvasElement).workspace).toBe(WORKSPACES[1]));
    await expect(focusOf(canvasElement)).toBeNull();
    await expect(newChatOf(canvasElement)).toBe("New chat, starts in release-train's own folder");
    await userEvent.click(canvas.getByRole("button", { name: WORKSPACES[0] }));
    await waitFor(() => expect(focusOf(canvasElement)).toEqual(AT_X));
    await expect(newChatOf(canvasElement)).toBe(`New chat, starts in ${NAMED_X} (purlis)`);
  },
};

export const LeavingWithThePanelClosed: Story = {
  args: {
    scenario: {
      title: "Leaving while the Panel is closed",
      look: "The Panel (and Repos with it) is closed. Esc in the tree widens and the keyboard lands in the wide tree: an exit never looks for a row in Repos, which may be closed, or virtualised and not drawn.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } }, panel: false },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    (await fileRow(canvas)).focus();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(focusOf(canvasElement)).toBeNull());
    await onAFileRow(canvasElement);
  },
};

export const KeyboardOnly: Story = {
  args: {
    scenario: {
      title: "Keyboard only",
      look: "Into Repos, ↓ to a branch, Enter narrows: the keyboard stays in Repos, the row is marked current, and a screen reader hears “Files shows only … New chats start there.” Shift+Tab reaches the sidebar. Esc in Repos does nothing to the narrowing.",
    },
  },
  play: async ({ canvasElement, userEvent }) => {
    const row = await rowOf(canvasElement, AT_X);
    row.focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(saidOf(canvasElement)).toBe(`Files shows only ${NAMED_X}. New chats start there.`),
    );
    await expect(document.activeElement).toBe(row);
    await expect(currentOf(canvasElement)).toEqual([keyOf(AT_X)]);
    await userEvent.keyboard("{Escape}");
    await expect(focusOf(canvasElement)).toEqual(AT_X);
  },
};

export const AVeryLongBranchName: Story = {
  args: {
    scenario: {
      title: "A very long branch name, with no title",
      look: "130 characters and no task title. The title row cuts the name at a word's end (“Only when-a-person-clicks…”); the whole branch is Copy branch name's tooltip, on focus too, and the head's name for a screen reader.",
    },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await userEvent.click(await rowOf(canvasElement, AT_LONG));
    await waitFor(() => expect(focusOf(canvasElement)).toEqual(AT_LONG));
    const title = titleOf(canvasElement);
    await expect(title).toMatch(/^Only [a-z-]+…$/);
    // Cut at a word's end: what is left before the ellipsis is a whole word of the name.
    const kept = title.slice("Only ".length, -1);
    await expect(nameOf(AT_LONG).startsWith(`${kept}-`)).toBe(true);
    await expect(canvas.getByRole("button", { name: "Copy branch name" })).toBeInTheDocument();
  },
};

export const ShowInExplorerElsewhere: Story = {
  args: {
    scenario: {
      title: "Show in Explorer of a file in another branch",
      look: "Narrowed to X, the person asks Show in Explorer of a file in Y. Decided: it narrows to Y, which also moves where the next chat starts, and it says both.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await userEvent.click(canvas.getByRole("button", { name: "Show in Explorer: a file in Y" }));
    await waitFor(() => expect(focusOf(canvasElement)).toEqual(AT_Y));
    await expect(saidOf(canvasElement)).toBe(
      "Show in Explorer narrowed Files to Theme specimen: dark contrast floors. New chats start there.",
    );
  },
};

export const SearchWhileNarrowed: Story = {
  args: {
    scenario: {
      title: "⌘P and ⌘⇧F while narrowed",
      look: "Narrowed to X, search looks in X first and then the whole workspace (today's nearBranch); widened, the whole workspace.",
    },
    start: { focus: { [WORKSPACES[0]]: { ...AT_X } } },
  },
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(canvas.getByRole("button", { name: "Search files (⌘P)" }));
    await expect(canvas.getByTestId("np-log")).toHaveTextContent(
      `would look in ${keyOf(AT_X)} first, then the whole workspace`,
    );
  },
};
