// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * PROTOTYPE (#7997, map #7990; never merged). **The one Repos view, round 3: variant C, triage**,
 * built on the round-2 critique's 17 changes and the rulings on its two open points. Drawn in a
 * frame the size of the Panel's left half, beside the left activity bar's Repos icon and its
 * needs-you badge. Built from `app/src/ui` and the theme's tokens only.
 *
 * - **Pinned at the top**: the repo lines, and the filters. In the Tall frame the filters are the
 *   big tiles; in the Panel and the sidebar, one strip of chips. Each number is said once.
 * - **The one list**: needs you first (a failed clone among them, each with its action), then
 *   Working (split into a chat working, waiting on a pull request and idle), Finished and
 *   Dormant, each folded past 8 rows. A row is one line; a second line only where it says
 *   something the first does not.
 * - **Every bulk act keeps the sweep's guards**: its confirm list names what goes, what stays and
 *   why, and nothing goes without that list. The first sweep is one path, through the list.
 * - **Works, in memory**: Files-style choosing and the selection bar, Restore, Try again, Merge
 *   with its 10 s settle, free space that follows what went. What would reach git or a chat is a
 *   stub that says what it would do, in the log under the frame.
 */
import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import {
  Check,
  CircleCheck,
  CircleDot,
  CircleX,
  Ellipsis,
  FolderGit2,
  FolderTree,
  GitPullRequest,
  LoaderCircle,
  MessagesSquare,
  Moon,
  Pause,
  RotateCcw,
  Search,
  TriangleAlert,
  Undo2,
  X,
} from "lucide-react";
import { Button, IconButton, ToggleButton } from "./ui/button/Button";
import {
  ActivityBarFrame,
  ActivityCount,
  ActivityGroup,
  ActivityItem,
} from "./ui/activity/ActivityItem";
import { Panel } from "./ui/panel/Panel";
import { List, ListRow, ListRowSection, type Selection } from "./ui/list/List";
import { ListFoldSection, ListRun } from "./ui/list/Fold";
import { RowBelow, RowLabel, RowLead, RowTrail } from "./ui/list/Row";
import { Menu, MenuItem, MenuSeparator, MenuTrigger, MenuWords } from "./ui/menu/Menu";
import { RoundCount } from "./ui/badge/Badge";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { Dialog } from "./ui/dialog/Dialog";
import { Notice } from "./Notice";
import {
  BIG_GB,
  DORMANT_AFTER_DAYS,
  FOLDS_PAST,
  NEEDS_YOU,
  NO_NEW_FOLDERS_GB,
  SETTLE_MS,
  STATES,
  ageSaid,
  branchGoes,
  byUrgency,
  daysOf,
  folders,
  gbSaid,
  groupOf,
  largestFirst,
  nameOf,
  needsAction,
  needsCount,
  newestFirst,
  pathOf,
  putAwayStays,
  removable,
  removeStays,
  stateSaid,
  stillHere,
  sum,
  underPressure,
  type Did,
  type FolderRow,
  type RemovedLine,
  type RepoHead,
  type ReposData,
  type Sweep,
} from "./ReposView.prototype.model";

/* ───────────────────────────── names, cut at a word ───────────────────────────── */

/**
 * **A name cut only between words**, at every width: drawn whole while it fits; else as many
 * whole words as fit, then "…". Its suffix (a pull request's number) stays whole after it. A
 * reader hears it whole. It takes no room of its own (`.rvp-name`), so the row never wraps to
 * make room for it: the name gives way, the trail stays on line one.
 */
export function CutWords({
  text,
  suffix,
  onCut,
}: {
  text: string;
  suffix?: ReactNode;
  /** Hears whether the name is cut, so its row can say it whole in its hint. */
  onCut?: (cut: boolean) => void;
}) {
  const box = useRef<HTMLSpanElement>(null);
  const probe = useRef<HTMLSpanElement>(null);
  const after = useRef<HTMLSpanElement>(null);
  const [shown, setShown] = useState(text);
  useLayoutEffect(() => {
    const room = box.current;
    const p = probe.current;
    if (!room || !p) return;
    const fit = () => {
      const avail = room.clientWidth - (after.current?.offsetWidth ?? 0);
      const fits = (s: string) => {
        p.textContent = s;
        return p.offsetWidth <= avail;
      };
      if (fits(text)) {
        onCut?.(false);
        return setShown(text);
      }
      onCut?.(true);
      const words = text.split(" ");
      let lo = 1;
      let hi = words.length - 1;
      let best = 1;
      while (lo <= hi) {
        const mid = (lo + hi) >> 1;
        if (fits(`${words.slice(0, mid).join(" ")}…`)) {
          best = mid;
          lo = mid + 1;
        } else hi = mid - 1;
      }
      setShown(`${words.slice(0, best).join(" ")}…`);
    };
    fit();
    if (typeof ResizeObserver !== "function") return;
    const watch = new ResizeObserver(fit);
    watch.observe(room);
    return () => watch.disconnect();
  }, [text, onCut]);
  return (
    <span className="rvp-name" ref={box}>
      <span className="sr-only">{text}</span>
      <span className="rvp-cut" aria-hidden="true">
        {shown}
      </span>
      {suffix !== undefined && (
        <span ref={after} className="rvp-suffix">
          {suffix}
        </span>
      )}
      <span ref={probe} className="rvp-probe" aria-hidden="true" />
    </span>
  );
}

/* ───────────────────────────── a row's parts ───────────────────────────── */

/** **The facts a row has no room for**: ahead and behind, uncommitted, build share, branch. */
function factsOf(row: FolderRow) {
  return [
    `↑${row.ahead} ↓${row.behind} on main`,
    row.dirty ? `${row.dirty} uncommitted` : "",
    row.buildGb > 0 ? `${gbSaid(row.buildGb)} of it build outputs` : "",
    row.branch,
  ].filter(Boolean);
}

/** **A row's one status mark**: its word is its name. */
function Mark({ row }: { row: FolderRow }) {
  const { icon: Icon, tone, word } = STATES[row.state];
  const failed = row.removeFailed !== undefined;
  const drawn = row.removing ? (
    <span className="rvp-mark" role="img" aria-label="Being removed">
      <LoaderCircle aria-hidden="true" className="rvp-spin" />
    </span>
  ) : (
    <span
      className="rvp-mark"
      data-tone={failed ? "needs" : tone}
      role="img"
      aria-label={failed ? "Could not remove" : word}
    >
      {failed ? <TriangleAlert aria-hidden="true" /> : <Icon aria-hidden="true" />}
    </span>
  );
  return drawn;
}

