// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Explorer opens straight to the files** (#3343, the sidebar-views prototype's Q2 A, "Repos as
 * folders"), in a side panel 276px wide as the window lays a view out: the region's head is the
 * view's one title, the workspace, and the view is one scroll whose top (the filter, the scope,
 * the Search link) is held at the top. One repo is its tree, open at once, its branch beside the
 * title; several are a closed row each, with how many files it changed and its branch.
 *
 * **Since #5375 the tree is the workspace's own folder**: its own files, what purlis keeps marked
 * *managed*, dotfiles only with Show hidden, and each repo's row where the repo stands on disk:
 * in `repos/`, or at the top for a clone made before structure version 6.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, screen, waitFor, within } from "storybook/test";
import { expectFocusInSight, untilFocused } from "./stories.testkit";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { Explorer, type ExplorerPart } from "./Explorer";
import { cloneMissingId, forgetFailedCloneId, type Offer } from "./actions";
import { ChatsHere, fixedChats, nothingKnown } from "./chatState";
import type { CloneState } from "./repoClones";
import type { FileScope, FolderEntry, Panels as PanelsModel, PlaneId } from "./bindings";
import type { WorkspaceState } from "./workspaceState";
import { Panel, PanelTitle } from "./ui/panel/Panel";
import { HeadActions } from "./viewHead";
import { aModel, aWorkspace } from "./ReposView.fixtures";
import type { SetAsideNotice } from "./bindings";
import { forgetDismissed } from "./SetAsideLines";

const PLANE = "/plane" as unknown as PlaneId;

const entry = (name: string, folder = false): FolderEntry => ({
  name,
  kind: folder ? "folder" : "file",
  ignored: false,
  refused: null,
});

/** Each repo's own folder, as the prototype's tree draws `purlis`'s. */
const TOP: FolderEntry[] = [
  entry("app", true),
  entry("crates", true),
  entry("docs", true),
  entry(".gitignore"),
  entry("Cargo.toml"),
  entry("README.md"),
];
const UNDER: Record<string, FolderEntry[]> = {
  app: [entry("src", true), entry("package.json"), entry("vite.config.ts")],
  "app/src": [entry("ui", true), entry("App.tsx"), entry("App.css"), entry("main.tsx")],
};

/** The workspace's own folder (#5375): what purlis keeps, a dotfile and the person's notes.
 *  `theme-lab` is a clone made before structure version 6, at the top; the rest are in
 *  `repos/`. */
const OWN: Record<string, FolderEntry[]> = {
  "": [
    { ...entry(".claude", true), managed: true, hidden: true },
    { ...entry("memory", true), managed: true },
    entry("notes", true),
    { ...entry("sessions", true), managed: true },
    { ...entry(".purlis-structure"), managed: true, hidden: true },
    entry("deploy.sh"),
    { ...entry("workspace.md"), managed: true },
  ],
  notes: [entry("plan.md"), entry("research.md")],
};
const AT_THE_TOP = new Set(["theme-lab"]);

/** Where each of the workspace's own files is kept in a LIVE workspace (#5377): what the LIVE
 *  block shares, and `notes`, which the person saved with the project. */
const SHARED = new Set(["memory", "sessions", "workspace.md", "notes"]);

/** `listed`, each entry marked where it is kept as a LIVE workspace's are. */
const kept = (folder: string, listed: FolderEntry[]): FolderEntry[] =>
  listed.map((one) => ({
    ...one,
    kept: SHARED.has(folder.split("/")[0] || one.name) ? "with-the-project" : "this-machine-only",
  }));

/** The core, as the view asks it: folders, what `purlis` changed, and files found by name. The
 *  workspace is LIVE when `live` says (#5377). */
