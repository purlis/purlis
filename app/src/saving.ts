// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { dequal } from "dequal/lite";
import { afterPaint, useOnShownAgain, useProjectShown } from "./projectShown";
import {
  commands,
  type Fixing,
  type PlaneId,
  type PlaneSaving,
  type RepoSaving,
  type SaveMerge,
} from "./bindings";
import { conflictOver } from "./resolvePress";
import { AFTER_GIT_MOVED_MS } from "./afterGitMoved";
import { followPlaneChanged, GIT, usePlaneChanged } from "./planeChanged";
import { aBeatSince, everyWhileShown } from "./whileShown";

/** The window event a finished save sends, so every reader of the save standing reads again —
 *  the title bar after the Saving tab's button, and the tab after the title bar's. */
export const PLANE_SAVED = "charter-plane-saved";

/** The window event the Saving tab sends to leave a blocked save (charter-app#295): a chat, or a
 *  terminal, opened in the plane by the project that holds it. */
export const WAY_OUT = "charter-saving-way-out";

/** What a way out asks for, and of which project. A terminal opens in `folder` where one is
 *  named (an open resolve's), and at the project's root otherwise. */
export type WayOut = { plane: string; way: "chat" | "terminal"; folder?: string };

/** Ask the project `plane` to open a chat or a terminal in its plane, or a terminal in `folder`. */
export function askWayOut(plane: string, way: WayOut["way"], folder?: string): void {
  const detail: WayOut = folder === undefined ? { plane, way } : { plane, way, folder };
  window.dispatchEvent(new CustomEvent<WayOut>(WAY_OUT, { detail }));
}

/** The window event a Fix sends once its chat is there (the operator's ruling P2): the window of
 *  the project puts the chat's tab in front, or brings forward the one already open. */
export const FIX_STARTED = "purlis-save-fix-started";

/** A Fix's chat, and the project it is in. */
export type FixStarted = { plane: string; chat: Fixing };

/** Tell the window of the project `plane` that a Fix's chat is there (`PlaneView` hears it). */
export function tellFixStarted(plane: string, chat: Fixing): void {
  window.dispatchEvent(new CustomEvent<FixStarted>(FIX_STARTED, { detail: { plane, chat } }));
}

/** The size a Fix's chat starts at, until its pane says its own: a new chat's. */
export const FIX_STARTING_SIZE = { columns: 80, rows: 24 };

/** The window event that asks a project's window for its Saving tab: a dialog's way out to
 *  where a save that did not happen is mended (LiveDialog, NO-8's follow-up #1296). */
export const OPEN_SAVING = "charter-open-saving";

/** Ask the window of the project `plane` to open its Saving tab (`PlaneView` hears it). */
export function askSavingTab(plane: string): void {
  window.dispatchEvent(new CustomEvent<{ plane: string }>(OPEN_SAVING, { detail: { plane } }));
}

/** The window event that asks a project's Saving view to run its Update from remote (qw348):
 *  the title bar's `↓N` opens the Saving tab and asks, so the progress and the result are said
 *  in one place. */
export const UPDATE_ASKED = "charter-update-asked";

/** What an asker is given once its Update runs: the update, which settles as it answers. */
type Follow = (update: Promise<void>) => void;

/** The projects whose Update was asked and not yet taken: an ask outlives the moment it takes
 *  the Saving tab to open. */
const updatesAsked = new Map<string, Follow>();

/** Ask the Saving view of the project `plane` to update it from its remote. `follow` is given the
 *  update as the view starts it, so the button that asked says it works while one runs, and never
 *  for an ask no view took. */
export function askUpdate(plane: string, follow: Follow): void {
  updatesAsked.set(plane, follow);
  window.dispatchEvent(new CustomEvent<{ plane: string }>(UPDATE_ASKED, { detail: { plane } }));
}

/** The Update asked of `plane` and not yet taken, taking it: asked once, run once. What it gives
 *  back is told of the update it starts. */
export function takeUpdateAsk(plane: string): Follow | undefined {
  const follow = updatesAsked.get(plane);
  updatesAsked.delete(plane);
  return follow;
}

/** What {@link tellSavingSaid} sends while the Saving view is open. */
export const SAVING_SAID = "charter-saving-said";