/** What one folder offers: its needs-you action first, then what applies to it. */
function FolderMenu({ row, act }: { row: FolderRow; act: Act }) {
  const primary = needsAction(row);
  return (
    <Menu aria-label={nameOf(row)} onAction={(key) => act.onRow(row, String(key))}>
      {primary && (
        <MenuItem id="primary" textValue={primary.label}>
          <MenuWords said={primary.label} />
        </MenuItem>
      )}
      <MenuItem id="open" textValue="Open its files">
        <MenuWords said="Open its files" />
      </MenuItem>
      {row.pr !== undefined && (
        <MenuItem id="pr" textValue="Open pull request">
          <MenuWords said={`Open pull request #${row.pr}`} />
        </MenuItem>
      )}
      {primary?.label !== "Start a chat" && (
        <MenuItem id="chat" textValue="Start a chat in it">
          <MenuWords said="Start a chat in it" />
        </MenuItem>
      )}
      <MenuItem id="copy" textValue="Copy path">
        <MenuWords said="Copy path" />
      </MenuItem>
      <MenuSeparator />
      {row.state !== "landed" && row.ahead > 0 && (
        <MenuItem id="push" textValue="Push">
          <MenuWords said={`Push ${row.ahead} commits`} />
        </MenuItem>
      )}
      {row.state === "pr-open" && (
        <MenuItem id="land" textValue="Land when checks pass">
          <MenuWords said="Land when checks pass" />
        </MenuItem>
      )}
      {row.buildGb > 0 && (
        <MenuItem id="build" textValue="Clear build outputs">
          <MenuWords said={`Clear build outputs · ${gbSaid(row.buildGb)}`} />
        </MenuItem>
      )}
      {row.state === "landed"
        ? removeStays(row, true) === undefined && (
            <MenuItem id="remove" textValue="Remove the folder">
              <MenuWords
                said="Remove the folder…"
                under={branchGoes(row) ? "Its merged branch is deleted" : "Its branch is kept"}
              />
            </MenuItem>
          )
        : putAwayStays(row) === undefined && (
            <MenuItem id="away" textValue="Put the folder away">
              <MenuWords said="Put the folder away…" under="Its branch is kept" />
            </MenuItem>
          )}
      {row.dirty > 0 && (
        <MenuItem id="discard" textValue="Discard uncommitted changes" variant="danger">
          <MenuWords said={`Discard ${row.dirty} uncommitted changes…`} />
        </MenuItem>
      )}
      {row.state === "dormant" && (
        <MenuItem id="delete" textValue="Delete the branch" variant="danger">
          <MenuWords said="Delete the branch…" />
        </MenuItem>
      )}
    </Menu>
  );
}

/** **The row's ⋯**: its menu, seen on the row under the pointer or the keyboard. */
function More({ label, children }: { label: string; children: ReactNode }) {
  return (
    <span className="rvp-more">
      <MenuTrigger>
        <IconButton size="sm" variant="ghost" aria-label={label} icon={<Ellipsis />} />
        {children}
      </MenuTrigger>
    </span>
  );
}

/** A size, in the body's colour when it is big enough to look for. */
const Size = ({ gb }: { gb: number }) => (
  <span className="rvp-num" data-big={gb >= BIG_GB || undefined}>
    {gbSaid(gb)}
  </span>
);

/**
 * **The row's second line**, only where it says something line one does not (ruling 1): the
 * reason a row needs you, why a finished folder is still here, or the chat working in a folder
 * cut for another. Otherwise the row is one line.
 */
export function secondLine(row: FolderRow, sweep: Sweep): string | undefined {
  if (NEEDS_YOU.has(row.state)) return stateSaid(row);
  if (row.state === "landed") {
    if (row.landedMin === 0 && !row.heldBy && !row.removing && sweep === "on")
      return `Merged just now: it goes by itself in ${SETTLE_MS / 1000} s`;
    return stillHere(row);
  }
  if (row.state === "live" && row.holder) return `“${row.holder}” is working in it`;
  return undefined;
}

/** What a one-line row says at its end, before its size: how far behind, or when it goes. */
function trailWords(row: FolderRow): string | undefined {
  if (row.state === "idle") {
    const left = DORMANT_AFTER_DAYS - daysOf(row.ageMin);
    return left <= 1 ? "dormant tomorrow" : `dormant in ${left}d`;
  }
  if (row.state === "pr-open" || row.state === "dormant")
    return row.behind > 0 ? `${row.behind} behind` : undefined;
  return undefined;
}

/** **A folder's row**: one line, and a second only where it adds something. */
function FolderRowView({ row, ctx }: { row: FolderRow; ctx: ViewCtx }) {
  const { act, data, manyRepos } = ctx;
  const primary = needsAction(row);
  const below = secondLine(row, data.sweep);
  const words = trailWords(row);
  // **Its hint**: the facts it has no room for, and its whole name where the name is cut. Where
  // the name is drawn whole the hint is the pointer's alone: a reader hears those facts with the
  // row, and Esc on it chooses none in one press (D13.5).
  const [cut, setCut] = useState(false);
  return (
    <ListRow
      id={row.id}
      textValue={nameOf(row)}
      tip={
        <span className="rvp-tip">
          {cut && <span className="rvp-tip-name">{nameOf(row)}</span>}
          {factsOf(row).join(" · ")}
        </span>
      }
      tipToPointer={!cut}
      menu={row.removing ? undefined : () => <FolderMenu row={row} act={act} />}
      data-needs={NEEDS_YOU.has(row.state) || undefined}
    >
      <RowLead>
        <Mark row={row} />
      </RowLead>
      <RowLabel>
        <CutWords
          text={nameOf(row)}
          suffix={
            row.pr !== undefined ? <span className="ui-text-meta">#{row.pr}</span> : undefined
          }
          onCut={setCut}
        />
        <span className="sr-only">. {factsOf(row).join(", ")}</span>
      </RowLabel>
      <RowTrail>
        <span className="rvp-trail ui-text-meta">
          {primary && (
            <span className="rvp-primary">
              <Button size="sm" variant="secondary" onPress={() => act.onRow(row, "primary")}>
                {primary.label}
              </Button>
            </span>
          )}
          {row.removeFailed && (
            <Button
              size="sm"
              variant="secondary"
              icon={<RotateCcw aria-hidden="true" />}
              onPress={() => act.tryAgain(row)}
            >
              Try again
            </Button>
          )}
          {row.goesWhenFinished && <span className="rvp-words">goes once merged</span>}
          {!below && manyRepos && <span className="rvp-words rvp-repo-tag">{row.repo}</span>}
          {words && <span className="rvp-words">{words}</span>}
          <Size gb={row.sizeGb} />
          <span className="rvp-age">{ageSaid(row.landedMin ?? row.ageMin)}</span>
          {row.removing ? (
            <span className="rvp-more-room" />
          ) : (
            <More label={`More for ${nameOf(row)}`}>
              <FolderMenu row={row} act={act} />
            </More>
          )}
        </span>
      </RowTrail>
      {below && (
        <RowBelow clamp={NEEDS_YOU.has(row.state) ? 2 : 1}>
          <span
            className="rvp-reason"
            data-tone={row.removeFailed || NEEDS_YOU.has(row.state) ? "needs" : undefined}
          >
            {below}
            {manyRepos && <span className="rvp-repo-tag"> · {row.repo}</span>}
          </span>
        </RowBelow>
      )}
    </ListRow>
  );
}

/** **A failed clone, in Needs you**: it counts on the badge. */
function CloneFailedRow({ repo, act }: { repo: RepoHead; act: Act }) {
  const why = repo.clone?.kind === "failed" ? repo.clone.why : "";
  return (
    <ListRow id={`clone:${repo.name}`} textValue={`Cloning ${repo.name} failed`}>
      <RowLead>
        <span className="rvp-mark" data-tone="needs" role="img" aria-label="Clone failed">
          <CircleX aria-hidden="true" />
        </span>
      </RowLead>
      <RowLabel>
        <CutWords text={`Cloning ${repo.name} failed`} />
      </RowLabel>
      <RowTrail>
        <span className="rvp-trail ui-text-meta">
          <Button size="sm" variant="secondary" onPress={() => act.clone(repo.name)}>
            Clone again
          </Button>
          <span className="rvp-more-room" />
        </span>
      </RowTrail>
      <RowBelow clamp={2}>
        <span className="rvp-reason" data-tone="needs">
          {why}
        </span>
      </RowBelow>
    </ListRow>
  );
}

