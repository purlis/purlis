// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type {
  Counts,
  FolderRow,
  FolderState,
  ReadState,
  RepoFolders,
  ReposModel,
  ReposModelChanged,
  Totals,
  WorkingKind,
  WorkspaceRepos,
} from "./bindings";

/**
 * **The Repos view's typed fixture** (V3, #8135; R-569, R-456): `ReposModel`s written by hand
 * against the generated bindings, so a change in V2.2's types fails the build here (`tsc`), and
 * the events that patch them. K1's app test later records the real model and events as JSON
 * and checks the two agree, field for field.
 *
 * The big case is the 168-folder, 253 GB smart-ide workspace in two repos, with long names and
 * phase 1's three states (Finished, Unfinished, NotRead).
 */

export const PLANE = "/Users/dev/charter";
export const WORKSPACE = "smart-ide";

const GB = 1_000_000_000;
const MEASURED_AT = "2026-11-28T09:00:00Z";

/** Phase 1's three states, as `reposmodel::state()` answers them. */
export const FINISHED: FolderState = { kind: "finished", of: { kind: "due" } };
export const UNFINISHED: FolderState = { kind: "unfinished" };
export const NOT_READ: FolderState = { kind: "not_read" };

/** A row id as core writes it (`row_id`: the repo and the branch, R-290). */
export const idOf = (repo: string, branch: string): string =>
  `branch ${repo.length}:${repo}/${branch}`;

/** **One branch folder's row**: `title` is its task's or chat's, else none. Its `name` is left
 *  empty, so the view falls back to the title or branch the stories assert on; core's own words
 *  are held to `reposModel.rows.json` and `ReposView.tracer.json`. */
export function aFolder(
  repo: string,
  branch: string,
  state: FolderState,
  { title = null, bytes = null }: { title?: string | null; bytes?: number | null } = {},
): FolderRow {
  return {
    id: idOf(repo, branch),
    kind: "branch",
    repo,
    piece: `${branch}-0000`,
    branch,
    path: `${PLANE}/workspaces/${WORKSPACE}/.worktrees/${repo}/${branch}`,
    title,
    state,
    reasons: [],
    size:
      bytes === null
        ? { kind: "not_measured" }
        : {
            kind: "known",
            total: bytes,
            build_outputs: null,
            measured_at: MEASURED_AT,
            stale: false,
          },
    untouched_since: null,
    owner: null,
    last_commit: null,
    request: null,
    ahead: null,
    behind: null,
    changed: null,
    settling: null,
    busy: null,
    // The shape core sends (M1): a tip naming the branch, and Working's sub-group. The name stays
    // empty, so what the stories draw is the branch, as before M1.
    words: { name: "", short: null, second: null, clamp: 1, trail: null, act: null, tip: [branch] },
    working: WORKING[state.kind] ?? null,
    stale: false,
  };
}

/** The sub-group core places a row of each state in, as a gone or unfinished row with no time
 *  it was last touched is placed (M1's `working_kind`). */
const WORKING: Partial<Record<FolderState["kind"], WorkingKind>> = {
  working: { kind: "chat_working", holder: null },
  unfinished: { kind: "idle", dormant_in_days: 7 },
  gone: { kind: "idle", dormant_in_days: 7 },
};

const NO_COUNTS: Counts = {
  needs_you: 0,
  working: 0,
  finished: 0,
  finished_can_go: 0,
  finished_held: 0,
  dormant: 0,
  unfinished: 0,
  gone: 0,
  set_aside: 0,
};

function totalsOf(folders: FolderRow[]): Totals {
  const sizes = folders.map((row) => (row.size.kind === "known" ? row.size.total : null));
  const known = sizes.every((size) => size !== null);
  const notRead = folders.some((row) => row.state.kind === "not_read");
  return {
    bytes: known && !notRead ? sizes.reduce((sum, size) => sum + (size ?? 0), 0) : null,
    folders: folders.length,
    can_go: null,
    can_go_finished: null,
    can_go_build_outputs: null,
    dormant: null,
    dormant_can_go: null,
    dormant_can_go_count: 0,
    set_aside_bytes: null,
    unmeasured: sizes.filter((size) => size === null).length,
    upper_bound: false,
  };
}

function countsOf(folders: FolderRow[]): Counts {
  const of = (kind: FolderState["kind"]) => folders.filter((row) => row.state.kind === kind);
  return {
    ...NO_COUNTS,
    finished: of("finished").length,
    finished_can_go: of("finished").length,
    unfinished: of("unfinished").length,
  };
}

/** A repo of the workspace, cloned, holding `folders`. */
export function aRepo(repo: string, folders: FolderRow[]): RepoFolders {
  return { repo, clone: { kind: "cloned" }, subtotal: totalsOf(folders), head: null, folders };
}

/** The workspace's part of the model: its repos, and how far their first readings have got. */
export function aWorkspace(
  repos: RepoFolders[],
  read: ReadState = { kind: "read", at: MEASURED_AT },
  workspace = WORKSPACE,
): WorkspaceRepos {
  const folders = repos.flatMap((repo) => repo.folders);
  return {
    workspace,
    read,
    totals: totalsOf(folders),
    counts: countsOf(folders),
    repos,
    removed: [],
    earlier: 0,
    notices: [],
  };
}