/** What a press came to, for the Saving view's result line. */
export type SavingSaid = {
  lines: string[];
  /** Whether the press was outside the view, so the keyboard goes to the line. */
  focus: boolean;
};

const savingSaid = new Map<string, SavingSaid>();

/**
 * **A press's result, for the Saving view of `plane`** (#10580). What was pressed may be gone by
 * the time the core answers, a row of Notices or the view itself, so the words are kept here until
 * a view takes them.
 */
export function tellSavingSaid(plane: string, lines: string[], focus = false): void {
  savingSaid.set(plane, { lines, focus });
  window.dispatchEvent(new CustomEvent<{ plane: string }>(SAVING_SAID, { detail: { plane } }));
}

/** The result not yet shown for `plane`, taking it. */
export function takeSavingSaid(plane: string): SavingSaid | undefined {
  const said = savingSaid.get(plane);
  savingSaid.delete(plane);
  return said;
}

/** How long a resolve is open before the window says since when. */
export const A_DAY_S = 24 * 60 * 60;

/** Whether something begun at `since` (seconds since the epoch) is a day old at `now` (ms). */
export function openForADay(since: number, now: number): boolean {
  return now / 1000 - since >= A_DAY_S;
}

/** When `at` (seconds since the epoch) was, as a sentence says it: the time alone today, then
 *  "yesterday, 14:20", and the day with it before that. */
export function whenSaid(at: number, now: Date): string {
  const then = new Date(at * 1000);
  const time = then.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  if (then.toDateString() === now.toDateString()) return time;
  const yesterday = new Date(now);
  yesterday.setDate(yesterday.getDate() - 1);
  if (then.toDateString() === yesterday.toDateString()) return `yesterday, ${time}`;
  return `${then.toLocaleDateString([], { day: "numeric", month: "short" })}, ${time}`;
}

/** How many saves pressed outside the title bar run now, by project, and who hears it move. */
const running = new Map<string, number>();
const heardRunning = new Set<() => void>();
const moveRunning = (plane: string, by: number): void => {
  running.set(plane, (running.get(plane) ?? 0) + by);
  heardRunning.forEach((hear) => hear());
};

/** Does `save` for `plane`, and has the title bar say "Saving…" for as long as it takes: a
 *  *Not a secret* and *Remove the entry* commit and push too (#10580). */
export async function whileSaving<T>(plane: string, save: () => Promise<T>): Promise<T> {
  moveRunning(plane, 1);
  try {
    return await save();
  } finally {
    moveRunning(plane, -1);
  }
}

const hearRunning = (hear: () => void) => {
  heardRunning.add(hear);
  return () => void heardRunning.delete(hear);
};

/** Whether a save pressed outside the title bar runs for `plane` ({@link whileSaving}). */
export function useSavingElsewhere(plane: string | undefined): boolean {
  return useSyncExternalStore(
    hearRunning,
    () => plane !== undefined && (running.get(plane) ?? 0) > 0,
  );
}

/** Say that a save of some project finished. */
export function tellSaved(): void {
  window.dispatchEvent(new Event(PLANE_SAVED));
}

/** How often the standing is read while nothing else asks. A file an agent writes is not an
 *  event this window hears (`planewatch.rs` watches no memory directory and no `.git`), so the
 *  title bar asks git — one `status` — this often, while the window is shown. */
export const SAVING_REREAD_MS = 10_000;

/**
 * **The project's save standing, kept fresh** (charter-app#294): asked when the project
 * changes, when it changes on disk, when the window comes back into focus, when any save
 * finishes, and every {@link SAVING_REREAD_MS} while the window is shown. Written as
 * `useAlerts` is: the command's own promise, a `gone` flag, and state set only in its callback.
 *
 * The last answer is kept while the next is on its way, so the bar never blanks between reads,
 * and an answer equal to it is not a new one: nothing drawn from it is drawn again. **Nor is an
 * ask a change of state** (felt speed, round 2): a change on disk, a focus, a beat or a save
 * reads again from where it is heard (`followPlaneChanged`), so the view holding this, each
 * project's `PlaneView`, is drawn again only for an answer that says something new.
 *
 * **`beat` false reads on no beat** (felt speed, round 2): a project behind the one in front
 * (`PlaneView`, which marks its tab) reads its standing when its git standing moves, on focus
 * and after a save, and once as it comes to the front if its standing is older than a beat, but
 * not every 10 s with every other project in one tick.
 */