/* ───────────────────────────── the repo lines ───────────────────────────── */

/** **A repo's line**: its name (which opens its menu) and only what is worth saying. */
function RepoLine({ repo, act }: { repo: RepoHead; act: Act }) {
  const ci =
    repo.ci === "failing"
      ? `checks fail on ${repo.branch}`
      : repo.ci === "running"
        ? `checks running on ${repo.branch}`
        : undefined;
  return (
    <span className="rvp-repo-line">
      <MenuTrigger>
        <Button size="sm" variant="quiet" icon={<FolderGit2 aria-hidden="true" />}>
          {repo.name}
        </Button>
        <RepoMenu repo={repo} act={act} />
      </MenuTrigger>
      <span className="rvp-facts">
        {!repo.clone && repo.branch !== "main" && <span className="rvp-branch">{repo.branch}</span>}
        {!repo.clone && repo.behind > 0 && <span>{repo.behind} behind</span>}
        {!repo.clone && ci && <span>{ci}</span>}
        {!repo.clone && repo.uncommitted > 0 && <span>{repo.uncommitted} uncommitted</span>}
        {repo.clone?.kind === "not-cloned" && (
          <>
            <span>not cloned here</span>
            <Button size="sm" variant="quiet-link" onPress={() => act.clone(repo.name)}>
              Clone
            </Button>
          </>
        )}
        {repo.clone?.kind === "cloning" && <span>cloning · {repo.clone.percent}%</span>}
        {repo.clone?.kind === "failed" && <span>clone failed</span>}
      </span>
    </span>
  );
}

function RepoMenu({ repo, act }: { repo: RepoHead; act: Act }) {
  return (
    <Menu aria-label={repo.name} onAction={(key) => act.did(`${String(key)}: ${repo.name}`)}>
      {repo.behind > 0 && !repo.clone && (
        <MenuItem id={`Pull ${repo.behind} commits`} textValue="Pull">
          <MenuWords said={`Pull ${repo.behind} commits`} />
        </MenuItem>
      )}
      <MenuItem id="Open its files" textValue="Open its files">
        <MenuWords said="Open its files" />
      </MenuItem>
      <MenuItem id="Copy path" textValue="Copy path">
        <MenuWords said="Copy path" />
      </MenuItem>
    </Menu>
  );
}

/* ───────────────────────────── the Removed log ───────────────────────────── */

function RemovedRow({ line, act }: { line: RemovedLine; act: Act }) {
  const Icon = line.row.state === "dormant" ? Moon : CircleCheck;
  return (
    <ListRow id={line.id} textValue={nameOf(line.row)}>
      <RowLead>
        <Icon aria-hidden="true" className="rvp-quiet-icon" />
      </RowLead>
      <RowLabel>
        <CutWords text={nameOf(line.row)} />
      </RowLabel>
      <RowTrail>
        <span className="rvp-trail ui-text-meta">
          <span className="rvp-words rvp-why">{line.why}</span>
          <Size gb={line.gb} />
          <span className="rvp-age">{line.day === "Today" ? line.at : line.day}</span>
          <span className="rvp-more">
            <IconButton
              size="sm"
              variant="ghost"
              aria-label="Restore folder"
              icon={<Undo2 />}
              onPress={() => act.restore(line)}
            />
          </span>
        </span>
      </RowTrail>
    </ListRow>
  );
}

/* ───────────────────────────── the view ───────────────────────────── */

/** Everything a row's part may do. */
interface Act {
  did: Did;
  onRow: (row: FolderRow, what: string) => void;
  tryAgain: (row: FolderRow) => void;
  restore: (line: RemovedLine) => void;
  clone: (repo: string) => void;
}

interface ViewCtx {
  data: ReposData;
  act: Act;
  /** More than one repo has folders: rows say their repo. */
  manyRepos: boolean;
}

/** The confirm lists the view can ask. Each lists what goes, what stays and why, first. */
interface Ask {
  remove: (rows: FolderRow[], chosen?: boolean) => void;
  putAway: (rows: FolderRow[]) => void;
  canGo: () => void;
  firstSweep: () => void;
  markDone: (rows: FolderRow[]) => void;
}

/** What a confirm list asks: what goes, what stays and why, and what pressing it does. */
export interface Confirm {
  title: string;
  says: string;
  verb: string;
  goes: { row: FolderRow; note: string }[];
  stays: { row: FolderRow; why: string }[];
  /** What the main answer does with what goes. */
  then: (rows: FolderRow[]) => void;
  /** Whether it gives room back: said once, in the summary. Mark done gives none. */
  frees: boolean;
}

/** The sweep's and the person's removals, as the log says them. */
const WHY = {
  removed: (r: FolderRow) =>
    branchGoes(r) ? `#${r.pr} merged · removed by you` : "removed by you · branch kept",
  away: () => "put away by you · branch kept",
  swept: (r: FolderRow) => `#${r.pr} merged · went by itself`,
  retried: (r: FolderRow) => `#${r.pr} merged · removed on the second try`,
  first: (r: FolderRow) => `#${r.pr} merged · first sweep, by you`,
};

const nowAt = () => {
  const d = new Date();
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
};

/** How long the trash rename takes in the prototype, so a removal is seen in progress. */
const REMOVING_MS = 900;

type Filter = "needs" | "finished" | "dormant" | "all" | "removed";
type FoldKey = "working" | "finished" | "dormant" | "live" | "pr" | "idle";

const EMPTY_SAID: Record<Filter, string> = {
  all: "No branch folders. Chats cut one as they start.",
  needs: "Nothing needs you.",
  finished: "No finished folders.",
  dormant: "No dormant folders.",
  removed: "Nothing removed this week.",
};

/** A line said after an act (critique change 11), with its one way back. */
interface Told {
  cause: string;
  says: string;
  undo?: RemovedLine;
}

/**
 * **The one Repos view**: its rows held here, in memory, and changed as the person acts.
 */
