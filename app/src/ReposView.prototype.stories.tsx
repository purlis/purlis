// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * PROTOTYPE (#7997, map #7990; never merged). **The one Repos view, round 3: variant C, triage**,
 * the person's pick: repo lines, tiles that filter the one list, needs you first, two-line rows.
 * Its edge stories and the states the critique asked for follow. The floating bar switches the
 * frame: Panel (260 px) and Sidebar (300 px), where the filters are one strip of chips, and Tall,
 * where they are the big tiles.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { FOLDERS } from "./ReposView.prototype.fixture";
import type {
  FolderRow,
  RemovedLine,
  RepoHead,
  ReposData,
  RowState,
} from "./ReposView.prototype.model";
import { ReposIcon, ReposViewPrototype } from "./ReposView.prototype";
import { ActivityGroup } from "./ui/activity/ActivityItem";

const PURLIS: RepoHead = {
  name: "purlis",
  branch: "main",
  ahead: 0,
  behind: 3,
  ci: "passing",
  uncommitted: 2,
};
const SECOND: RepoHead = {
  name: "purlis-forge-lock-verify-1",
  branch: "main",
  ahead: 0,
  behind: 0,
  ci: "none",
  uncommitted: 0,
};

/** Every folder before any sweep, as the fixture holds them. */
const ALL = FOLDERS.map((r) => ({ ...r, swept: undefined }));
/** What the sweep took, as the Removed log says it. */
const SWEPT: RemovedLine[] = FOLDERS.flatMap((r) =>
  r.swept
    ? [
        {
          id: `removed:${r.id}`,
          day: r.swept.day,
          at: r.swept.at,
          gb: r.sizeGb,
          why: r.swept.why,
          row: { ...r, swept: undefined },
        },
      ]
    : [],
).sort((a, b) => (a.day === b.day ? b.at.localeCompare(a.at) : a.day === "Today" ? -1 : 0));
const AFTER_SWEEP = FOLDERS.filter((r) => !r.swept);

const base: ReposData = {
  workspace: "smart-ide",
  repos: [PURLIS, SECOND],
  rows: AFTER_SWEEP,
  removed: SWEPT,
  freeGb: 120,
  diskGb: 926,
  sweep: "on",
};

const only = (repo: string, rows = AFTER_SWEEP) => rows.filter((r) => r.repo === repo);
const removedOf = (repo: string) => SWEPT.filter((l) => l.row.repo === repo);

/** The rows with some waiting on a pull request moved to other states. */
function withStates(states: RowState[], rows = AFTER_SWEEP): FolderRow[] {
  const picked = rows
    .filter((r) => r.repo === "purlis" && r.state === "pr-open")
    .slice(0, states.length);
  return rows.map((r) => {
    const at = picked.indexOf(r);
    if (at < 0) return r;
    const state = states[at];
    return {
      ...r,
      state,
      dirty: state === "behind-dirty" ? 7 : r.dirty,
      behind: state === "behind-dirty" ? 12 : r.behind,
      lacks: state === "unwired" ? "ask rules" : undefined,
      check: state === "check-failed" ? { name: "stories (WebKit)", agoMin: 40 } : undefined,
    };
  });
}

/** Under pressure the idle cleanup has cleared the build outputs of the four biggest idle
 *  folders, and every total says so. */
function idleCleared(rows: FolderRow[]) {
  const idle = rows
    .filter((r) => r.state === "idle" && r.buildGb > 0)
    .sort((a, b) => b.buildGb - a.buildGb)
    .slice(0, 4);
  const gb = idle.reduce((a, r) => a + r.buildGb, 0);
  const ids = new Set(idle.map((r) => r.id));
  return {
    rows: rows.map((r) =>
      ids.has(r.id) ? { ...r, sizeGb: +(r.sizeGb - r.buildGb).toFixed(1), buildGb: 0 } : r,
    ),
    idleCleared: { folders: idle.length, gb },
  };
}

const quiet = AFTER_SWEEP.map((r) =>
  ["conflict", "check-failed", "merge-waiting"].includes(r.state)
    ? { ...r, state: "pr-open" as const }
    : r,
);