function core(live = false, setAside: readonly SetAsideNotice[] = []) {
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      // The Repos model the set-aside lines follow (A4.3): only the notices are in it.
      if (cmd === "repos_model")
        return { ...aModel([aWorkspace([])]), set_aside_notices: [...setAside] };
      if (cmd === "workspace_tree") {
        const folder = String(a.folder ?? "");
        const listed = OWN[folder] ?? [];
        return {
          entries: live ? kept(folder, listed) : listed,
          more: 0,
          repos:
            folder === ""
              ? ["k8s-operator", "purlis", "theme-lab"].map((name) => ({
                  name,
                  inside_repos: !AT_THE_TOP.has(name),
                }))
              : [],
        };
      }
      if (cmd === "branch_tree") {
        const folder = String(a.folder ?? "");
        return { entries: folder === "" ? TOP : (UNDER[folder] ?? []), more: 0 };
      }
      // A closed repo row's count, every closed row in one ask (#3489).
      if (cmd === "repos_changed")
        return (a.repos as string[]).map((repo) => {
          const count = repo === "purlis" ? 3 : repo === "theme-lab" ? 1 : 0;
          return {
            repo,
            changes: count === 0 ? null : { folder: "", mark: "changed", count },
            trouble: null,
          };
        });
      if (cmd === "branch_status") {
        const count = a.repo === "purlis" ? 3 : a.repo === "theme-lab" ? 1 : 0;
        return {
          refused: [],
          changes: [],
          folders: count === 0 ? [] : [{ folder: "", mark: "changed", count }],
          more: 0,
          base: "main",
        };
      }
      if (cmd === "find_files") {
        const scope = a.scope as FileScope;
        const repos = scope.kind === "branch" ? [scope.repo] : ["purlis", "theme-lab"];
        return {
          files: repos.map((repo) => ({
            plane: PLANE,
            workspace: "smart-ide",
            repo,
            piece: null,
            path: "app/src/ui/titlebar/titlebar.css",
            matched: [16, 17, 18],
          })),
          branches: repos.length,
          refused: [],
          partial: [],
        };
      }
      return null;
    },
    { shouldMockEvents: true },
  );
}

function stateOf(repos: string[], absent: string[] = []): WorkspaceState {
  const panels: PanelsModel = {
    workspace: "smart-ide",
    repos,
    paths: {},
    absent,
    refused: [],
    todos: [],
    done_todos: [],
    todos_refused: null,
    personas: [],
    persona: null,
    sessions: [],
    contributed: [],
  };
  const branches: Record<string, string> = {
    purlis: "main",
    "theme-lab": "m64/engine",
    "k8s-operator": "main",
  };
  return {
    panels,
    repos: {
      workspace: "smart-ide",
      repos: repos.map((name) => ({ name, branch: branches[name] ?? "main" })),
      cache_refused: null,
    } as unknown as WorkspaceState["repos"],
    pieces: Object.fromEntries(repos.map((repo) => [repo, []])),
    piecesRefused: {},
    reading: false,
  };
}

const NO_OFFERS = new Map<string, Offer>();

const STATE_AT = "/Users/dev/Library/Application Support/purlis/state/7f3a";

/** A folder purlis set aside, as the model lists it for `smart-ide`. */
const setAsideNotice = (mark: string, sentence: string, piece: string): SetAsideNotice => {
  const path = `${STATE_AT}/trash/${mark}/${piece}`;
  return { mark, ws: "smart-ide", sentence: `${sentence} It is at \`${path}\`.`, path };
};

const SET_ASIDE = [
  setAsideNotice(
    "01KBQ0Z8M2Y3V4W5X6Y7Z8A9B0",
    "purlis moved this folder aside and could not finish: something has files open in it.",
    "fix-login",
  ),
  setAsideNotice(
    "01KBQ0Z8M2Y3V4W5X6Y7Z8A9B1",
    "purlis kept this folder aside: files changed while it was being removed.",
    "spike",
  ),
];

/** The catalogue's two rows for a failed clone the workspace does not name. */
function offersFor(repo: string): ReadonlyMap<string, Offer> {
  const row = (id: string, title: string): [string, Offer] => [
    id,
    {
      id,
      title,
      available: true,
      reason: "",
      does: { verb: "cloneMissing", workspace: "smart-ide", repos: [repo] },
    },
  ];
  return new Map([
    row(cloneMissingId(repo), `Clone ${repo}`),
    row(forgetFailedCloneId(repo), `Dismiss ${repo}`),
  ]);
}