export function ReposView({
  data: given,
  did,
  remember = false,
  everythingFolded = false,
  onLive,
}: {
  data: ReposData;
  did: Did;
  /** Keep the folds for the workspace, in this browser. */
  remember?: boolean;
  /** Every group starts folded: the view at rest. */
  everythingFolded?: boolean;
  /** Hears the view's live state, which the Repos icon's badge is drawn from. */
  onLive?: (data: ReposData) => void;
}) {
  const [rows, setRows] = useState(given.rows);
  const [removed, setRemoved] = useState(given.removed);
  const [repos, setRepos] = useState(given.repos);
  const [sweep, setSweep] = useState<Sweep>(given.sweep);
  const [freeGb, setFreeGb] = useState(given.freeGb);
  const [largest, setLargest] = useState(false);
  const [filter, setFilter] = useState<Filter>("all");
  const [selected, setSelected] = useState<Selection>(new Set());
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const [told, setTold] = useState<Told | null>(null);
  const [folds, setFold] = useFolds(given.workspace, remember);
  const view = useRef<HTMLDivElement>(null);
  const pinned = useRef<HTMLDivElement>(null);
  // **The room the view has**: the big tiles only where there is height and width for them
  // (the Tall frame), else the strip of chips; and the pinned block's height, under which an
  // open group's name stays in sight.
  const [tiles, setTiles] = useState(false);
  useLayoutEffect(() => {
    const room = view.current?.parentElement;
    if (!room) return;
    const read = () => {
      setTiles(room.clientHeight >= 340 && room.clientWidth >= 560);
      const h = pinned.current?.offsetHeight ?? 0;
      view.current?.style.setProperty("--rvp-pinned", `${h}px`);
    };
    read();
    if (typeof ResizeObserver !== "function") return;
    const watch = new ResizeObserver(read);
    watch.observe(room);
    if (pinned.current) watch.observe(pinned.current);
    return () => watch.disconnect();
  }, []);
  const data: ReposData = { ...given, rows, removed, repos, sweep, freeGb };
  useEffect(() => {
    onLive?.({ ...given, rows, removed, repos, sweep, freeGb });
  }, [onLive, given, rows, removed, repos, sweep, freeGb]);
  const timers = useRef<number[]>([]);
  useEffect(() => () => timers.current.forEach((t) => window.clearTimeout(t)), []);
  const later = (ms: number, f: () => void) => timers.current.push(window.setTimeout(f, ms));

  /** **Removes folders**: each is drawn being removed, then goes to the log with its reason, and
   *  its room comes back to the disk. */
  const remove = (these: FolderRow[], why: (r: FolderRow) => string) => {
    if (!these.length) return;
    const ids = new Set(these.map((r) => r.id));
    setRows((was) => was.map((r) => (ids.has(r.id) ? { ...r, removing: true } : r)));
    setSelected((was) =>
      was === "all" ? new Set() : new Set([...was].filter((k) => !ids.has(String(k)))),
    );
    later(REMOVING_MS, () => {
      const lines: RemovedLine[] = these.map((r) => ({
        id: `removed:${r.id}:${Date.now()}`,
        day: "Today",
        at: nowAt(),
        gb: r.sizeGb,
        why: why(r),
        row: { ...r, removing: false, removeFailed: undefined, landedMin: r.landedMin || 1 },
      }));
      setRows((was) => was.filter((r) => !ids.has(r.id)));
      setRemoved((was) => [...lines, ...was]);
      setFreeGb((was) => was + sum(these));
      setTold(
        lines.length === 1
          ? { cause: "repos-removed", says: `“${nameOf(lines[0].row)}” removed.`, undo: lines[0] }
          : {
              cause: "repos-removed",
              says: `${folders(lines.length)} removed, ${gbSaid(sum(these))} back.`,
            },
      );
    });
    did(
      `Remove ${folders(these.length)} (renamed to the trash, then deleted): ${gbSaid(sum(these))}`,
    );
  };

  const act: Act = {
    did,
    onRow: (row, what) => {
      const name = nameOf(row);
      switch (what) {
        case "primary": {
          const primary = needsAction(row);
          did(primary?.did ?? what);
          if (row.state === "merge-waiting") {
            const merged: FolderRow = { ...row, state: "landed", landedMin: 0 };
            setRows((was) => was.map((r) => (r.id === row.id ? merged : r)));
            if (sweep === "on") later(SETTLE_MS, () => remove([merged], WHY.swept));
          } else if (row.state === "unwired")
            setRows((was) =>
              was.map((r) =>
                r.id === row.id ? { ...r, state: r.pr ? "pr-open" : "idle", lacks: undefined } : r,
              ),
            );
          return;
        }
        case "build":
          setRows((was) =>
            was.map((r) =>
              r.id === row.id
                ? { ...r, sizeGb: +(r.sizeGb - r.buildGb).toFixed(1), buildGb: 0 }
                : r,
            ),
          );
          setFreeGb((was) => was + row.buildGb);
          did(`Clear build outputs of “${name}”: ${gbSaid(row.buildGb)}`);
          return;
        case "remove":
          return ask.remove([row], true);
        case "away":
          return ask.putAway([row]);
        case "copy":
          return did(`Copy ${pathOf(row, given.workspace)}`);
        default:
          did(`${what}: ${row.branch}`);
      }
    },
    tryAgain: (row) => {
      setRows((was) => was.map((r) => (r.id === row.id ? { ...r, removeFailed: undefined } : r)));
      remove([row], WHY.retried);
    },
    restore: (line) => {
      setRemoved((was) => was.filter((l) => l.id !== line.id));
      setRows((was) => [...was, { ...line.row, restored: true, swept: undefined }]);
      setFreeGb((was) => was - line.gb);
      setTold({
        cause: "repos-restored",
        says: `“${nameOf(line.row)}” restored to ${line.row.state === "dormant" ? "Dormant" : "Finished"}. Its build outputs are not restored.`,
      });
      did(`Restore “${nameOf(line.row)}”: cut its folder again from ${line.row.branch}`);
    },
    clone: (name) => {
      setRepos((was) =>
        was.map((r) => (r.name === name ? { ...r, clone: { kind: "cloning", percent: 0 } } : r)),
      );
      did(`Clone ${name}`);
      // The row that was pressed goes: the keyboard goes to the list, not to the page.
      requestAnimationFrame(() =>
        view.current?.querySelector<HTMLElement>('[role="grid"]')?.focus(),
      );
      for (const [i, percent] of [18, 46, 73].entries())
        later(500 * (i + 1), () =>
          setRepos((was) =>
            was.map((r) => (r.name === name ? { ...r, clone: { kind: "cloning", percent } } : r)),
          ),
        );
    },
  };

  /** **The confirm lists** (#5212, D4.20): what goes (largest first, its repo, its branch),
   *  what stays and why. Every bulk act goes through one; nothing goes without it. */
  const confirmOf = (
    these: FolderRow[],
    stays: (r: FolderRow) => string | undefined,
    c: Omit<Confirm, "goes" | "stays">,
  ) => {
    const goes = these.filter((r) => stays(r) === undefined).sort(largestFirst);
    setConfirm({
      ...c,
      goes: goes.map((r) => ({
        row: r,
        note: c.frees ? (branchGoes(r) ? "branch deleted" : "branch kept") : "",
      })),
      stays: these.flatMap((r) => {
        const why = stays(r);
        return why === undefined ? [] : [{ row: r, why }];
      }),
    });
  };
  const ask: Ask = {
    remove: (these, chosen = false) =>
      confirmOf(these, (r) => removeStays(r, chosen), {
        title: "Remove finished folders?",
        says: "Each folder is removed. A merged branch is deleted; any other branch is kept.",
        verb: "Remove",
        frees: true,
        then: (g) => remove(g, WHY.removed),
      }),
    putAway: (these) =>
      confirmOf(these, putAwayStays, {
        title: "Put folders away?",
        says: "Each folder is removed and its branch is kept, so it can be cut again from the branch.",
        verb: "Put away",
        frees: true,
        then: (g) => remove(g, WHY.away),
      }),
    canGo: () =>
      confirmOf(
        rows.filter((r) => r.state === "landed" || r.state === "dormant"),
        (r) => (r.state === "dormant" ? putAwayStays(r) : removeStays(r)),
        {
          title: "Remove what can go?",
          says: "Finished folders are removed and their merged branches deleted. Dormant folders are put away: their branches are kept.",
          verb: "Remove",
          frees: true,
          then: (g) => remove(g, (r) => (r.state === "dormant" ? WHY.away() : WHY.removed(r))),
        },
      ),
    firstSweep: () =>
      confirmOf(
        rows.filter((r) => r.state === "landed"),
        (r) => removeStays(r),
        {
          title: "Remove finished folders, now and from now on?",
          says: "These finished folders are removed and their merged branches deleted. From now on a finished folder goes by itself once no chat holds it; the view's ⋯ turns that off.",
          verb: "Remove, and keep doing it",
          frees: true,
          then: (g) => {
            setSweep("on");
            remove(g, WHY.first);
          },
        },
      ),
    markDone: (these) =>
      confirmOf(
        these,
        (r) =>
          r.pr !== undefined
            ? `#${r.pr} is open: merge or close it`
            : r.state === "landed"
              ? "Already finished"
              : undefined,
        {
          title: "Mark folders done?",
          says: "They move to Finished as done, not merged: nothing is pushed or merged, and each branch is kept when its folder goes.",
          verb: "Mark done",
          frees: false,
          then: (g) => {
            const ids = new Set(g.map((r) => r.id));
            setRows((was) =>
              was.map((r) =>
                ids.has(r.id) ? { ...r, state: "landed", markedDone: true, landedMin: 1 } : r,
              ),
            );
            setSelected(new Set());
            did(`Mark ${folders(g.length)} done`);
          },
        },
      ),
  };

  /* What is drawn, in order. */
  const needs = rows.filter((r) => NEEDS_YOU.has(r.state)).sort(byUrgency);
  const failedClones = repos.filter((r) => r.clone?.kind === "failed");
  const needsN = needsCount(data);
  const byWork = largest ? largestFirst : newestFirst;
  const withChat = rows.filter((r) => r.state === "live").sort(byWork);
  const waiting = rows.filter((r) => r.state === "pr-open").sort(byWork);
  // Idle by days to dormant: the nearest first.
  const idle = rows
    .filter((r) => r.state === "idle")
    .sort(largest ? largestFirst : (a, b) => b.ageMin - a.ageMin);
  const working = withChat.length + waiting.length + idle.length;
  const finished = rows.filter((r) => r.state === "landed").sort(largestFirst);
  const dormant = rows.filter((r) => r.state === "dormant").sort(largestFirst);
  const today = removed.filter((l) => l.day === "Today");
  const earlier = removed.filter((l) => l.day !== "Today");
  const manyRepos = new Set(rows.map((r) => r.repo)).size > 1;
  const ctx: ViewCtx = { data, act, manyRepos };
  const folded = (id: FoldKey, n: number) => folds[id] ?? (everythingFolded || n > FOLDS_PAST);
  const shownIds: string[] = [];
  const rowOf = (row: FolderRow) => {
    shownIds.push(row.id);
    return <FolderRowView key={row.id} row={row} ctx={ctx} />;
  };
  /** A run of Working folded behind its line past 8 rows, remembered per workspace. */
  const run = (id: FoldKey, items: FolderRow[], says: (n: number) => string, mark: ReactNode) => {
    const isFolded = folded(id, items.length);
    if (!isFolded) shownIds.push(...items.map((r) => r.id));
    return (
      <ListRun
        key={id}
        id={id}
        items={items}
        folded={isFolded}
        onFoldedChange={(f) => setFold(id, f)}
        says={says}
        mark={mark}
      >
        {(row) => <FolderRowView key={row.id} row={row} ctx={ctx} />}
      </ListRun>
    );
  };
  /** A group whose name folds it. Finished and Dormant are counted by their chips, so their
   *  name is all they say; Working, which has no chip, says its count. */
  const group = (
    id: FoldKey,
    title: string,
    n: number,
    children: () => ReactNode,
    count?: number,
  ) => {
    const isFolded = folded(id, n);
    return (
      <ListFoldSection
        key={id}
        id={id}
        title={title}
        count={count}
        folded={isFolded}
        onFoldedChange={(f) => setFold(id, f)}
      >
        {!isFolded && children()}
      </ListFoldSection>
    );
  };

  const needsSection = (needs.length > 0 || failedClones.length > 0) && (
    <ListRowSection
      key="needs"
      id="needs"
      aria-label="Needs you"
      title={
        <span className="rvp-needs-head">
          Needs you <RoundCount count={needsN} at="inline" said={`${needsN} need you`} />
        </span>
      }
    >
      {failedClones.map((repo) => (
        <CloneFailedRow key={repo.name} repo={repo} act={act} />
      ))}
      {needs.map(rowOf)}
    </ListRowSection>
  );

  let body: ReactNode;
  if (filter === "removed")
    body = [
      ...today.map((line) => <RemovedRow key={line.id} line={line} act={act} />),
      <ListRun
        key="earlier"
        id="removed-earlier"
        items={earlier}
        says={(n) => `${n} earlier this week`}
        mark={<Undo2 aria-hidden="true" className="rvp-quiet-icon" />}
      >
        {(line) => <RemovedRow key={line.id} line={line} act={act} />}
      </ListRun>,
    ];
  else if (filter === "needs") body = needsSection;
  else if (filter === "finished") body = finished.map(rowOf);
  else if (filter === "dormant") body = dormant.map(rowOf);
  else
    body = [
      needsSection,
      working > 0 &&
        group(
          "working",
          "Working",
          working,
          () => [
            withChat.length > 0 &&
              run(
                "live",
                withChat,
                (n) => `${n} with a chat working`,
                <CircleDot aria-hidden="true" className="rvp-quiet-icon" />,
              ),
            waiting.length > 0 &&
              run(
                "pr",
                waiting,
                (n) => `${n} waiting on a pull request`,
                <GitPullRequest aria-hidden="true" className="rvp-quiet-icon" />,
              ),
            idle.length > 0 &&
              run(
                "idle",
                idle,
                (n) => `${n} idle`,
                <Pause aria-hidden="true" className="rvp-quiet-icon" />,
              ),
          ],
          working,
        ),
      finished.length > 0 &&
        group("finished", "Finished", finished.length, () => finished.map(rowOf)),
      dormant.length > 0 && group("dormant", "Dormant", dormant.length, () => dormant.map(rowOf)),
    ];

  const chosen = selected === "all" ? new Set(shownIds) : new Set([...selected].map(String));
  const chosenRows = rows.filter((r) => chosen.has(r.id));
  const filterAct: "remove" | "away" | undefined =
    filter === "finished" && removable(finished).length
      ? "remove"
      : filter === "dormant" && dormant.length
        ? "away"
        : undefined;
  const pressure = underPressure(data);

  if (repos.length === 0) return <NoRepos did={did} />;
  return (
    <div className="rvp-view" ref={view}>
      <div className="rvp-pinned" ref={pinned}>
        <div className="rvp-heads">
          {repos.map((repo) => (
            <RepoLine key={repo.name} repo={repo} act={act} />
          ))}
          <span className="rvp-spacer" />
          <span className="rvp-free" data-tone={pressure ? "needs" : undefined}>
            {pressure && <TriangleAlert aria-hidden="true" />}
            {gbSaid(freeGb)} free
          </span>
          <ViewOptions
            sweep={sweep}
            onSweep={(s) => (s === "on" ? ask.firstSweep() : setSweep(s))}
            largest={largest}
            onLargest={setLargest}
          />
        </div>
        {(rows.length > 0 || failedClones.length > 0 || removed.length > 0) && (
          <Filters
            tiles={tiles}
            filter={filter}
            onFilter={setFilter}
            needs={needsN}
            finished={finished}
            dormant={dormant}
            all={rows}
            today={today.length}
            removed={removed.length}
            ask={ask}
          />
        )}
        {!tiles && filterAct && (
          <div className="rvp-filter-bar">
            <Button
              size="sm"
              variant="secondary"
              onPress={() => (filterAct === "remove" ? ask.remove(finished) : ask.putAway(dormant))}
            >
              {filterAct === "remove" ? "Remove…" : "Put away…"}
            </Button>
          </div>
        )}
      </div>
      {told &&
        (told.undo ? (
          <Notice
            cause={told.cause}
            tone="news"
            onDismiss={() => setTold(null)}
            fixes={[
              {
                label: "Restore",
                onPress: () => {
                  if (told.undo) act.restore(told.undo);
                },
              },
            ]}
          >
            {told.says}
          </Notice>
        ) : (
          <Notice cause={told.cause} tone="news" onDismiss={() => setTold(null)}>
            {told.says}
          </Notice>
        ))}
      <Notices data={data} ask={ask} />
      <div
        className="rvp-list"
        onKeyDownCapture={(event) => {
          // **⌘A stays in its group** (D13.4): the rows drawn in the group of the row the
          // keyboard is on, never the whole view's.
          if (event.key.toLowerCase() !== "a" || !(event.metaKey || event.ctrlKey)) return;
          const row = (event.target as HTMLElement).closest('[role="row"]');
          const on = rows.find((r) => r.id === row?.getAttribute("data-key"));
          event.preventDefault();
          event.stopPropagation();
          if (!on) return;
          const group = groupOf(on.state);
          setSelected(
            new Set(
              shownIds.filter((id) => {
                const r = rows.find((x) => x.id === id);
                return r !== undefined && groupOf(r.state) === group;
              }),
            ),
          );
        }}
      >
        <List
          aria-label="Branch folders"
          size="sm"
          selectionMode="multiple"
          // **One choice for the whole view** (D13.4): a click narrows until something is
          // chosen, then chooses, in every group; Enter always narrows; Space chooses.
          selectionBehavior="toggle"
          selectedKeys={selected}
          onSelectionChange={(keys) =>
            // Only a folder is chosen: a removed line, a failed clone, a fold's line never are.
            setSelected(
              keys === "all"
                ? "all"
                : new Set([...keys].filter((k) => rows.some((r) => r.id === String(k)))),
            )
          }
          onAction={(key) => {
            const row = rows.find((r) => r.id === String(key));
            if (row) did(`Open “${nameOf(row)}” in the narrowed file list`);
          }}
          empty={<p className="rvp-none ui-text-secondary">{EMPTY_SAID[filter]}</p>}
        >
          {body}
        </List>
      </div>
      {chosenRows.length > 0 && (
        <SelectionBar
          rows={chosenRows}
          onClear={() => setSelected(new Set())}
          ask={ask}
          did={did}
          change={(f) => setRows((was) => was.map((r) => (chosen.has(r.id) ? f(r) : r)))}
          onFreed={(gb) => setFreeGb((was) => was + gb)}
        />
      )}
      {confirm && <ConfirmList confirm={confirm} onClose={() => setConfirm(null)} />}
    </div>
  );
}