/** **The whole model**, at `generation`. Its `badge` is given, as the app gives it: the window
 *  never counts it (R-293, `reposmodel::badge`). */
export function aModel(workspaces: WorkspaceRepos[], generation = 0, badge = 0): ReposModel {
  return {
    workspaces,
    disks: [],
    proposal: null,
    merge_watch: { kind: "not_yet" },
    generation,
    view_is_mounted: false,
    set_aside_notices: [],
    badge,
  };
}

/** The model with each repo's rows taken out: what an event sends whole (`changed::head`). */
export function headOf(model: ReposModel): ReposModel {
  return {
    ...model,
    workspaces: model.workspaces.map((ws) => ({
      ...ws,
      repos: ws.repos.map((repo) => ({ ...repo, folders: [] })),
    })),
  };
}

/** **One `repos-model-changed`** at `generation`: the rows upserted and gone in the workspace,
 *  and the head of `now`, the model after it. */
export function anEvent(
  generation: number,
  now: ReposModel,
  { upserted = [], gone = [] }: { upserted?: FolderRow[]; gone?: string[] } = {},
): ReposModelChanged {
  return {
    plane: PLANE,
    generation,
    rows_upserted: upserted.map((row) => ({ workspace: WORKSPACE, row })),
    rows_gone: gone.map((id) => ({ workspace: WORKSPACE, id, removed: null })),
    removed_upserted: [],
    removed_gone: [],
    head: { ...headOf(now), generation },
    acts: [],
  };
}

/** Long task titles, as chats name them: the words a row's name is drawn from. */
const TITLES = [
  "Repos view F1.2: the full state table, each state moved only by its mover",
  "Dispatch: a held start's token follows the hold, a start not yet begun is listed and cancelled",
  "C1: recently_closed lists a repo's closed requests on GitHub and GitLab",
  "The sweeper on Held, behind sweeper.lock, running Propose with a forge that never asks",
  "Explorer narrowed to one branch folder, with its way back out in one press",
  "Measure each folder's build outputs at background priority, once per folder",
];

/**
 * **The smart-ide case** (R-569): 168 branch folders, 253 GB, in two repos, `purlis` (150) and
 * `site` (18). Every third has a long title, the rest only their branch. States go Finished,
 * Unfinished, Unfinished, in turn; the last `notRead` folders are not read yet.
 */
export function smartIde({
  folders = 168,
  notRead = 0,
  read,
}: { folders?: number; notRead?: number; read?: ReadState } = {}): ReposModel {
  const site = Math.round((folders * 18) / 168);
  const bytes = (n: number) =>
    n === 0
      ? 253 * GB - (folders - 1) * Math.floor((253 * GB) / folders)
      : Math.floor((253 * GB) / folders);
  const rows = Array.from({ length: folders }, (_, n) => {
    const repo = n < folders - site ? "purlis" : "site";
    const state = n >= folders - notRead ? NOT_READ : [FINISHED, UNFINISHED, UNFINISHED][n % 3];
    return aFolder(
      repo,
      `repos-view-${String(n).padStart(3, "0")}-folder-${n.toString(36)}`,
      state,
      {
        title: n % 3 === 0 ? TITLES[(n / 3) % TITLES.length] : null,
        bytes: bytes(n),
      },
    );
  });
  const of = (repo: string) => rows.filter((row) => row.repo === repo);
  return aModel([aWorkspace([aRepo("purlis", of("purlis")), aRepo("site", of("site"))], read)]);
}

/**
 * **One repo, every phase-1 state** (`S:OneRepo`): two Finished rows, two Unfinished, and three
 * not read yet, which the view draws last.
 */
export function oneRepo(read?: ReadState): ReposModel {
  return aModel([
    aWorkspace(
      [
        aRepo("purlis", [
          aFolder("purlis", "repos-view-not-read-1", NOT_READ),
          aFolder("purlis", "v2-5-repos-model-changed", FINISHED, {
            title: "repos-model-changed follows as one coalesced, ordered event",
          }),
          aFolder("purlis", "dispatch-held-start", UNFINISHED, {
            title: "A held start's token follows the hold",
          }),
          aFolder("purlis", "repos-view-not-read-2", NOT_READ),
          aFolder("purlis", "c1-recently-closed", FINISHED),
          aFolder("purlis", "explorer-narrowed", UNFINISHED),
          aFolder("purlis", "repos-view-not-read-3", NOT_READ),
        ]),
      ],
      read,
    ),
  ]);
}

/** **Reading 40 of 133 branches** (`Reading`): 133 folders in one repo, 40 read, 93 not. */
export function reading({ done = 40, of = 133 }: { done?: number; of?: number } = {}): ReposModel {
  const folders = Array.from({ length: of }, (_, n) =>
    aFolder("purlis", `branch-${String(n).padStart(3, "0")}`, n < done ? UNFINISHED : NOT_READ),
  );
  return aModel([aWorkspace([aRepo("purlis", folders)], { kind: "reading", done, of })]);
}

/** **A workspace with no repos** (`S:Empty`). */
export const noRepos = (): ReposModel => aModel([aWorkspace([])]);

/** **Repos and no branch folders** (`S:NoFolders`). */
export const noFolders = (): ReposModel =>
  aModel([aWorkspace([aRepo("purlis", []), aRepo("site", [])])]);