export function usePlaneSaving(
  plane: PlaneId | undefined,
  beat = true,
): {
  saving: PlaneSaving | undefined;
  /** Whether a read of this project has answered, however it answered: the title bar marks the
   *  read until then (#5325), and a refused read is not one still on its way. */
  read: boolean;
  reread: () => void;
} {
  const [saving, setSaving] = useState<{ plane: PlaneId; standing: PlaneSaving }>();
  /** What is drawn, for an answer to be compared with before anything is set: an update that
   *  changes nothing still draws the hook's owner once before React lets it go. */
  const drawn = useRef(saving);
  const [answeredFor, setAnsweredFor] = useState<PlaneId>();
  const answered = useRef(answeredFor);
  /** Reads the standing again: nothing until there is a project to read. */
  const readAgain = useRef<() => void>(() => undefined);
  /** When the standing was last asked (the monotonic clock), however it was asked. */
  const askedAt = useRef<number | undefined>(undefined);
  const shown = useProjectShown();
  const shownNow = useRef(shown);
  useEffect(() => {
    shownNow.current = shown;
  }, [shown]);

  useEffect(() => {
    if (plane === undefined) return;
    let gone = false;
    // Only the newest ask's answer is drawn: one that lands after a newer ask began says less.
    let newest = 0;
    const read = () => {
      const ask = (newest += 1);
      askedAt.current = performance.now();
      void commands
        .planeSaving(plane)
        .then((answer) => {
          // Only a standing is drawn: an answer that is not one says nothing about the plane.
          if (gone || ask !== newest) return;
          if (answer.status !== "ok" || typeof answer.data?.stage !== "string") return;
          const standing = answer.data;
          if (standing.stage !== "blocked") conflictOver(plane);
          const was = drawn.current;
          if (was?.plane === plane && dequal(was.standing, standing)) return;
          drawn.current = { plane, standing };
          setSaving(drawn.current);
        })
        .catch(() => undefined)
        .finally(() => {
          if (gone || answered.current === plane) return;
          answered.current = plane;
          setAnsweredFor(plane);
        });
    };
    readAgain.current = read;
    read();
    // Its git standing moved on disk: read again, unless this is a view of a project kept behind
    // another, which reads once as its project comes back (`useRereads`).
    const stop = followPlaneChanged(
      [plane],
      () => GIT,
      () => {
        if (shownNow.current) read();
      },
      AFTER_GIT_MOVED_MS.planeSaving,
    );
    return () => {
      gone = true;
      stop();
      readAgain.current = () => undefined;
    };
  }, [plane]);

  // Coming back to the window is when the operator wants to know what came in: fetch, which the
  // core does at most once a minute, and whose answer reaches here as a plane change.
  // **Asked for the project in front and for each project's own standing** (`PlaneView`, which
  // marks a project's tab), and not by a view of a project kept behind another
  // (`projectShown.tsx`): that view shows nobody anything.
  useEffect(() => {
    if (plane === undefined || !shown) return;
    const fetch = () => void commands.planeFetch(plane).catch(() => undefined);
    window.addEventListener("focus", fetch);
    return () => window.removeEventListener("focus", fetch);
  }, [plane, shown]);

  const reread = useCallback(() => readAgain.current(), []);
  // As the beat turns on again, only a standing older than a beat is read: one asked within it,
  // as its project was opened or its git standing moved, is the one the beat would have read.
  // A switch to a project read a moment ago asks nothing more (`projectSwitch.cost.test.tsx`).
  const catchUp = useCallback(() => {
    if (aBeatSince(askedAt.current, SAVING_REREAD_MS)) readAgain.current();
  }, []);
  useRereads(reread, beat, catchUp);

  // Another project's answer is not this one's: drawn only for the project it was read for.
  return {
    saving: saving?.plane === plane ? saving?.standing : undefined,
    read: answeredFor === plane,
    reread,
  };
}

/** How close a focus and a beat (the show's read among them) must be to count as one return
 *  (D-1392-6). The engine sends the two as separate events a few milliseconds apart; a second is
 *  far inside the beat, so a beat it folds away costs nothing a person sees. */