/** **Folds remembered per workspace**: only what the person changed, kept in this browser. */
function useFolds(workspace: string, remember: boolean) {
  const key = `rvp-folds:${workspace}`;
  const [folds, setFolds] = useState<Record<string, boolean>>(() => {
    if (!remember) return {};
    try {
      return JSON.parse(window.localStorage.getItem(key) ?? "{}") as Record<string, boolean>;
    } catch {
      return {};
    }
  });
  const set = useCallback(
    (id: FoldKey, isFolded: boolean) =>
      setFolds((was) => {
        const now = { ...was, [id]: isFolded };
        if (remember)
          try {
            window.localStorage.setItem(key, JSON.stringify(now));
          } catch {
            // A private window keeps nothing: the folds still hold for this visit.
          }
        return now;
      }),
    [key, remember],
  );
  return [folds, set] as const;
}

/**
 * **The filters**: each number said once. In the Tall frame, the big tiles (ruling 2), each a
 * filter, the chosen one pressed and ticked, Everything the way back; Finished and Dormant show
 * their act on hover or focus, over the tile. Elsewhere, one strip of chips that wraps (to two
 * lines in the sidebar), the chosen one pressed and ticked; its act stands under it while
 * Finished or Dormant is chosen.
 */
function Filters({
  tiles,
  filter,
  onFilter,
  needs,
  finished,
  dormant,
  all,
  today,
  removed,
  ask,
}: {
  tiles: boolean;
  filter: Filter;
  onFilter: (f: Filter) => void;
  needs: number;
  finished: FolderRow[];
  dormant: FolderRow[];
  all: FolderRow[];
  today: number;
  removed: number;
  ask: Ask;
}) {
  const goes = removable(finished);
  const held = finished.length - goes.length;
  if (!tiles) {
    const chips: { id: Filter; said: ReactNode; tip?: string }[] = [
      ...(needs > 0
        ? [
            {
              id: "needs" as const,
              said: (
                <>
                  Need you <RoundCount count={needs} at="inline" said={String(needs)} />
                </>
              ),
            },
          ]
        : []),
      {
        id: "finished",
        said: (
          <>
            {goes.length} finished
            <span className="rvp-chip-more"> · {gbSaid(sum(goes))}</span>
            {held > 0 && <span className="rvp-chip-more rvp-quiet"> · {held} held</span>}
          </>
        ),
        tip: `${folders(goes.length)} can go, ${gbSaid(sum(goes))}${held ? `; ${held} held` : ""}`,
      },
      {
        id: "dormant",
        said: (
          <>
            {dormant.length} dormant
            <span className="rvp-chip-more"> · {gbSaid(sum(dormant))}</span>
          </>
        ),
        tip: `${folders(dormant.length)} dormant, ${gbSaid(sum(dormant))}`,
      },
      {
        id: "all",
        said: (
          <>
            Everything<span className="rvp-chip-more"> · {gbSaid(sum(all))}</span>
          </>
        ),
        tip: `${folders(all.length)}, ${gbSaid(sum(all))}`,
      },
      ...(removed > 0
        ? [
            {
              id: "removed" as const,
              said: (
                <>
                  {today || removed} removed
                  <span className="rvp-chip-more">{today ? " today" : ""}</span>
                </>
              ),
            },
          ]
        : []),
    ];
    return (
      <div className="rvp-chips" role="group" aria-label="Show">
        {chips.map((c) => {
          const on = filter === c.id;
          return (
            <ToggleButton
              key={c.id}
              size="sm"
              isSelected={on}
              onChange={() => onFilter(on && c.id !== "all" ? "all" : c.id)}
              tooltip={c.tip}
            >
              {on && <Check aria-hidden="true" className="rvp-check" />}
              {c.said}
            </ToggleButton>
          );
        })}
      </div>
    );
  }
  const big: {
    id: Filter;
    big: string;
    small: ReactNode;
    action?: { label: string; onPress: () => void };
  }[] = [
    ...(needs > 0 ? [{ id: "needs" as const, big: String(needs), small: "need you" }] : []),
    {
      id: "finished",
      big: String(goes.length),
      small: (
        <>
          finished · {gbSaid(sum(goes))}
          {held > 0 && <span className="rvp-quiet"> · {held} held</span>}
        </>
      ),
      action: goes.length ? { label: "Remove…", onPress: () => ask.remove(finished) } : undefined,
    },
    {
      id: "dormant",
      big: String(dormant.length),
      small: `dormant · ${gbSaid(sum(dormant))}`,
      action: dormant.length
        ? { label: "Put away…", onPress: () => ask.putAway(dormant) }
        : undefined,
    },
    { id: "all", big: "Everything", small: `${gbSaid(sum(all))} in ${all.length}` },
    ...(removed > 0
      ? [
          {
            id: "removed" as const,
            big: String(today || removed),
            small: today ? "removed today" : "removed",
          },
        ]
      : []),
  ];
  return (
    <div className="rvp-tiles" role="group" aria-label="Show">
      {big.map((t) => {
        const on = filter === t.id;
        return (
          <div key={t.id} className="rvp-tile" data-selected={on || undefined}>
            <ToggleButton
              size="lg"
              isSelected={on}
              onChange={() => onFilter(on && t.id !== "all" ? "all" : t.id)}
              className="rvp-tile-button"
            >
              {on && <Check aria-hidden="true" className="rvp-check" />}
              <span className="rvp-big" data-tone={t.id === "needs" ? "needs" : undefined}>
                {t.big}
              </span>
              <span className="rvp-small">{t.small}</span>
            </ToggleButton>
            {t.action && (
              <span className="rvp-tile-action">
                <Button size="sm" variant="secondary" onPress={t.action.onPress}>
                  {t.action.label}
                </Button>
              </span>
            )}
          </div>
        );
      })}
    </div>
  );
}