const failedClone = (repo: string): ReadonlyMap<string, CloneState> =>
  new Map([[repo, { state: "failed", said: `${repo}: no access to this repo.` }]]);

/** The view in a left side panel, its head the view's title and its actions, as `RegionFrame`
 *  draws it (#3330), and the view under it the one scroll. */
function View({
  repos,
  absent = [],
  part = "explorer",
  failed,
}: {
  repos: string[];
  absent?: string[];
  /** The Explorer's part: `repos` is the Repos view, where a repo not cloned is listed. */
  part?: ExplorerPart;
  /** A repo whose clone failed and that the workspace does not name (#4395). */
  failed?: string;
}) {
  const [head, setHead] = useState<HTMLElement | null>(null);
  return (
    <Panel variant="side" aria-label="Explorer" role="region">
      <div
        style={{
          display: "flex",
          flexDirection: "column",
          blockSize: "26rem",
          inlineSize: "276px",
        }}
      >
        <div className="side-head" data-side="left">
          <PanelTitle className="side-title">smart-ide</PanelTitle>
          <span className="view-actions" ref={setHead} />
        </div>
        <div className="region-view" style={{ flex: "1 1 0" }}>
          <HeadActions.Provider value={head}>
            <ChatsHere.Provider value={fixedChats(nothingKnown)}>
              <Explorer
                part={part}
                plane={PLANE}
                workspace="smart-ide"
                state={stateOf(repos, absent)}
                chats={[]}
                spot={undefined}
                onPick={() => {}}
                offers={failed === undefined ? NO_OFFERS : offersFor(failed)}
                cloning={failed === undefined ? undefined : failedClone(failed)}
                onPress={() => {}}
                onReadAgain={() => {}}
                onOpenFile={() => {}}
                onSearchContents={() => {}}
              />
            </ChatsHere.Provider>
          </HeadActions.Provider>
        </div>
      </div>
    </Panel>
  );
}

const meta = {
  component: View,
  beforeEach: () => {
    core();
    return () => clearMocks();
  },
} satisfies Meta<typeof View>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Two frames on, so the held top's height is measured and drawn before the picture. */
const settled = () =>
  new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));