export const RETURN_FOLD_MS = 1_000;

/** Ask again on focus, after any save, and every {@link SAVING_REREAD_MS} while the window is
 *  shown — on the window's one beat (`whileShown.ts`), which asks once more when it is shown
 *  again rather than running `git status` for a window nobody sees.
 *
 *  **One read on return** (#1392, D-1392-6): coming back to the window both shows it and focuses
 *  it, and each asked on its own, so a return ran `git status` twice. A focus or a beat within
 *  {@link RETURN_FOLD_MS} of the last read asked here is the same return and asks nothing. A
 *  finished save always asks: it is news, not a return.
 *
 *  With `beat` false, nothing on the beat; turned on again, `catchUp` once the frame is painted,
 *  for what the beat would have read meanwhile. */
function useRereads(read: () => void, beat: boolean, catchUp: () => void = read): void {
  // Not for a view of a project kept behind another (`projectShown.tsx`), which asks once as
  // its project comes back, after it is painted.
  const shown = useProjectShown();
  useOnShownAgain(read);
  const beatWas = useRef(beat);
  useEffect(() => {
    if (!shown) return;
    // The monotonic clock: a wall clock set back would fold every return until it caught up.
    let last: number | undefined;
    const again = () => {
      last = performance.now();
      read();
    };
    const returned = () => {
      if (last !== undefined && performance.now() - last < RETURN_FOLD_MS) return;
      again();
    };
    window.addEventListener("focus", returned);
    window.addEventListener(PLANE_SAVED, again);
    const stop = beat ? everyWhileShown(SAVING_REREAD_MS, returned) : undefined;
    // The beat turned on again: what it would have read meanwhile, once the frame is painted.
    const cancel = beat && !beatWas.current ? afterPaint(catchUp) : undefined;
    beatWas.current = beat;
    return () => {
      window.removeEventListener("focus", returned);
      window.removeEventListener(PLANE_SAVED, again);
      stop?.();
      cancel?.();
    };
  }, [read, shown, beat, catchUp]);
}

/** How many mounted hooks hold each project and workspace's repo rows (`useRepoSavingKept`). */
const kept = new Map<string, number>();

function keyOf(plane: PlaneId | undefined, workspace: string | undefined): string | undefined {
  return plane === undefined || workspace === undefined ? undefined : `${plane}\u0000${workspace}`;
}

/**
 * Keeps a project's repo rows while this is mounted, for a project behind the one in front: a
 * switch back to it draws them at once (FR-27). It asks for nothing and draws nothing; the rows
 * are {@link useRepoSaving}'s, and are forgotten once nothing holds them.
 */
export function useRepoSavingKept(plane: PlaneId, workspace: string | undefined): void {
  const key = keyOf(plane, workspace);
  useEffect(() => {
    if (key === undefined) return;
    kept.set(key, (kept.get(key) ?? 0) + 1);
    return () => {
      const left = (kept.get(key) ?? 1) - 1;
      if (left > 0) kept.set(key, left);
      else kept.delete(key);
    };
  }, [key]);
}

/**
 * **The workspace's repos' save standing, kept fresh** (charter-app#299): one row per clone,
 * read as {@link usePlaneSaving} reads the plane and at the same moments. `undefined` until
 * the first answer, and for no workspace at all — the strip of chats outside every workspace
 * has no repos.
 *
 * **The last answer for each project something holds, not only the one in front's** (FR-27):
 * a project switched back to draws the rows it had at once and asks again behind them, rather
 * than drawing none, waiting on `git status` per clone, and drawing the window again when it
 * answers. An answer that says what is already drawn draws nothing.
 */