/** **The view's options**: the per-project sweep switch (#8001) and largest first. */
function ViewOptions({
  sweep,
  onSweep,
  largest,
  onLargest,
}: {
  sweep: Sweep;
  onSweep: (s: Sweep) => void;
  largest: boolean;
  onLargest: (on: boolean) => void;
}) {
  const keys = new Set<string>([
    ...(sweep === "on" ? ["sweep"] : []),
    ...(largest ? ["largest"] : []),
  ]);
  return (
    <MenuTrigger>
      <IconButton size="sm" variant="ghost" aria-label="Repos view options" icon={<Ellipsis />} />
      <Menu
        aria-label="Repos view options"
        selectionMode="multiple"
        selectedKeys={keys}
        onSelectionChange={(next) => {
          const on =
            next === "all" ? new Set(["sweep", "largest"]) : new Set([...next].map(String));
          onLargest(on.has("largest"));
          const sweepOn = on.has("sweep");
          if (sweepOn !== (sweep === "on")) onSweep(sweepOn ? "on" : "off");
        }}
      >
        <MenuItem id="sweep" textValue="Remove finished folders by themselves">
          <MenuWords
            said="Remove finished folders by themselves"
            under="This project: a merged folder no chat holds goes once it settles"
          />
        </MenuItem>
        <MenuItem id="largest" textValue="Largest first">
          <MenuWords said="Largest first" under="In Working; Finished and Dormant always are" />
        </MenuItem>
      </Menu>
    </MenuTrigger>
  );
}

