// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * PROTOTYPE (#7997, map #7990; never merged). The model behind the one Repos view, round 2: what
 * a branch folder's row is, which group it falls in, the **needs you** states that drive the
 * Repos icon's badge (one list for the whole workspace, a failed clone among them), the sweep
 * that removes finished folders by itself (#8001), and the log of what it removed, with Restore.
 * Nothing here reaches the core: the view holds the rows in memory and changes them as a person
 * would see them change.
 */
import {
  CircleCheck,
  CircleDot,
  CircleX,
  GitMerge,
  GitPullRequest,
  Moon,
  Pause,
  Swords,
  Unplug,
  FileDiff,
  type LucideIcon,
} from "lucide-react";

/**
 * **A folder's one state.** The first five are the **needs you** set: with a failed clone (a
 * repo's, not a folder's), the only things the Repos icon's badge counts. `unwired` exists only
 * where the plane carries a layer the folder lacks; a folder that lacks nothing the plane carries
 * is never unwired, and says nothing about it.
 */
export type RowState =
  | "conflict"
  | "check-failed"
  | "merge-waiting"
  | "behind-dirty"
  | "unwired"
  | "live"
  | "pr-open"
  | "idle"
  | "landed"
  | "dormant";

export interface FolderRow {
  id: string;
  repo: string;
  /** The folder's name under `.worktrees/<repo>`. */
  folder: string;
  branch: string;
  /** The task's or chat's title the folder was cut for, when one is known. */
  title?: string;
  /** **Who holds it**: the title of the chat in it, when that is not the chat it was cut for. */
  holder?: string;
  state: RowState;
  pr?: number;
  ahead: number;
  behind: number;
  /** Uncommitted files. */
  dirty: number;
  sizeGb: number;
  /** Of `sizeGb`, what build outputs (`target/`, `node_modules`) hold. */
  buildGb: number;
  /** Minutes since anything was written in it. */
  ageMin: number;
  /** Landed: minutes since its pull request merged. */
  landedMin?: number;
  /** Landed and still here because a live chat holds it: that chat's title. */
  heldBy?: string;
  /** Landed and still here because removing it failed: why, in git's or the disk's words. */
  removeFailed?: string;
  /** Brought back from the Removed log: kept until the person removes it. */
  restored?: boolean;
  /** Marked done by the person without a merge: finished, its branch kept when it goes. */
  markedDone?: boolean;
  /** Being removed now (the trash rename, #8001). */
  removing?: boolean;
  /** Marked to go by itself once it lands (#7994's bulk "Remove when finished"). */
  goesWhenFinished?: boolean;
  /** Unwired: the layer the plane carries that this folder lacks. */
  lacks?: string;
  /** Check failed: which check, and when. */
  check?: { name: string; agoMin: number };
  /** The fixture's: when and why the sweep took it, for the stories that show it gone. */
  swept?: { day: string; at: string; why: string };
}

/** A line of the Removed log (#8001): what left, when, why, and the row Restore brings back. */
export interface RemovedLine {
  id: string;
  /** "Today", or the day it went ("Nov 26"). */
  day: string;
  /** Local time it went, HH:MM. */
  at: string;
  gb: number;
  /** One shape: "#7930 merged · found at project open", "put away by you · branch kept". */
  why: string;
  row: FolderRow;
}

export interface RepoHead {
  name: string;
  /** What its own checkout is on; said only when it is not `main`. */
  branch: string;
  ahead: number;
  behind: number;
  ci: "passing" | "failing" | "running" | "none";
  uncommitted: number;
  clone?:
    { kind: "not-cloned" } | { kind: "failed"; why: string } | { kind: "cloning"; percent: number };
}

/** **The sweep** (#8001): on (finished folders go by themselves), off (the per-project switch
 *  "Remove finished folders by themselves"), or the first sweep after the upgrade, which asks. */
export type Sweep = "on" | "off" | "first";

export interface ReposData {
  workspace: string;
  repos: RepoHead[];
  rows: FolderRow[];
  removed: RemovedLine[];
  /** Free disk in GB, for the pressure rule (#7993: below 50 GB or 10% free). */
  freeGb: number;
  diskGb: number;
  /** What the idle cleanup cleared under pressure: build outputs of idle folders. */
  idleCleared?: { folders: number; gb: number };
  /** The tasks whose folder waits for room (below 15 GB free, #7993), by title. */
  waitingForDisk?: string[];
  sweep: Sweep;
}

/** The workspace's one group at the top, then each repo's. */
export type Group = "needs" | "live" | "pr" | "idle" | "finished" | "dormant";
export type RepoGroup = Exclude<Group, "needs">;

export const NEEDS_YOU: ReadonlySet<RowState> = new Set([
  "conflict",
  "check-failed",
  "merge-waiting",
  "behind-dirty",
  "unwired",
]);

export function groupOf(state: RowState): Group {
  if (NEEDS_YOU.has(state)) return "needs";
  switch (state) {
    case "live":
      return "live";
    case "pr-open":
      return "pr";
    case "idle":
      return "idle";
    case "landed":
      return "finished";
    default:
      return "dormant";
  }
}

export const REPO_GROUPS: { id: RepoGroup; title: string }[] = [
  { id: "live", title: "Chats working" },
  { id: "pr", title: "Waiting on a pull request" },
  { id: "idle", title: "Idle" },
  { id: "finished", title: "Finished" },
  { id: "dormant", title: "Dormant" },
];

/** A working group folds by itself past this many rows. */
export const FOLDS_PAST = 8;

/**
 * What each state's one icon is, its tone and its word. Every needs-you state shares the one
 * needs-you colour (the badge's); inside the other groups the group says the state, so their
 * icons stay quiet.
 */
export const STATES: Record<
  RowState,
  { icon: LucideIcon; tone: "needs" | "accent" | "quiet" | "success"; word: string }
> = {
  conflict: { icon: Swords, tone: "needs", word: "Conflicts with main" },
  "check-failed": { icon: CircleX, tone: "needs", word: "A check failed" },
  "merge-waiting": { icon: GitMerge, tone: "needs", word: "Ready to merge" },
  "behind-dirty": { icon: FileDiff, tone: "needs", word: "Uncommitted work, behind main" },
  unwired: { icon: Unplug, tone: "needs", word: "Missing a layer the plane carries" },
  live: { icon: CircleDot, tone: "accent", word: "A chat is working in it" },
  "pr-open": { icon: GitPullRequest, tone: "quiet", word: "Waiting on its pull request" },
  idle: { icon: Pause, tone: "quiet", word: "Idle: no chat in it" },
  landed: { icon: CircleCheck, tone: "success", word: "Landed" },
  dormant: { icon: Moon, tone: "quiet", word: "Dormant" },
};

/** Dormant after this many days silent (#7992). */
export const DORMANT_AFTER_DAYS = 7;

export const daysOf = (min: number) => Math.floor(min / 60 / 24);

/** The reason, in words: why the row is where it is and what happens next. */
export function stateSaid(row: FolderRow): string {
  switch (row.state) {
    case "conflict":
      return `#${row.pr} conflicts with main. Resolve it, or ask its chat to.`;
    case "check-failed":
      return `#${row.pr}: “${row.check?.name ?? "app (macOS)"}” failed ${ageSaid(row.check?.agoMin ?? 14)} ago.`;
    case "merge-waiting":
      return `#${row.pr} passed every check. Merging waits for you.`;
    case "behind-dirty":
      return `${row.dirty} uncommitted files, ${row.behind} behind main, and no chat in it to finish them.`;
    case "unwired":
      return `The plane carries its ${row.lacks ?? "ask rules"} layer, which this folder lacks. Chats here run without it until it is wired again.`;
    case "live":
      return `${row.holder ? `“${row.holder}”` : "Its chat"} is working here${row.dirty ? `, ${row.dirty} files uncommitted` : ""}.`;
    case "pr-open":
      return `#${row.pr} is open, ${row.ahead} ahead and ${row.behind} behind main.`;
    case "idle": {
      const left = DORMANT_AFTER_DAYS - daysOf(row.ageMin);
      return `No chat in it, last written ${ageSaid(row.ageMin)} ago. Dormant ${left <= 1 ? "tomorrow" : `in ${left} days`}.`;
    }
    case "landed":
      if (row.removeFailed) return `#${row.pr} merged. Removing it failed: ${row.removeFailed}`;
      if (row.heldBy)
        return `#${row.pr} merged ${ageSaid(row.landedMin ?? 60)} ago. “${row.heldBy}” still holds it, so it goes when that chat closes.`;
      return `#${row.pr} merged ${ageSaid(row.landedMin ?? 60)} ago.`;
    case "dormant":
      return `Silent ${ageSaid(row.ageMin)}, ${row.behind} behind main, no pull request. Put away keeps the branch.`;
  }
}

/**
 * **Why a finished folder is still here**, said on its row, or nothing where there is nothing to
 * add: with the sweep off or waiting for its first yes, the notice says so once, not each row.
 */
export function stillHere(row: FolderRow): string | undefined {
  if (row.state !== "landed") return undefined;
  if (row.removing) return "Being removed";
  if (row.removeFailed) return `Could not remove: ${row.removeFailed}`;
  if (row.heldBy) return `Held by “${row.heldBy}”`;
  if (row.restored) return "Restored by you: kept until you remove it";
  if (row.markedDone) return "Marked done by you, not merged: its branch is kept";
  return undefined;
}

/** **Why a folder stays out of Put away** (D2.6): every guard the sweep keeps, said. */
export function putAwayStays(row: FolderRow): string | undefined {
  if (row.removing) return "Being removed";
  if (row.state === "live") return "A chat is working in it";
  if (row.heldBy) return `Held by “${row.heldBy}”`;
  if (row.dirty > 0) return `${row.dirty} uncommitted files`;
  if (row.state !== "landed" && row.pr !== undefined) return `#${row.pr} is open`;
  return undefined;
}

/** **Why a folder stays out of Remove**: only a finished folder nobody holds goes. A restored
 *  one goes only when the person chose it. */
export function removeStays(row: FolderRow, chosen = false): string | undefined {
  if (row.state !== "landed") return "Not finished";
  if (row.removing) return "Being removed";
  if (row.heldBy) return `Held by “${row.heldBy}”`;
  if (row.restored && !chosen) return "Restored by you";
  return undefined;
}

/** Whether its branch goes with it: a merged branch is deleted; any other is kept. */
export const branchGoes = (row: FolderRow) =>
  row.state === "landed" && !row.markedDone && row.pr !== undefined;

/** The primary action a needs-you row carries, on the row and first in its menu. */
export function needsAction(row: FolderRow): { label: string; did: string } | undefined {
  switch (row.state) {
    case "conflict":
      return { label: "Resolve", did: `Start a chat in it to resolve #${row.pr}'s conflict` };
    case "check-failed":
      return { label: "See check", did: `Open #${row.pr}'s failed check` };
    case "merge-waiting":
      return { label: "Merge", did: `Merge #${row.pr}` };
    case "behind-dirty":
      return { label: "Start a chat", did: "Start a chat in it to finish its uncommitted work" };
    case "unwired":
      return { label: "Wire again", did: `Wire the ${row.lacks ?? "ask rules"} layer into it` };
    default:
      return undefined;
  }
}

/** A trailing ticket number, as titles were cut from branches: "… file list 7998". */
const TRAILING_TICKET = /\s+\(?#?\d{3,5}\)?$/;
/** The leading ticket number and the id tail a branch carries. */
const BRANCH_ID = /^\d{3,5}-|-[a-z0-9]{8}$/g;

/** **A branch as words**, for a row with no title: no id tail, no ticket, no hyphens. */
export function branchWords(branch: string): string {
  // Its id tail, and a milestone's and a ticket's numbers at its start ("m61-7988-…").
  const slug = branch.replace(BRANCH_ID, "").replace(/^(m\d+-)?(\d{3,5}-)?/i, "");
  // A branch cut from a title stops near 40 characters, often inside a word: drop that word.
  const whole = branch.length >= 44 ? slug.replace(/-[^-]*$/, "") : slug;
  const words = whole
    .replace(/[-_/]+/g, " ")
    .replace(/n t\b/g, "n't")
    .trim()
    // Never end on a word that leads somewhere: "the listed", "a chat isn't a".
    .replace(
      /(\s+(a|an|the|of|on|to|and|or|in|for|with|is|isn't|as|at|by|from|into|listed))+$/i,
      "",
    );
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** The row's name: its title, else its branch as words; never a trailing ticket number. */
export const nameOf = (row: FolderRow) =>
  (row.title ?? branchWords(row.branch)).replace(TRAILING_TICKET, "");

export function ageSaid(min: number): string {
  if (min < 60) return `${Math.max(1, Math.round(min))}m`;
  if (min < 60 * 24) return `${Math.round(min / 60)}h`;
  return `${Math.round(min / 60 / 24)}d`;
}

export function gbSaid(gb: number): string {
  if (gb <= 0) return "0 GB";
  if (gb < 1) return `${Math.max(1, Math.round(gb * 1000))} MB`;
  return `${gb < 10 ? gb.toFixed(1) : Math.round(gb)} GB`;
}

/** A size the eye should find: drawn in the body's colour, not the quiet tier's. */
export const BIG_GB = 5;

export const sum = (rows: readonly { sizeGb: number }[]) => rows.reduce((a, r) => a + r.sizeGb, 0);

/** What Remove takes from Finished: finished folders nobody holds, none being removed. */
export const removable = (rows: readonly FolderRow[]) =>
  rows.filter((r) => removeStays(r) === undefined);

/** What could go now: what Remove takes, and every dormant folder Put away may take. */
export const canGo = (rows: readonly FolderRow[]) => [
  ...removable(rows),
  ...rows.filter((r) => r.state === "dormant" && putAwayStays(r) === undefined),
];

/** How long a merged folder settles before the sweep takes it (D7.4). */
export const SETTLE_MS = 10_000;

/** "1 folder", "4 folders". */
export const folders = (n: number, word = "folder") => `${n} ${word}${n === 1 ? "" : "s"}`;

/** Pressure starts below 50 GB or 10% free, whichever is larger (#7993). */
export const underPressure = (d: Pick<ReposData, "freeGb" | "diskGb">) =>
  d.freeGb < Math.max(50, d.diskGb * 0.1);

/** No new task folder is cut below this (#7993). */
export const NO_NEW_FOLDERS_GB = 15;

/** The path the menu's Copy path copies. */
export const pathOf = (row: FolderRow, workspace: string) =>
  `~/IdeaProjects/charter/workspaces/${workspace}/.worktrees/${row.repo}/${row.folder}`;

export const newestFirst = (a: FolderRow, b: FolderRow) => a.ageMin - b.ageMin;
export const largestFirst = (a: FolderRow, b: FolderRow) => b.sizeGb - a.sizeGb;

/** Needs you, by urgency: what blocks others first. */
const URGENCY: RowState[] = [
  "conflict",
  "check-failed",
  "behind-dirty",
  "unwired",
  "merge-waiting",
];
export const byUrgency = (a: FolderRow, b: FolderRow) =>
  URGENCY.indexOf(a.state) - URGENCY.indexOf(b.state) || newestFirst(a, b);

/** How many things need the person: the rows in the set, and every failed clone. */
export const needsCount = (d: Pick<ReposData, "rows" | "repos">) =>
  d.rows.filter((r) => NEEDS_YOU.has(r.state)).length +
  d.repos.filter((r) => r.clone?.kind === "failed").length;

/** What a stub says it would do: logged, and shown in the frame's log. */
export type Did = (what: string) => void;