export function useRepoSaving(
  plane: PlaneId | undefined,
  workspace: string | undefined,
): RepoSaving[] | undefined {
  const [repos, setRepos] = useState<Readonly<Record<string, RepoSaving[]>>>({});
  /** What is drawn, for an answer to be compared with before anything is set: an update that
   *  changes nothing still draws the hook's owner once before React lets it go. */
  const drawn = useRef(repos);
  const [asked, setAsked] = useState(0);
  // At its own turn after a move (`afterGitMoved.ts`, H8).
  const changed = usePlaneChanged(
    plane === undefined ? [] : [plane],
    GIT,
    AFTER_GIT_MOVED_MS.workspaceSaving,
  );
  const key = keyOf(plane, workspace);

  useEffect(() => {
    if (plane === undefined || workspace === undefined || key === undefined) return;
    let gone = false;
    void commands
      .workspaceSaving(plane, workspace)
      .then((answer) => {
        if (gone || answer.status !== "ok" || !Array.isArray(answer.data)) return;
        const rows = answer.data;
        if (same(drawn.current[key], rows)) return;
        // Only what something still holds is kept, and the pair in front.
        const still = Object.entries(drawn.current).filter(([one]) => one !== key && kept.has(one));
        drawn.current = { ...Object.fromEntries(still), [key]: rows };
        setRepos(drawn.current);
      })
      .catch(() => undefined);
    return () => {
      gone = true;
    };
  }, [plane, workspace, key, asked, changed]);

  const askAgain = useCallback(() => setAsked((n) => n + 1), []);
  useRereads(askAgain, true);
  return key === undefined ? undefined : repos[key];
}

/** Whether two answers say the same: the core sends plain data, so its JSON is the answer. */
function same(drawn: RepoSaving[] | undefined, answer: RepoSaving[]): boolean {
  return drawn !== undefined && JSON.stringify(drawn) === JSON.stringify(answer);
}

/** The stages, furthest back first. */
const STAGES = ["blocked", "changed", "committed", "pr-open", "saved"];

/** How far back a stage is: smaller is further back. A stage charter does not know is saved. */
export function behindness(stage: string): number {
  const at = STAGES.indexOf(stage);
  return at === -1 ? STAGES.length : at;
}

/** How many changed files a repo's save takes: all but the secret scan's allowlist (ADR 0141). */
export function repoFilesToSave(repo: RepoSaving): number {
  return Math.max(0, repo.changed - repo.held);
}

/** Whether pressing a repo's Save could do anything: it is saved at all, and it has files a save
 *  takes, a blocked save to try again, or commits a push would carry. */
export function repoSavable(repo: RepoSaving): boolean {
  return (
    repo.stage !== "off" &&
    (repoFilesToSave(repo) > 0 ||
      repo.stage === "blocked" ||
      (repo.stage === "committed" && repo.pushes))
  );
}

/**
 * What a set of repos call their requests: their forge's noun when they share one, else the
 * glossary's own word, `request`, which names a pull request and a merge request both.
 */
export function requestOf(repos: readonly RepoSaving[]): string {
  const nouns = new Set(repos.map((repo) => repo.request));
  return nouns.size === 1 ? [...nouns][0] : "request";
}

/** What carries a save's request: the forge's noun for it, and where it stands with merging. */
type Merging = { request: string; merge?: SaveMerge | null };

/** Whether a save's request is red: a check failed on it, so it stays open and unmerged. */
export function requestIsRed(of: Merging): boolean {
  return of.merge?.state === "red";
}

/**
 * **What a pushed save waits on, as the Saving view and the title bar say it** (ADR 0051,
 * amended 2026-10-13). purlis merges a `pr-merge` save's request itself, behind its own reading
 * of every check, and what its last look found is the standing's `merge`:
 *
 * - `red`: a check failed, required or not. It is not merged, and the words name what failed;
 * - `waiting`: its checks are running, or have not started yet. purlis looks again by itself.
 *   A wait nothing purlis reads will end says so, and one for want of a sign-in says that;
 * - `queued`: it is in its branch's merge queue or merge train;
 * - `cannot-merge`: a conflict, a required review, or another rule of the forge's own;
 * - `merged`: merged, and the project has not moved onto what merged yet.
 *
 * With no `merge` (a `pr` save, which purlis never merges) the words are the ones they were.
 */
export function requestWords(of: Merging): string {
  const waiting = `Pushed — waiting on its ${of.request}`;
  const merge = of.merge;
  if (merge == null) return waiting;
  switch (merge.state) {
    case "red":
      return `Pushed — its ${of.request} is red: ${merge.why}`;
    case "waiting":
      if (merge.needs === "person")
        return `Pushed — its ${of.request} waits, and nothing says for how long: ${merge.why}`;
      if (merge.needs === "sign-in")
        return `Pushed — purlis needs a sign-in to look at its ${of.request}`;
      return `Pushed — its ${of.request} waits for its checks`;
    case "queued":
      return `Pushed — its ${of.request} is in the merge queue`;
    case "cannot-merge":
      return `Pushed — its ${of.request} cannot merge`;
    case "merged":
      return `Merged — moving onto what merged`;
    default:
      return waiting;
  }
}