/** **The standing lines**: the first sweep's one path, the sweep's off switch, and the disk's. */
function Notices({ data, ask }: { data: ReposData; ask: Ask }) {
  const goes = removable(data.rows);
  const pressure = underPressure(data);
  const waiting = data.waitingForDisk ?? [];
  return (
    <>
      {data.sweep !== "on" && goes.length > 0 && (
        <Notice
          cause={data.sweep === "first" ? "repos-first-sweep" : "repos-sweep-off"}
          tone="news"
          fixes={[{ label: "Review the list…", onPress: () => ask.firstSweep() }]}
        >
          {data.sweep === "first"
            ? "Finished folders can now go by themselves. This first time, review the list."
            : "Finished folders stay until you remove them: removing them by themselves is off for this project."}
        </Notice>
      )}
      {pressure && (
        <Notice
          cause="repos-disk-low"
          tone="trouble"
          fixes={[{ label: "Review what can go…", onPress: () => ask.canGo() }]}
        >
          Disk is low: {gbSaid(data.freeGb)} free.{" "}
          {data.idleCleared
            ? `The build outputs of ${folders(data.idleCleared.folders, "idle folder")} were cleared, ${gbSaid(data.idleCleared.gb)}. `
            : ""}
          {data.freeGb < NO_NEW_FOLDERS_GB
            ? `Below ${NO_NEW_FOLDERS_GB} GB no task folder is cut${waiting.length ? `: ${waiting.map((t) => `“${t}”`).join(" and ")} wait for room.` : "."}`
            : `Below ${NO_NEW_FOLDERS_GB} GB, new task folders wait.`}
        </Notice>
      )}
    </>
  );
}

/** **What the selection bar may do**: only acts that fit every chosen row. */
function fitsAll(rows: FolderRow[]) {
  return {
    remove: rows.every((r) => removeStays(r, true) === undefined),
    putAway: rows.every((r) => putAwayStays(r) === undefined),
    build: rows.every((r) => r.buildGb > 0),
    markDone: rows.every((r) => r.state !== "landed" && r.pr === undefined),
    whenMerged: rows.every(
      (r) => r.state !== "landed" && r.pr !== undefined && !r.goesWhenFinished,
    ),
  };
}

/**
 * **The selection bar** (#7994): one line, the chosen count, one primary act that fits every
 * chosen row, the rest that fit in its ⋯, and ✕ (or Esc) to choose none.
 */
function SelectionBar({
  rows,
  onClear,
  ask,
  did,
  change,
  onFreed,
}: {
  rows: FolderRow[];
  onClear: () => void;
  ask: Ask;
  did: Did;
  change: (f: (r: FolderRow) => FolderRow) => void;
  onFreed: (gb: number) => void;
}) {
  const fits = fitsAll(rows);
  const build = rows.reduce((a, r) => a + r.buildGb, 0);
  const acts = [
    fits.remove && { id: "remove", label: "Remove…", run: () => ask.remove(rows, true) },
    fits.putAway && { id: "away", label: "Put away…", run: () => ask.putAway(rows) },
    fits.build && {
      id: "build",
      label: `Clear build outputs · ${gbSaid(build)}`,
      run: () => {
        change((r) => ({ ...r, sizeGb: +(r.sizeGb - r.buildGb).toFixed(1), buildGb: 0 }));
        onFreed(build);
        did(`Clear build outputs of ${folders(rows.length)}: ${gbSaid(build)}`);
      },
    },
    fits.markDone && { id: "done", label: "Mark done…", run: () => ask.markDone(rows) },
    fits.whenMerged && {
      id: "when",
      label: "Remove once merged",
      run: () => {
        change((r) => ({ ...r, goesWhenFinished: true }));
        did(`Remove ${folders(rows.length)} by themselves once merged`);
      },
    },
  ].filter((a): a is { id: string; label: string; run: () => void } => Boolean(a));
  const [primary, ...rest] = acts;
  return (
    <div className="rvp-selbar" role="toolbar" aria-label="Chosen folders">
      <span className="rvp-selcount">
        {rows.length} chosen · {gbSaid(sum(rows))}
      </span>
      {primary ? (
        <Button size="sm" variant="secondary" onPress={primary.run}>
          {primary.label}
        </Button>
      ) : (
        <span className="ui-text-meta">No act fits them all</span>
      )}
      {rest.length > 0 && (
        <MenuTrigger>
          <IconButton
            size="sm"
            variant="ghost"
            aria-label="More for the chosen folders"
            icon={<Ellipsis />}
          />
          <Menu
            aria-label="Chosen folders"
            onAction={(key) => rest.find((a) => a.id === key)?.run()}
          >
            {rest.map((a) => (
              <MenuItem key={a.id} id={a.id} textValue={a.label}>
                <MenuWords said={a.label} />
              </MenuItem>
            ))}
          </Menu>
        </MenuTrigger>
      )}
      <IconButton
        size="sm"
        variant="ghost"
        aria-label="Choose none"
        tooltip="Esc"
        icon={<X />}
        onPress={onClear}
      />
    </div>
  );
}