const DATA = {
  full: base,
  firstSweep: {
    ...base,
    rows: ALL.map((r) => ({ ...r, removeFailed: undefined })),
    removed: [],
    sweep: "first",
  },
  sweepOffNothing: {
    ...base,
    rows: AFTER_SWEEP.filter((r) => r.state !== "landed"),
    sweep: "off",
  },
  sweepOff: {
    ...base,
    rows: ALL.map((r) => ({ ...r, removeFailed: undefined })),
    removed: [],
    sweep: "off",
  },
  pressure: { ...base, freeGb: 19, ...idleCleared(AFTER_SWEEP) },
  waitingForDisk: {
    ...base,
    freeGb: 12,
    waitingForDisk: ["Prototype the narrowed file list", "Fault suite B2 for the pool's runner"],
    ...idleCleared(AFTER_SWEEP),
  },
  removing: {
    ...base,
    rows: AFTER_SWEEP.map((r) =>
      r.heldBy && r.repo === "purlis" ? { ...r, heldBy: undefined, removing: true } : r,
    ),
  },
  cloning: {
    ...base,
    repos: [PURLIS, { ...SECOND, clone: { kind: "cloning", percent: 42 } }],
    rows: only("purlis"),
    removed: removedOf("purlis"),
  },
  featureBranch: {
    ...base,
    repos: [
      { ...PURLIS, branch: "7997-repos-view-round-2", ahead: 4, behind: 12, ci: "failing" },
      SECOND,
    ],
  },
  allQuiet: { ...base, rows: quiet },
  empty: { ...base, repos: [], rows: [], removed: [] },
  noFolders: { ...base, repos: [PURLIS], rows: [], removed: [] },
  oneRepo: { ...base, repos: [PURLIS], rows: only("purlis"), removed: removedOf("purlis") },
  failedClone: {
    ...base,
    repos: [
      PURLIS,
      {
        ...SECOND,
        clone: {
          kind: "failed",
          why: "git said “Repository not found” (exit 128). Check the remote's address and your access.",
        },
      },
    ],
    rows: only("purlis"),
    removed: removedOf("purlis"),
  },
  notCloned: {
    ...base,
    repos: [PURLIS, { ...SECOND, clone: { kind: "not-cloned" } }],
    rows: only("purlis"),
    removed: removedOf("purlis"),
  },
  unwired: { ...base, rows: withStates(["unwired"]) },
  everyNeedsYou: { ...base, rows: withStates(["behind-dirty", "unwired"]) },
} satisfies Record<string, ReposData>;

/** Five folders for the bulk stories: three dormant, one idle with uncommitted files, one with a
 *  chat working in it. */
const BULK = [
  ...AFTER_SWEEP.filter((r) => r.state === "dormant").slice(0, 3),
  ...AFTER_SWEEP.filter((r) => r.state === "idle" && r.dirty > 0).slice(0, 1),
  ...AFTER_SWEEP.filter((r) => r.state === "live").slice(0, 1),
].map((r) => r.id);

const meta = {
  title: "Prototypes/Repos view (#7997)",
  component: ReposViewPrototype,
  parameters: { layout: "fullscreen" },
  args: { data: DATA.full },
} satisfies Meta<typeof ReposViewPrototype>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **The view**: repo lines, the tiles, then one list: needs you first, then Working, Finished
 *  and Dormant, each folded behind its line past 8 rows (remembered for the workspace). */
export const TheView: Story = { args: { remember: true } };
/** Raised to 55% of the window. */
export const Tall: Story = { args: { frame: "tall" } };
/** Sidebar-sized, as when the view is moved (#2885): nothing scrolls sideways at 300 px. */
export const MovedToTheSidebar: Story = { args: { frame: "sidebar" } };

/** **The first sweep after the upgrade** (#8001 item 7): it asks before it removes anything. */
export const FirstSweep: Story = { args: { data: DATA.firstSweep, frame: "tall" } };
/** **The sweep turned off** for this project (#8001 item 9): finished folders stay. */
export const SweepOff: Story = { args: { data: DATA.sweepOff, frame: "tall" } };
/** A removal in progress: the trash rename, then the Removed log. */
export const ARemovalInProgress: Story = { args: { data: DATA.removing, frame: "tall" } };