/** A repo's stage, as its row and the title bar say it. */
export function repoStageText(repo: RepoSaving): string {
  switch (repo.stage) {
    case "off":
      return "Off — purlis does not save this repo";
    case "blocked":
      return `Blocked: ${repo.blocked ?? "the last save could not finish"}`;
    case "changed":
      if (repo.held === 0) return `${repo.changed} changed`;
      return repoFilesToSave(repo) === 0
        ? "Allowlist edit held back"
        : `${repoFilesToSave(repo)} changed, allowlist edit held back`;
    case "committed":
      return repo.ahead === null ? "Committed, not pushed" : `${repo.ahead} committed, not pushed`;
    case "pr-open":
      return requestWords(repo);
    default:
      return "Saved";
  }
}

/**
 * **Where a repo's Save goes**, said before anyone presses it (ADR 0051, amended 2026-09-25):
 * the steps `reposave::save_as` takes, by mode, including where it stops short. A save always
 * commits every changed file but the secret scan's allowlist (ADR 0141) on the branch the clone
 * is on, and goes nowhere where that is the one change; in a request mode on the request's
 * base or the default branch, that commit is then pushed as a branch of charter's own, never to
 * the branch itself.
 */
export function repoSaveGoesTo(repo: RepoSaving, workspace: string): string {
  if (repo.mode === "off") return "Nowhere — purlis does not save it";
  const on = repo.branch;
  if (on === null) return "Nowhere — the clone is not on a branch; check one out first";
  if (repo.held > 0 && !repoSavable(repo))
    return "Nowhere — a save leaves the secret scan's allowlist out; to keep the edit, commit it yourself in a terminal";
  const noForge = "its origin is not on a forge purlis knows";
  switch (repo.mode) {
    case "commit":
      return `Commits on ${on} — nothing is pushed`;
    case "push":
      return repo.pushes
        ? `Commits on ${on} and pushes ${on}`
        : `Commits on ${on} — nothing is pushed: ${noForge}`;
    case "pr":
    case "pr-merge": {
      if (!repo.pushes) return `Commits on ${on}, then stops: ${noForge}`;
      if (repo.target === null)
        return `Commits on ${on}, then stops: purlis does not know where a ${repo.request} goes — set [repos.${repo.name}] branch`;
      const pushed = repo.ownBranch
        ? `pushes that commit as purlis/${workspace}/… (never to ${on})`
        : `pushes ${on}`;
      const merge =
        repo.mode === "pr-merge" ? ", and merges it once every check on it has passed" : "";
      return `Commits on ${on}, ${pushed}, and opens a ${repo.request} into ${repo.target}${merge}`;
    }
    default:
      return `Saved by mode ${repo.mode}`;
  }
}

/** What saving everything said: every line, and every refusal in the core's words. */
export type SavedAll = { said: string[]; refused: string[] };

/**
 * **Save all** (charter-app#299): the plane, when `plane` is true, then each repo in `repos`,
 * one after another — a repo's save may push and open a pull request, and the core runs one
 * save per tree at a time anyway. A refusal does not stop the rest: each is its own tree.
 */
export async function saveAll(
  planeId: PlaneId,
  plane: boolean,
  message: string | null,
  workspace: string | undefined,
  repos: readonly RepoSaving[],
): Promise<SavedAll> {
  const out: SavedAll = { said: [], refused: [] };
  const take = (got: { status: "ok"; data: string[] } | { status: "error"; error: string }) => {
    if (got.status === "ok") out.said.push(...got.data);
    else out.refused.push(got.error);
  };
  const guarded = async (run: () => Promise<Parameters<typeof take>[0]>) => {
    try {
      take(await run());
    } catch (err: unknown) {
      out.refused.push(String(err));
    }
  };
  if (plane) await guarded(() => commands.savePlane(planeId, message));
  if (workspace !== undefined)
    for (const repo of repos.filter(repoSavable))
      await guarded(() => commands.saveRepo(planeId, workspace, repo.name, null));
  return out;
}