/** Lines of a confirm list drawn before "N more" says the rest follow. */
const CONFIRM_SHOWN = 7;

/**
 * **The confirm list** (#5212): what goes (largest first, with its repo and its branch), what
 * stays and why; one total, in the summary. Each list is a stop of its own, which the keyboard
 * scrolls.
 */
export function ConfirmList({ confirm, onClose }: { confirm: Confirm; onClose: () => void }) {
  const { goes, stays } = confirm;
  const gb = sum(goes.map((g) => g.row));
  return (
    <Dialog
      title={confirm.title}
      description={confirm.says}
      onClose={onClose}
      summary={[
        confirm.frees
          ? `${folders(goes.length)} go, ${gbSaid(gb)} back`
          : `${folders(goes.length)}`,
        stays.length ? `${stays.length} stay` : "",
      ]
        .filter(Boolean)
        .join(" · ")}
      main={{
        children: confirm.verb,
        isDisabled: goes.length === 0,
        onPress: () => {
          confirm.then(goes.map((g) => g.row));
          onClose();
        },
      }}
    >
      <div className="rvp-confirm">
        <h3 className="ui-text-label">Goes</h3>
        <ul className="rvp-confirm-list" tabIndex={0} aria-label="Goes">
          {goes.map(({ row, note }) => (
            <li key={row.id}>
              <span className="rvp-confirm-name">{nameOf(row)}</span>
              <span className="ui-text-meta">
                {row.repo}
                {note ? ` · ${note}` : ""}
              </span>
              <span className="ui-text-meta rvp-num">{gbSaid(row.sizeGb)}</span>
            </li>
          ))}
        </ul>
        {goes.length > CONFIRM_SHOWN && (
          <p className="ui-text-meta rvp-more-below">
            {goes.length - CONFIRM_SHOWN} more: scroll the list
          </p>
        )}
        {stays.length > 0 && (
          <>
            <h3 className="ui-text-label">Stays</h3>
            <ul className="rvp-confirm-list" tabIndex={0} aria-label="Stays">
              {stays.map(({ row, why }) => (
                <li key={row.id}>
                  <span className="rvp-confirm-name">{nameOf(row)}</span>
                  <span className="ui-text-meta">{why}</span>
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
    </Dialog>
  );
}

function NoRepos({ did }: { did: Did }) {
  return (
    <div className="rvp-view">
      <EmptyState
        variant="panel"
        mark={FolderGit2}
        headline="No repos in this workspace"
        body="Add a repo and its branch folders are listed here."
        action={
          <Button size="sm" onPress={() => did("Open Add a repo")}>
            Add a repo…
          </Button>
        }
      />
    </div>
  );
}

/* ─────────────────────────── the icon, the frame and the bar ─────────────────────────── */

/**
 * **The Repos icon**, drawn from the view's live state: its badge the needs-you count, in the one
 * needs-you colour the view's Needs you count shares; under disk pressure a small mark of its
 * own shape at the icon's corner, never colour alone.
 */
export function ReposIcon({ data, selected = true }: { data: ReposData; selected?: boolean }) {
  const needs = needsCount(data);
  const pressure = underPressure(data);
  const badge = useId();
  const said = [
    needs ? `${needs} ${needs === 1 ? "thing needs" : "things need"} you` : "",
    pressure ? `disk is low, ${gbSaid(data.freeGb)} free` : "",
  ]
    .filter(Boolean)
    .join(", ");
  return (
    <ActivityItem
      variant="bar"
      selected={selected}
      aria-label="Repos"
      aria-pressed={selected}
      aria-describedby={said ? badge : undefined}
      tip={said ? `Repos: ${said}` : "Repos and their branch folders"}
      icon={
        <span className="rvp-repos-icon">
          <FolderGit2 />
          {pressure && <span className="rvp-pressure-mark" aria-hidden="true" />}
        </span>
      }
      count={
        said ? (
          <span id={badge} aria-hidden="true">
            {needs > 0 ? (
              <ActivityCount count={needs} said={said} tone="needs-you" />
            ) : (
              <span className="sr-only">{said}</span>
            )}
          </span>
        ) : undefined
      }
    />
  );
}

function LeftBar({ data }: { data: ReposData }) {
  return (
    <ActivityBarFrame
      variant="bar"
      data-side="left"
      top={
        <ActivityGroup role="toolbar" aria-label="Views" aria-orientation="vertical">
          {[
            { n: "Chats", I: MessagesSquare },
            { n: "Explorer", I: FolderTree },
            { n: "Search", I: Search },
          ].map(({ n, I }) => (
            <ActivityItem key={n} variant="bar" selected={false} aria-label={n} icon={<I />} />
          ))}
        </ActivityGroup>
      }
      bottom={
        <ActivityGroup role="toolbar" aria-label="Bottom panel" aria-orientation="vertical">
          <ReposIcon data={data} />
        </ActivityGroup>
      }
    />
  );
}

/** The log of what would reach git or a chat. */
function useDid() {
  const [log, setLog] = useState<string[]>([]);
  const did = useCallback<Did>((what) => {
    console.info(`[repos-view prototype] would: ${what}`);
    setLog((was) => [what, ...was].slice(0, 4));
  }, []);
  return { log, did };
}

export const FRAMES = {
  panel: { name: "Panel, left half (default 30%)", inline: 760, block: 260 },
  tall: { name: "Panel raised to 55%", inline: 760, block: 470 },
  sidebar: { name: "Moved to the left sidebar", inline: 300, block: 720 },
} as const;
export type FrameKey = keyof typeof FRAMES;

/** **The prototype**: the frame, the view, the log and the floating bar of frames. */
export function ReposViewPrototype({
  data,
  frame: initialFrame = "panel",
  remember = false,
  everythingFolded = false,
}: {
  data: ReposData;
  frame?: FrameKey;
  remember?: boolean;
  everythingFolded?: boolean;
}) {
  const [frame, setFrame] = useState<FrameKey>(initialFrame);
  const [live, setLive] = useState(data);
  const { log, did } = useDid();
  const size = FRAMES[frame];
  return (
    <div className="rvp-stage">
      <div className="rvp-window">
        <LeftBar data={live} />
        <div style={{ inlineSize: size.inline, blockSize: size.block }} className="rvp-frame">
          <Panel variant={frame === "sidebar" ? "side" : "bottom"}>
            <div className="rvp-scroll" role="region" aria-label="Repos" tabIndex={-1}>
              <ReposView
                key={frame}
                data={data}
                did={did}
                remember={remember}
                everythingFolded={everythingFolded}
                onLive={setLive}
              />
            </div>
          </Panel>
        </div>
      </div>
      <div className="rvp-log ui-text-meta" data-testid="rvp-log">
        {log.length ? (
          log.map((l, i) => <div key={i}>Would: {l}</div>)
        ) : (
          <div>What would reach git or a chat is said here; the rest happens in memory.</div>
        )}
      </div>
      <div className="rvp-switcher" role="group" aria-label="Prototype frame">
        <span className="rvp-switcher-label">C (Triage)</span>
        <span className="rvp-switcher-sep" />
        {(Object.keys(FRAMES) as FrameKey[]).map((k) => (
          <ToggleButton
            key={k}
            size="sm"
            variant="ghost"
            isSelected={frame === k}
            onChange={() => setFrame(k)}
            tooltip={FRAMES[k].name}
          >
            {k === "panel" ? "Panel" : k === "tall" ? "Tall" : "Sidebar"}
          </ToggleButton>
        ))}
      </div>
    </div>
  );
}