/** Disk pressure: 19 GB free; the idle cleanup cleared build outputs and the totals show it. */
export const DiskPressure: Story = { args: { data: DATA.pressure } };
/** Waiting for disk: below 15 GB no task folder is cut, and two tasks wait. */
export const WaitingForDisk: Story = { args: { data: DATA.waitingForDisk } };

/** Two repos and the workspace's one total (the default data, named as the ticket asks). */
export const TwoReposAndTheWorkspace: Story = { args: { data: DATA.full, frame: "tall" } };
/** One repo. */
export const OneRepo: Story = { args: { data: DATA.oneRepo } };
/** The second repo's clone failed: it is in Needs you, and it counts on the badge. */
export const FailedClone: Story = { args: { data: DATA.failedClone } };
/** The second repo is cloning. */
export const ACloneInProgress: Story = { args: { data: DATA.cloning } };
/** The second repo is in the workspace but not cloned here: it is not in Needs you. */
export const NotCloned: Story = { args: { data: DATA.notCloned } };
/** The repo's own checkout is on a feature branch, behind, with a failing check. */
export const RepoOnAFeatureBranch: Story = { args: { data: DATA.featureBranch } };
/** A real "unwired": the plane carries a layer this folder lacks (ruling 3). */
export const Unwired: Story = { args: { data: DATA.unwired } };
/** Every needs-you state at once. */
export const EveryNeedsYouState: Story = { args: { data: DATA.everyNeedsYou, frame: "tall" } };
/** Nothing needs you, and everything is folded: the view at rest. */
export const AtRest: Story = { args: { data: DATA.allQuiet, everythingFolded: true } };
/** For #7999: five folders chosen across groups; the selection bar offers what fits some of them,
 *  said with how many ("Put away 3 of 5…"). */
export const BulkChosen: Story = { args: { frame: "tall", chosen: BULK } };
/** For #7999: Put away on those five, its list open: what goes largest first with its repo and
 *  branch, what stays and why (a chat working in it, uncommitted files), one total. */
export const BulkPutAwayList: Story = { args: { frame: "tall", chosen: BULK, opens: "put-away" } };
/** For #8000: under pressure, "Review what can go…" open: finished folders removed and dormant
 *  ones put away, largest first, with one total. */
export const DiskPressureReview: Story = {
  args: { data: DATA.pressure, frame: "tall", opens: "can-go" },
};

/** The switch off, with nothing finished that can go: turning it on asks nothing. */
export const SweepOffNothingToGo: Story = { args: { data: DATA.sweepOffNothing } };

/** A workspace with no repos. */
export const Empty: Story = { args: { data: DATA.empty } };
/** A repo with no branch folders. */
export const NoFolders: Story = { args: { data: DATA.noFolders } };

/** **The Repos icon**: its badge counts what needs you in the one needs-you colour; disk
 *  pressure is a mark of its own shape. */
export const TheBadge: Story = {
  render: () => {
    const cases: [string, ReposData][] = [
      ["Nothing needs you", DATA.allQuiet],
      ["3 need you", base],
      ["A failed clone too", DATA.failedClone],
      ["12 need you", { ...base, rows: withStates(Array(9).fill("check-failed") as RowState[]) }],
      ["Disk is low", { ...DATA.pressure, rows: quiet }],
      ["3 need you, disk is low", DATA.pressure],
    ];
    return (
      <div style={{ display: "flex", gap: "var(--space-8)", padding: "var(--space-6)" }}>
        {cases.map(([name, data]) => (
          <figure
            key={name}
            style={{ margin: 0, display: "grid", justifyItems: "center", gap: "var(--space-3)" }}
          >
            <ActivityGroup role="toolbar" aria-label={name} aria-orientation="vertical">
              <ReposIcon data={data} selected={false} />
            </ActivityGroup>
            <figcaption className="ui-text-meta">{name}</figcaption>
          </figure>
        ))}
      </div>
    );
  },
};