/** One repo: its tree, open at once, the repo and its branch beside the title. */
export const OneRepo: Story = {
  args: { repos: ["purlis"] },
  play: async ({ canvas, canvasElement }) => {
    await canvas.findByRole("row", { name: /^README\.md/ });
    await expect(canvasElement.querySelector(".side-head")).toHaveTextContent("purlis · main");
    await expect(canvas.queryByRole("button", { name: /^Files/ })).toBeNull();
    await expect(
      canvas.getByText(/One repo, so the filter covers it and the workspace's files/),
    ).toBeVisible();
    await settled();
  },
};

/** Several repos: a closed row each, with its changes and its branch; one opened in place. */
export const SeveralRepos: Story = {
  args: { repos: ["purlis", "theme-lab", "k8s-operator"] },
  play: async ({ canvas, userEvent }) => {
    // `purlis` is in `repos/`, closed with several repos (#5375); `theme-lab` an old clone at
    // the top.
    await canvas.findByRole("row", { name: /^theme-lab/ });
    await userEvent.click(canvas.getByRole("row", { name: /^repos/ }));
    const purlis = await canvas.findByRole("row", { name: /^purlis/ });
    await waitFor(() => expect(purlis).toHaveAccessibleName(/3 changes/));
    // *Selected* is the workspace's own files (#5375), and opening a repo's row leaves it so
    // (ADR 0038, amended 2026-11-05).
    await expect(canvas.getByRole("radio", { name: "Selected: smart-ide" })).toBeChecked();
    await userEvent.click(purlis);
    await expect(canvas.getByRole("radio", { name: "Selected: smart-ide" })).toBeChecked();
    await canvas.findByRole("row", { name: /^Cargo\.toml/ });
    (document.activeElement as HTMLElement | null)?.blur();
    await settled();
  },
};

/**
 * **The workspace's own folder** (#5375): its files, what purlis keeps marked *managed*, its
 * dotfiles with Show hidden on, `repos/` opened on the repos in it and an old clone at the top.
 * Walked with the keyboard: into the tree, down its rows, and `repos/` opened by →.
 */
export const WorkspaceFolder: Story = {
  args: { repos: ["purlis", "theme-lab", "k8s-operator"] },
  play: async ({ canvas, userEvent }) => {
    const tree = await canvas.findByRole("treegrid", { name: "Files of smart-ide" });
    await canvas.findByRole("row", { name: /^memory managed/ });
    await userEvent.click(canvas.getByRole("button", { name: "Show hidden" }));
    await canvas.findByRole("row", { name: /^\.claude managed/ });
    // Into the tree, onto its first row, and down.
    const first = () => tree.querySelector<HTMLElement>('[role="row"]');
    first()?.focus();
    await untilFocused(first, "the tree's first row");
    expectFocusInSight();
    await userEvent.keyboard("{ArrowDown}");
    expectFocusInSight();
    // `repos/` opened from the keyboard, on the repos in it.
    const repos = await canvas.findByRole("row", { name: /^repos/ });
    repos.focus();
    await untilFocused(() => repos, "repos/");
    await userEvent.keyboard("{ArrowRight}");
    await canvas.findByRole("row", { name: /^purlis/ });
    await userEvent.keyboard("{ArrowDown}");
    expectFocusInSight();
    await expect(canvas.getByRole("row", { name: /^theme-lab/ })).toHaveAttribute(
      "aria-level",
      "1",
    );
    (document.activeElement as HTMLElement | null)?.blur();
    await settled();
  },
};

/**
 * **A LIVE workspace's own folder** (#5377): each file says where it is kept, *Saved with the
 * project* for what the LIVE block shares and `notes`, which the person saved, and *This machine
 * only* for the rest. Walked with the keyboard: onto `deploy.sh`, and Shift+F10 opens its menu,
 * whose last row is Save with the project; Esc closes it.
 */
export const LiveWorkspaceFolder: Story = {
  args: { repos: ["purlis", "theme-lab", "k8s-operator"] },
  beforeEach: () => {
    core(true);
    return () => clearMocks();
  },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByRole("row", { name: /^notes saved with the project/ });
    await canvas.findByRole("row", { name: /^memory managed saved with the project/ });
    const script = await canvas.findByRole("row", { name: /^deploy\.sh this machine only/ });
    script.focus();
    await untilFocused(() => script, "deploy.sh");
    expectFocusInSight();
    await userEvent.keyboard("{Shift>}{F10}{/Shift}");
    const menu = await screen.findByRole("menu", undefined, { timeout: 3_000 });
    const rows = within(menu).getAllByRole("menuitem");
    await expect(rows.at(-1)).toHaveAccessibleName("Save with the project");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    // The closed menu hands the keyboard back to the row a frame or more later; blurring before
    // it lands leaves the ring in the picture in one engine and not the other.
    const row = () => canvas.queryByRole("row", { name: /^deploy\.sh this machine only/ });
    await untilFocused(row, "deploy.sh, after Esc");
    (document.activeElement as HTMLElement | null)?.blur();
    await waitFor(() => expect(document.activeElement).not.toBe(row()));
    await settled();
  },
};

/** The filter in all repos: the files found by name, under each repo's name. */
export const FilterAllRepos: Story = {
  args: { repos: ["purlis", "theme-lab", "k8s-operator"] },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByRole("row", { name: /^theme-lab/ });
    await userEvent.click(canvas.getByRole("radio", { name: "All repos" }));
    await userEvent.type(canvas.getByRole("searchbox", { name: "Filter files" }), "tit");
    const found = await canvas.findByRole("grid", { name: "Files found" });
    await waitFor(() => expect(found.querySelectorAll(".found-file")).toHaveLength(2));
    await expect(
      canvas.getByRole("button", { name: /Search contents in Workspace/ }),
    ).toBeVisible();
    (document.activeElement as HTMLElement | null)?.blur();
    await settled();
  },
};

/** **A workspace that names repos and has none cloned** (#4395): the section alone, with no line
 *  above it saying the workspace has no repos. */
export const NoRepoClonedYet: Story = {
  args: { repos: [], absent: ["k8s-operator", "theme-lab"], part: "repos" },
  play: async ({ canvas }) => {
    await expect(await canvas.findByTestId("absent")).toHaveTextContent("k8s-operator");
    await expect(canvas.queryByText("No repos in this workspace")).toBeNull();
    await settled();
  },
};

/**
 * **A clone that failed, of a repo the workspace does not name** (#4395): the core's sentence, with
 * Retry and Dismiss always shown, since a failure is what the row is there to say.
 */
export const AFailedCloneTheWorkspaceDoesNotName: Story = {
  args: { repos: ["purlis"], failed: "k8s-operator", part: "repos" },
  play: async ({ canvas }) => {
    const absent = await canvas.findByTestId("absent");
    await expect(absent).toHaveTextContent("k8s-operator: no access to this repo.");
    await expect(canvas.getByRole("button", { name: "Retry k8s-operator" })).toBeVisible();
    await expect(canvas.getByRole("button", { name: "Dismiss k8s-operator" })).toBeVisible();
    await settled();
  },
};

/**
 * **A repo the workspace names that is not cloned here** (#3790): in the Repos view, under the
 * cloned repos, in its own section, its name quieter than a cloned repo's (the secondary role, strong, never a fade).
 */
export const ARepoNotClonedHere: Story = {
  args: { repos: ["purlis", "theme-lab"], absent: ["k8s-operator"], part: "repos" },
  play: async ({ canvas, canvasElement }) => {
    const absent = await canvas.findByTestId("absent");
    await expect(absent).toHaveTextContent("Not cloned here");
    await expect(absent).toHaveTextContent("k8s-operator");
    // Quieter than a cloned repo's name, as drawn: a rule the cascade drops would leave them equal.
    const name = (repo: string, under: Element) =>
      [...under.querySelectorAll(".repo")].find((one) => one.textContent === repo);
    const notCloned = name("k8s-operator", absent);
    const cloned = name("purlis", canvasElement);
    if (notCloned === undefined || cloned === undefined) throw new Error("no repo name drawn");
    await expect(getComputedStyle(notCloned).color).not.toBe(getComputedStyle(cloned).color);
    await settled();
  },
};

/**
 * **Two folders purlis set aside, on the Explorer's notice line** (A4.3, #8160; R-641): a line
 * each, its sentence with its path and the next step, with **Reveal in {Finder}** and
 * **Dismiss**, in the Repos view beside where a refused read is said. Walked with the keyboard:
 * Tab goes to each press in turn, and Dismiss with Enter takes its line away.
 */
export const ExplorerSetAside: Story = {
  args: { repos: ["purlis"], part: "repos" },
  beforeEach: () => {
    core(false, SET_ASIDE);
    return () => {
      clearMocks();
      // The Dismiss in the play is held in module state: a replay in the same page would find
      // one line without this.
      forgetDismissed(PLANE);
    };
  },
  play: async ({ canvas, userEvent }) => {
    const lines = await canvas.findAllByTestId("set-aside-line");
    await expect(lines).toHaveLength(2);
    await expect(lines[0]).toHaveTextContent(
      "Take what you need from it, then delete it. purlis then finishes the removal by itself.",
    );
    (document.activeElement as HTMLElement | null)?.blur();
    for (const name of [/^Reveal in /, /Dismiss/, /^Reveal in /, /Dismiss/]) {
      await userEvent.tab();
      await expect(document.activeElement).toHaveAccessibleName(name);
      expectFocusInSight();
    }
    // Dismiss, from the keyboard, takes the line it is on away.
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.getAllByTestId("set-aside-line")).toHaveLength(1));
    await settled();
  },
};
