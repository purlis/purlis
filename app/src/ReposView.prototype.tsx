// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * PROTOTYPE (#7997, map #7990; never merged). **The one Repos view, round 2**: variant A, the
 * grouped list, built on the Fable critique's 21 changes and the rulings on its three open
 * questions. Drawn in a frame the size of the Panel's left half, beside the left activity bar's
 * Repos icon and its needs-you badge. Built from `app/src/ui` and the theme's tokens only.
 *
 * - **One list, one keyboard model**: one grid whose sections are its groups. The arrows cross
 *   groups; → and ← fold a group; a group's smart action is on its name's row, which → reaches.
 * - **Needs you once, at the top**, for the whole workspace: each row its repo, its reason in
 *   words and its one action. A failed clone is one of them. Then each repo: its own row, and its
 *   groups (Chats working, Waiting on a pull request, Idle, Finished, Dormant).
 * - **Works, in memory**: Files-style choosing (⌘/⇧-click, Space, ⌘A) and the selection bar,
 *   the confirm list before Clear and Put away, Restore in the Removed log, the first sweep's
 *   question, the failed removal's Try again, Merge. What would reach git or a chat is a stub that
 *   says what it would do, in the log under the frame.
 *
 * The floating bar switches the one sub-choice still open: the needs-you reason **under** the
 * row's name (A1) or **beside** it on one line (A2).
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
  ChevronLeft,
  ChevronRight,
  CircleCheck,
  CircleX,
  Ellipsis,
  FolderGit2,
  FolderTree,
  LoaderCircle,
  MessagesSquare,
  Moon,
  RotateCcw,
  Search,
  TriangleAlert,
  Undo2,
  X,
} from "lucide-react";
import type { Selection } from "./ui/list/List";
import { Button, IconButton, ToggleButton } from "./ui/button/Button";
import {
  ActivityBarFrame,
  ActivityCount,
  ActivityGroup,
  ActivityItem,
} from "./ui/activity/ActivityItem";
import { Panel } from "./ui/panel/Panel";
import { List, ListRow } from "./ui/list/List";
import { ListFoldSection, ListRun } from "./ui/list/Fold";
import { RowBelow, RowLabel, RowLead, RowTrail } from "./ui/list/Row";
import { Menu, MenuItem, MenuSeparator, MenuTrigger, MenuWords } from "./ui/menu/Menu";
import { RoundCount } from "./ui/badge/Badge";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { Dialog } from "./ui/dialog/Dialog";
import { Notice } from "./Notice";
import {
  BIG_GB,
  FOLDS_PAST,
  NEEDS_YOU,
  NO_NEW_FOLDERS_GB,
  REPO_GROUPS,
  STATES,
  ageSaid,
  byUrgency,
  canGo,
  clearable,
  daysOf,
  DORMANT_AFTER_DAYS,
  gbSaid,
  groupOf,
  largestFirst,
  nameOf,
  needsAction,
  needsCount,
  newestFirst,
  pathOf,
  stateSaid,
  stillHere,
  sum,
  underPressure,
  type Did,
  type FolderRow,
  type RemovedLine,
  type RepoGroup,
  type RepoHead,
  type ReposData,
  type Sweep,
} from "./ReposView.prototype.model";

/* ───────────────────────────── names, cut at a word ───────────────────────────── */

/**
 * **A name cut only between words** (critique bugs 1–3): drawn whole while it fits; else as
 * many whole words as fit, then "…". Its suffix (a pull request's number) stays whole after it.
 * A reader hears it whole. The old `MiddleName` split the words into two flex items, and the
 * space at the split was dropped by the layout: "records" and "meet" ran together.
 */
export function CutWords({ text, suffix }: { text: string; suffix?: ReactNode }) {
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
      if (fits(text)) return setShown(text);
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
  }, [text]);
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

/** **A row's one status mark**: its word is its name; its reason is the row's tooltip, which
 *  the pointer and the keyboard both reach, and which no second tooltip stands beside. */
function Mark({ row }: { row: FolderRow }) {
  if (row.removeFailed)
    return (
      <span className="rvp-mark" data-tone="needs" role="img" aria-label="Could not remove">
        <TriangleAlert aria-hidden="true" />
      </span>
    );
  if (row.removing)
    return (
      <span className="rvp-mark" role="img" aria-label="Removing">
        <LoaderCircle aria-hidden="true" />
      </span>
    );
  const { icon: Icon, tone, word } = STATES[row.state];
  return (
    <span className="rvp-mark" data-tone={tone} role="img" aria-label={word}>
      <Icon aria-hidden="true" />
    </span>
  );
}

/** **The row's tooltip**: the reason first, then the facts a row has no room for. */
function rowTip(row: FolderRow) {
  const facts = [
    `↑${row.ahead} ↓${row.behind} on main`,
    row.dirty ? `${row.dirty} uncommitted` : "",
    row.buildGb > 0
      ? `${gbSaid(row.sizeGb)}, ${gbSaid(row.buildGb)} of it build outputs`
      : gbSaid(row.sizeGb),
    row.goesWhenFinished ? "goes by itself once it lands" : "",
  ].filter(Boolean);
  return (
    <span className="rvp-tip">
      <span>
        <strong>{row.removeFailed ? "Could not remove" : STATES[row.state].word}.</strong>{" "}
        {stateSaid(row)}
      </span>
      <span>{facts.join(" · ")}</span>
      <code>{row.branch}</code>
    </span>
  );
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
      <MenuItem id="chat" textValue="Start a chat in it">
        <MenuWords said="Start a chat in it" />
      </MenuItem>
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
      {row.state === "landed" ? (
        <MenuItem id="clear" textValue="Clear the folder">
          <MenuWords said="Clear the folder" under="Its landed branch is deleted" />
        </MenuItem>
      ) : (
        <MenuItem id="away" textValue="Put the folder away">
          <MenuWords said="Put the folder away" under="Keeps the branch" />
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

/** What an idle or dormant row says at its end in place of its age: how far it has fallen. */
function whenSaid(row: FolderRow) {
  if (row.state === "idle") {
    const left = DORMANT_AFTER_DAYS - daysOf(row.ageMin);
    return left <= 1 ? "dormant tomorrow" : `dormant in ${left}d`;
  }
  return ageSaid(row.landedMin ?? row.ageMin);
}

/** **A folder's row**: one line, or two where it needs the person and says why under it. */
function FolderRowView({ row, ctx, tipOff }: { row: FolderRow; ctx: ViewCtx; tipOff: boolean }) {
  const { act, data, layout } = ctx;
  const needs = NEEDS_YOU.has(row.state);
  const primary = needsAction(row);
  const here = stillHere(row, data.sweep);
  const reason = needs ? STATES[row.state].word : row.removeFailed ? row.removeFailed : undefined;
  const behindShown = (row.state === "idle" || row.state === "dormant") && row.behind > 0;
  return (
    <ListRow
      id={row.id}
      textValue={nameOf(row)}
      tip={tipOff ? undefined : rowTip(row)}
      menu={() => <FolderMenu row={row} act={act} />}
      data-needs={needs || undefined}
    >
      <RowLead>
        <Mark row={row} />
      </RowLead>
      <RowLabel className="rvp-label">
        <CutWords
          text={nameOf(row)}
          suffix={
            row.pr !== undefined ? <span className="ui-text-meta">#{row.pr}</span> : undefined
          }
        />
        {needs && layout === "beside" && <span className="rvp-beside">{stateSaid(row)}</span>}
      </RowLabel>
      <RowTrail>
        <span className="rvp-trail ui-text-meta">
          {needs && data.repos.length > 1 && <span className="rvp-repo-tag">{row.repo}</span>}
          {!needs && (here ?? row.holder) && (
            <span className="rvp-holder" data-tone={row.removeFailed ? "needs" : undefined}>
              {here ?? row.holder}
            </span>
          )}
          {behindShown && <span className="rvp-behind">↓{row.behind}</span>}
          {primary && (
            <Button size="sm" variant="secondary" onPress={() => act.onRow(row, "primary")}>
              {primary.label}
            </Button>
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
          <Size gb={row.sizeGb} />
          <span className="rvp-age">{needs ? ageSaid(row.ageMin) : whenSaid(row)}</span>
          <More label={`More for ${nameOf(row)}`}>
            <FolderMenu row={row} act={act} />
          </More>
        </span>
      </RowTrail>
      {reason && (layout === "under" || !needs) && (
        <RowBelow clamp={1} className="rvp-reason">
          {needs ? stateSaid(row) : `Could not remove: ${reason}`}
        </RowBelow>
      )}
    </ListRow>
  );
}

/* ───────────────────────────── a repo's own row ───────────────────────────── */

const CI_SAID = {
  failing: { icon: CircleX, said: "checks fail on main" },
  running: { icon: LoaderCircle, said: "checks running" },
} as const;

/** **A repo's own row**: its name and only what is worth saying, its disk, and its menu. */
function RepoRow({ repo, rows, ctx }: { repo: RepoHead; rows: FolderRow[]; ctx: ViewCtx }) {
  const { act } = ctx;
  const goes = sum(canGo(rows));
  const ci = repo.ci === "failing" || repo.ci === "running" ? CI_SAID[repo.ci] : undefined;
  const tip = [
    repo.branch !== "main" ? `On ${repo.branch}` : "On main",
    `↑${repo.ahead} ↓${repo.behind}`,
    repo.ci === "passing" ? "checks pass" : repo.ci === "none" ? "no checks" : "",
    `${repo.uncommitted} uncommitted`,
  ]
    .filter(Boolean)
    .join(" · ");
  return (
    <ListRow
      id={`repo:${repo.name}`}
      textValue={repo.name}
      isDisabled
      tip={repo.clone ? undefined : tip}
      data-repo=""
      menu={() => <RepoMenu repo={repo} act={act} />}
    >
      <RowLead>
        <FolderGit2 aria-hidden="true" />
      </RowLead>
      <RowLabel className="rvp-label">
        <span className="rvp-repo-words">
          <span className="ui-text-strong">{repo.name}</span>
          {!repo.clone && (
            <span className="rvp-facts ui-text-meta">
              {repo.branch !== "main" && <span className="rvp-branch">{repo.branch}</span>}
              {repo.behind > 0 && <span>{repo.behind} behind</span>}
              {repo.ahead > 0 && repo.branch !== "main" && <span>{repo.ahead} ahead</span>}
              {ci && (
                <span className="rvp-ci">
                  <ci.icon aria-hidden="true" />
                  {ci.said}
                </span>
              )}
              {repo.uncommitted > 0 && <span>{repo.uncommitted} uncommitted</span>}
            </span>
          )}
        </span>
      </RowLabel>
      <RowTrail>
        <span className="rvp-trail ui-text-meta">
          {repo.clone?.kind === "not-cloned" && (
            <>
              <span>Not cloned on this machine</span>
              <Button size="sm" variant="secondary" onPress={() => act.clone(repo.name)}>
                Clone
              </Button>
            </>
          )}
          {repo.clone?.kind === "cloning" && (
            <span className="rvp-ci">
              <LoaderCircle aria-hidden="true" />
              Cloning · {repo.clone.percent}%
            </span>
          )}
          {repo.clone?.kind === "failed" && <span>Clone failed, in Needs you</span>}
          {!repo.clone &&
            (rows.length ? (
              <span>
                {gbSaid(sum(rows))}
                {goes > 0 ? ` · ${gbSaid(goes)} can go` : ""}
              </span>
            ) : (
              <span>No branch folders yet</span>
            ))}
          <More label={`More for ${repo.name}`}>
            <RepoMenu repo={repo} act={act} />
          </More>
        </span>
      </RowTrail>
    </ListRow>
  );
}

function RepoMenu({ repo, act }: { repo: RepoHead; act: Act }) {
  return (
    <Menu aria-label={repo.name} onAction={(key) => act.did(`${String(key)}: ${repo.name}`)}>
      {repo.behind > 0 && (
        <MenuItem id={`Pull ${repo.behind} commits`} textValue="Pull">
          <MenuWords said={`Pull ${repo.behind} commits`} />
        </MenuItem>
      )}
      {repo.uncommitted > 0 && (
        <MenuItem id={`Commit ${repo.uncommitted} files`} textValue="Commit">
          <MenuWords said={`Commit ${repo.uncommitted} files…`} />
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

/** **A failed clone, in Needs you** (ruling 2): it counts on the badge. */
function CloneFailedRow({ repo, ctx }: { repo: RepoHead; ctx: ViewCtx }) {
  const why = repo.clone?.kind === "failed" ? repo.clone.why : "";
  return (
    <ListRow id={`clone:${repo.name}`} textValue={`Cloning ${repo.name} failed`} isDisabled>
      <RowLead>
        <span className="rvp-mark" data-tone="needs" role="img" aria-label="Clone failed">
          <CircleX aria-hidden="true" />
        </span>
      </RowLead>
      <RowLabel className="rvp-label">
        <CutWords text={`Cloning ${repo.name} failed`} />
        {ctx.layout === "beside" && <span className="rvp-beside">{why}</span>}
      </RowLabel>
      <RowTrail>
        <span className="rvp-trail ui-text-meta">
          <Button size="sm" variant="secondary" onPress={() => ctx.act.clone(repo.name)}>
            Clone again
          </Button>
          <span className="rvp-more-room" />
        </span>
      </RowTrail>
      {ctx.layout === "under" && (
        <RowBelow clamp={1} className="rvp-reason">
          {why}
        </RowBelow>
      )}
    </ListRow>
  );
}

/* ───────────────────────────── the Removed log ───────────────────────────── */

function RemovedRow({ line, act }: { line: RemovedLine; act: Act }) {
  const Icon = line.row.state === "dormant" ? Moon : CircleCheck;
  return (
    <ListRow id={line.id} textValue={nameOf(line.row)} isDisabled tip={line.row.branch}>
      <RowLead>
        <Icon aria-hidden="true" className="rvp-quiet-icon" />
      </RowLead>
      <RowLabel className="rvp-label">
        <CutWords text={nameOf(line.row)} />
      </RowLabel>
      <RowTrail>
        <span className="rvp-trail ui-text-meta">
          <span className="rvp-holder">{line.why}</span>
          <Size gb={line.gb} />
          <span className="rvp-age">{line.day === "Today" ? line.at : line.day}</span>
          <span className="rvp-more">
            <IconButton
              size="sm"
              variant="ghost"
              aria-label={`Restore folder: ${nameOf(line.row)}`}
              tooltip="Restore folder"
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

export type ReasonLayout = "under" | "beside";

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
  layout: ReasonLayout;
}

type FoldKey = "needs" | "removed" | `${string}:${RepoGroup}`;

/** A group's fold as it starts, before the person folds it (critique item 2, the brief's rule). */
function startsFolded(group: RepoGroup, rows: FolderRow[]) {
  if (group === "finished") return !rows.some((r) => r.removeFailed);
  if (group === "dormant") return true;
  return rows.length > FOLDS_PAST;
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
    (id: FoldKey, folded: boolean) =>
      setFolds((was) => {
        const now = { ...was, [id]: folded };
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

/** What a confirm list asks: what goes, what stays and why, and what pressing it does. */
interface Confirm {
  title: string;
  says: string;
  verb: string;
  goes: FolderRow[];
  stays: { row: FolderRow; why: string }[];
  then: (rows: FolderRow[]) => void;
}

/** The sweep's and the person's removals, as the log says them. */
const WHY = {
  cleared: (r: FolderRow) => (r.pr ? `#${r.pr} merged · cleared by you` : "cleared by you"),
  away: () => "put away by you · branch kept",
  merged: (r: FolderRow) => `#${r.pr} merged by you · swept`,
  retried: (r: FolderRow) => `#${r.pr} merged · removed on the second try`,
};

const nowAt = () => {
  const d = new Date();
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
};

/** How long the trash rename takes in the prototype, so a removal is seen in progress. */
const REMOVING_MS = 900;

/**
 * **The one Repos view**: its rows held here, in memory, and changed as the person acts.
 */
export function ReposView({
  data: given,
  layout,
  did,
  remember = false,
  everythingFolded = false,
}: {
  data: ReposData;
  layout: ReasonLayout;
  did: Did;
  /** Keep the folds for the workspace, in this browser. */
  remember?: boolean;
  /** Every group starts folded, Needs you too: the view at rest. */
  everythingFolded?: boolean;
}) {
  const [rows, setRows] = useState(given.rows);
  const [removed, setRemoved] = useState(given.removed);
  const [repos, setRepos] = useState(given.repos);
  const [sweep, setSweep] = useState<Sweep>(given.sweep);
  const [largest, setLargest] = useState(false);
  const [selected, setSelected] = useState<Selection>(new Set());
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const [hovered, setHovered] = useState<string | null>(null);
  const [folds, setFold] = useFolds(given.workspace, remember);
  const data: ReposData = { ...given, rows, removed, repos, sweep };
  const timers = useRef<number[]>([]);
  useEffect(() => () => timers.current.forEach((t) => window.clearTimeout(t)), []);
  const later = (ms: number, f: () => void) => timers.current.push(window.setTimeout(f, ms));

  /** **Removes folders**: each is drawn removing, then goes to the log with its reason. */
  const remove = (these: FolderRow[], why: (r: FolderRow) => string) => {
    const ids = new Set(these.map((r) => r.id));
    setRows((was) => was.map((r) => (ids.has(r.id) ? { ...r, removing: true } : r)));
    setSelected((was) =>
      was === "all" ? new Set() : new Set([...was].filter((k) => !ids.has(String(k)))),
    );
    later(REMOVING_MS, () => {
      setRows((was) => was.filter((r) => !ids.has(r.id)));
      setRemoved((was) => [
        ...these.map((r) => ({
          id: `removed:${r.id}:${Date.now()}`,
          day: "Today",
          at: nowAt(),
          gb: r.sizeGb,
          why: why(r),
          row: { ...r, removing: false, removeFailed: undefined },
        })),
        ...was,
      ]);
    });
    did(
      `Remove ${these.length} folders (renamed to the trash, then deleted): ${gbSaid(sum(these))}`,
    );
  };

  const act: Act = {
    did,
    onRow: (row, what) => {
      const name = nameOf(row);
      switch (what) {
        case "primary": {
          const primary = needsAction(row);
          if (row.state === "merge-waiting") {
            setRows((was) =>
              was.map((r) => (r.id === row.id ? { ...r, state: "landed", landedMin: 0 } : r)),
            );
            did(primary?.did ?? "Merge");
            if (sweep === "on")
              later(REMOVING_MS, () => remove([{ ...row, state: "landed" }], WHY.merged));
          } else if (row.state === "unwired") {
            setRows((was) =>
              was.map((r) =>
                r.id === row.id ? { ...r, state: r.pr ? "pr-open" : "idle", lacks: undefined } : r,
              ),
            );
            did(primary?.did ?? "Wire again");
          } else did(primary?.did ?? what);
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
          did(`Clear build outputs of “${name}”: ${gbSaid(row.buildGb)}`);
          return;
        case "clear":
          return ask.clear([row]);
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
      did(`Restore “${nameOf(line.row)}”: cut its folder again from ${line.row.branch}`);
    },
    clone: (name) => {
      setRepos((was) =>
        was.map((r) => (r.name === name ? { ...r, clone: { kind: "cloning", percent: 0 } } : r)),
      );
      did(`Clone ${name}`);
      for (const [i, percent] of [18, 46, 73].entries())
        later(500 * (i + 1), () =>
          setRepos((was) =>
            was.map((r) => (r.name === name ? { ...r, clone: { kind: "cloning", percent } } : r)),
          ),
        );
    },
  };

  /** The confirm lists (#5212): what goes, what stays and why. */
  const ask = {
    clear: (these: FolderRow[]) => {
      const goes = clearable(these);
      setConfirm({
        title: `Clear ${goes.length} finished ${goes.length === 1 ? "folder" : "folders"}?`,
        says: "Each folder is removed. A branch that landed is deleted; one that did not is kept.",
        verb: `Clear · ${gbSaid(sum(goes))}`,
        goes,
        stays: these
          .filter((r) => !goes.includes(r))
          .map((r) => ({ row: r, why: r.heldBy ? `“${r.heldBy}” holds it` : "Being removed" })),
        then: (g) => remove(g, WHY.cleared),
      });
    },
    putAway: (these: FolderRow[]) => {
      const goes = these.filter((r) => r.state !== "live" && !r.removing);
      setConfirm({
        title: `Put away ${goes.length} ${goes.length === 1 ? "folder" : "folders"}?`,
        says: "Each folder is removed and its branch is kept, so it can be cut again from the branch.",
        verb: `Put away · ${gbSaid(sum(goes))}`,
        goes,
        stays: these
          .filter((r) => !goes.includes(r))
          .map((r) => ({ row: r, why: r.removing ? "Being removed" : "A chat is working in it" })),
        then: (g) => remove(g, WHY.away),
      });
    },
    canGo: () => {
      const goes = canGo(rows);
      setConfirm({
        title: `Clear ${goes.length} folders that can go?`,
        says: "Finished folders are removed and their landed branches deleted. Dormant folders are put away: their branches are kept.",
        verb: `Clear · ${gbSaid(sum(goes))}`,
        goes,
        stays: rows
          .filter((r) => r.state === "landed" && r.heldBy)
          .map((r) => ({ row: r, why: `“${r.heldBy}” holds it` })),
        then: (g) => remove(g, (r) => (r.state === "dormant" ? WHY.away() : WHY.cleared(r))),
      });
    },
  };

  /* What is drawn, in order. */
  const needs = rows.filter((r) => NEEDS_YOU.has(r.state)).sort(byUrgency);
  const failedClones = repos.filter((r) => r.clone?.kind === "failed");
  const needsN = needsCount(data);
  const isFolded = (id: FoldKey, starts: boolean) => folds[id] ?? (everythingFolded || starts);
  const shownIds: string[] = [];
  const order = (g: RepoGroup) =>
    g === "finished" || g === "dormant" || largest ? largestFirst : newestFirst;
  const tipOff = (id: string) => hovered !== null && hovered !== id;
  const ctx: ViewCtx = { data, act, layout };

  const today = removed.filter((l) => l.day === "Today");
  const earlier = removed.filter((l) => l.day !== "Today");
  const removedFolded = isFolded("removed", true);

  const sections: ReactNode[] = [];
  if (needs.length || failedClones.length)
    sections.push(
      <ListFoldSection
        key="needs"
        id="needs"
        title="Needs you"
        folded={isFolded("needs", false)}
        onFoldedChange={(f) => setFold("needs", f)}
        end={<RoundCount count={needsN} at="inline" said={`${needsN} need you`} />}
      >
        {failedClones.map((repo) => (
          <CloneFailedRow key={repo.name} repo={repo} ctx={ctx} />
        ))}
        {needs.map((row) => {
          shownIds.push(row.id);
          return <FolderRowView key={row.id} row={row} ctx={ctx} tipOff={tipOff(row.id)} />;
        })}
      </ListFoldSection>,
    );
  for (const repo of repos) {
    const own = rows.filter((r) => r.repo === repo.name);
    sections.push(<RepoRow key={`repo:${repo.name}`} repo={repo} rows={own} ctx={ctx} />);
    for (const { id: group, title } of REPO_GROUPS) {
      const these = own.filter((r) => groupOf(r.state) === group).sort(order(group));
      if (!these.length) continue;
      const key: FoldKey = `${repo.name}:${group}`;
      const folded = isFolded(key, startsFolded(group, these));
      if (!folded) shownIds.push(...these.map((r) => r.id));
      sections.push(
        <ListFoldSection
          key={key}
          id={key}
          title={title}
          count={these.length}
          folded={folded}
          onFoldedChange={(f) => setFold(key, f)}
          end={groupAction(group, these, ask)}
        >
          {these.map((row) => (
            <FolderRowView key={row.id} row={row} ctx={ctx} tipOff={tipOff(row.id)} />
          ))}
        </ListFoldSection>,
      );
    }
  }
  if (removed.length)
    sections.push(
      <ListFoldSection
        key="removed"
        id="removed"
        title="Removed today"
        count={today.length}
        folded={removedFolded}
        onFoldedChange={(f) => setFold("removed", f)}
      >
        {today.map((line) => (
          <RemovedRow key={line.id} line={line} act={act} />
        ))}
        <ListRun
          id="removed-earlier"
          items={earlier}
          says={(n) => `${n} earlier this week`}
          mark={<Undo2 aria-hidden="true" className="rvp-quiet-icon" />}
        >
          {(line) => <RemovedRow key={line.id} line={line} act={act} />}
        </ListRun>
      </ListFoldSection>,
    );

  const chosen = selected === "all" ? new Set(shownIds) : new Set([...selected].map(String));
  const chosenRows = rows.filter((r) => chosen.has(r.id));

  const openRemoved = () => {
    setFold("removed", false);
    requestAnimationFrame(() => {
      const row = document.querySelector<HTMLElement>('[data-fold="removed:fold"]');
      row?.scrollIntoView({ block: "start" });
      row?.focus();
    });
  };

  if (repos.length === 0) return <NoRepos did={did} />;
  return (
    <div className="rvp-view">
      <Totals
        data={data}
        largest={largest}
        onLargest={setLargest}
        onSweep={setSweep}
        onRemoved={removed.length ? openRemoved : undefined}
        today={today.length}
      />
      <Notices data={data} ask={ask} remove={remove} onSweep={setSweep} />
      <div
        className="rvp-list"
        onPointerOver={(event) => {
          const row = (event.target as HTMLElement).closest<HTMLElement>('[role="row"]');
          const key = row?.getAttribute("data-key") ?? null;
          if (key !== hovered) setHovered(key);
        }}
        onPointerLeave={() => setHovered(null)}
      >
        <List
          aria-label="Repos and their branch folders"
          size="sm"
          selectionMode="multiple"
          selectionBehavior="replace"
          selectedKeys={selected}
          onSelectionChange={setSelected}
          onAction={(key) => {
            const row = rows.find((r) => r.id === String(key));
            if (row) did(`Open “${nameOf(row)}” in the narrowed file list`);
            else did(`Open ${String(key).replace(/^repo:/, "")}'s files`);
          }}
          empty={<p className="rvp-none ui-text-secondary">No branch folders.</p>}
        >
          {sections}
        </List>
      </div>
      {/* One chosen is just the row the person is on, as in Files: the bar is for many. */}
      {chosenRows.length > 1 && (
        <SelectionBar
          rows={chosenRows}
          onClear={() => setSelected(new Set())}
          ask={ask}
          did={did}
          change={(f) => setRows((was) => was.map((r) => (chosen.has(r.id) ? f(r) : r)))}
        />
      )}
      {confirm && <ConfirmList confirm={confirm} onClose={() => setConfirm(null)} />}
    </div>
  );
}

/** **A group's smart action**, on its name's row; the header says the count, the button the GB. */
function groupAction(
  group: RepoGroup,
  rows: FolderRow[],
  ask: { clear: (r: FolderRow[]) => void; putAway: (r: FolderRow[]) => void },
) {
  if (group === "finished") {
    const goes = clearable(rows);
    if (!goes.length) return undefined;
    return (
      <Button size="sm" variant="ghost" onPress={() => ask.clear(rows)}>
        Clear {gbSaid(sum(goes))}
      </Button>
    );
  }
  if (group === "dormant")
    return (
      <Button size="sm" variant="ghost" onPress={() => ask.putAway(rows)}>
        Put away {gbSaid(sum(rows))}
        <span className="rvp-wide"> · branches kept</span>
      </Button>
    );
  return undefined;
}

/** **The one workspace total** (from C), with Removed today as a quiet link and the view's menu. */
function Totals({
  data,
  largest,
  onLargest,
  onSweep,
  onRemoved,
  today,
}: {
  data: ReposData;
  largest: boolean;
  onLargest: (on: boolean) => void;
  onSweep: (sweep: Sweep) => void;
  onRemoved?: () => void;
  today: number;
}) {
  const goes = sum(canGo(data.rows));
  const pressure = underPressure(data);
  const keys = new Set<string>([
    ...(data.sweep !== "off" ? ["sweep"] : []),
    ...(largest ? ["largest"] : []),
  ]);
  return (
    <div className="rvp-totals ui-text-meta">
      <span>
        {data.rows.length > 0 && (
          <>
            {gbSaid(sum(data.rows))} in {data.rows.length} folders
            {goes > 0 ? ` · ${gbSaid(goes)} can go` : ""} ·{" "}
          </>
        )}
        <span className="rvp-free" data-tone={pressure ? "needs" : undefined}>
          {gbSaid(data.freeGb)} free
        </span>
      </span>
      {onRemoved && (
        <Button size="sm" variant="quiet-link" onPress={onRemoved}>
          {today ? `${today} removed today` : "Removed earlier"}
        </Button>
      )}
      <span className="rvp-spacer" />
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
            if (sweepOn !== (data.sweep !== "off")) onSweep(sweepOn ? "on" : "off");
          }}
        >
          <MenuItem id="sweep" textValue="Remove finished folders by themselves">
            <MenuWords
              said="Remove finished folders by themselves"
              under="This project: a landed folder no chat holds goes within 30 min"
            />
          </MenuItem>
          <MenuItem id="largest" textValue="Largest first">
            <MenuWords
              said="Largest first"
              under="In every group; Finished and Dormant always are"
            />
          </MenuItem>
        </Menu>
      </MenuTrigger>
    </div>
  );
}

/** **The standing lines**: the first sweep's question, and the disk's. */
function Notices({
  data,
  ask,
  remove,
  onSweep,
}: {
  onSweep: (sweep: Sweep) => void;
  data: ReposData;
  ask: { canGo: () => void; clear: (r: FolderRow[]) => void };
  remove: (rows: FolderRow[], why: (r: FolderRow) => string) => void;
}) {
  const finished = clearable(data.rows);
  const pressure = underPressure(data);
  const goes = canGo(data.rows);
  return (
    <>
      {data.sweep === "first" && finished.length > 0 && (
        <Notice
          cause="repos-first-sweep"
          tone="attention"
          fixes={[
            {
              label: "Clear them",
              onPress: () => remove(finished, (r) => `#${r.pr} merged · first sweep`),
            },
            {
              label: "Review",
              onPress: () => ask.clear(data.rows.filter((r) => r.state === "landed")),
            },
          ]}
        >
          {finished.length} finished folders · {gbSaid(sum(finished))} can go. From now on a
          finished folder goes by itself once no chat holds it; this first time waits for you.
        </Notice>
      )}
      {pressure && (
        <Notice
          cause="repos-disk-low"
          tone="attention"
          fixes={[
            {
              label: `Review ${goes.length} · ${gbSaid(sum(goes))}`,
              onPress: () => ask.canGo(),
            },
          ]}
        >
          Disk is low: {gbSaid(data.freeGb)} free.{" "}
          {data.idleCleared
            ? `Cleared the build outputs of ${data.idleCleared.folders} idle folders, ${gbSaid(data.idleCleared.gb)}. `
            : ""}
          {data.freeGb < NO_NEW_FOLDERS_GB
            ? `${data.waitingForDisk ?? 1} ${data.waitingForDisk === 1 ? "task waits" : "tasks wait"} for room: no new task folder is cut below ${NO_NEW_FOLDERS_GB} GB.`
            : `Below ${NO_NEW_FOLDERS_GB} GB, new task folders wait.`}
        </Notice>
      )}
      {data.sweep === "off" && data.rows.some((r) => r.state === "landed") && (
        <Notice
          cause="repos-sweep-off"
          tone="news"
          fixes={[{ label: "Turn it on", onPress: () => onSweep("on") }]}
        >
          Finished folders stay until you clear them: removing them by themselves is off for this
          project.
        </Notice>
      )}
    </>
  );
}

/** **The selection bar** (#7994): what the chosen folders may have done to them together. */
function SelectionBar({
  rows,
  onClear,
  ask,
  did,
  change,
}: {
  rows: FolderRow[];
  onClear: () => void;
  ask: { putAway: (r: FolderRow[]) => void };
  did: Did;
  change: (f: (r: FolderRow) => FolderRow) => void;
}) {
  const build = sum(rows.map((r) => ({ sizeGb: r.buildGb })));
  return (
    <div className="rvp-selbar" role="toolbar" aria-label="Chosen folders">
      <span className="ui-text-strong rvp-selcount">
        {rows.length} chosen · {gbSaid(sum(rows))}
      </span>
      <Button size="sm" variant="secondary" onPress={() => ask.putAway(rows)}>
        Put away
      </Button>
      {build > 0 && (
        <Button
          size="sm"
          variant="ghost"
          onPress={() => {
            change((r) => ({ ...r, sizeGb: +(r.sizeGb - r.buildGb).toFixed(1), buildGb: 0 }));
            did(`Clear build outputs of ${rows.length} folders: ${gbSaid(build)}`);
          }}
        >
          Clear build outputs · {gbSaid(build)}
        </Button>
      )}
      <Button
        size="sm"
        variant="ghost"
        onPress={() => {
          change((r) =>
            r.state === "landed" ? r : { ...r, state: "landed", landedMin: 0, pr: r.pr },
          );
          did(`Mark ${rows.length} done: they move to Finished`);
        }}
      >
        Mark done
      </Button>
      <Button
        size="sm"
        variant="ghost"
        onPress={() => {
          change((r) => ({ ...r, goesWhenFinished: true }));
          did(`Remove ${rows.length} by themselves once they land`);
        }}
      >
        Remove when finished
      </Button>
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

/** **The confirm list** (#5212): what goes and its GB, what stays and why. */
function ConfirmList({ confirm, onClose }: { confirm: Confirm; onClose: () => void }) {
  const { goes, stays } = confirm;
  return (
    <Dialog
      title={confirm.title}
      description={confirm.says}
      onClose={onClose}
      summary={`${goes.length} go · ${gbSaid(sum(goes))} back${stays.length ? ` · ${stays.length} stay` : ""}`}
      main={{
        children: confirm.verb,
        isDisabled: goes.length === 0,
        onPress: () => {
          confirm.then(goes);
          onClose();
        },
      }}
    >
      <div className="rvp-confirm">
        <h3 className="ui-text-label">Goes · {gbSaid(sum(goes))}</h3>
        <ul className="rvp-confirm-list">
          {goes.map((r) => (
            <li key={r.id}>
              <span>{nameOf(r)}</span>
              <span className="ui-text-meta rvp-num">{gbSaid(r.sizeGb)}</span>
            </li>
          ))}
        </ul>
        {stays.length > 0 && (
          <>
            <h3 className="ui-text-label">Stays</h3>
            <ul className="rvp-confirm-list">
              {stays.map(({ row, why }) => (
                <li key={row.id}>
                  <span>{nameOf(row)}</span>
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
 * **The Repos icon**: its badge the needs-you count, in the one needs-you colour the view's
 * Needs you count shares; under disk pressure a mark of its own shape, never colour alone.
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
        <span className="rvp-repos-icon" data-pressure={pressure || undefined}>
          <FolderGit2 />
          {pressure && <TriangleAlert className="rvp-pressure-mark" aria-hidden="true" />}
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

export const VARIANTS = [
  { key: "A1", name: "Reason under", layout: "under" },
  { key: "A2", name: "Reason beside", layout: "beside" },
] as const;
export type VariantKey = (typeof VARIANTS)[number]["key"];

export const FRAMES = {
  panel: { name: "Panel, left half (default 30%)", inline: 760, block: 260 },
  tall: { name: "Panel raised to 55%", inline: 760, block: 470 },
  sidebar: { name: "Moved to the left sidebar", inline: 300, block: 720 },
} as const;
export type FrameKey = keyof typeof FRAMES;

const readVariant = (): VariantKey =>
  new URLSearchParams(window.location.search).get("variant") === "A2" ? "A2" : "A1";

/** **The prototype**: the frame, the view, the log and the floating bar. */
export function ReposViewPrototype({
  data,
  initial,
  frame: initialFrame = "panel",
  remember = false,
  everythingFolded = false,
}: {
  data: ReposData;
  initial?: VariantKey;
  frame?: FrameKey;
  remember?: boolean;
  everythingFolded?: boolean;
}) {
  const [variant, setVariant] = useState<VariantKey>(() => initial ?? readVariant());
  const [frame, setFrame] = useState<FrameKey>(initialFrame);
  const { log, did } = useDid();
  const at = VARIANTS.findIndex((v) => v.key === variant);
  const go = useCallback(
    (step: number) => {
      const next = VARIANTS[(at + step + VARIANTS.length) % VARIANTS.length].key;
      setVariant(next);
      const url = new URL(window.location.href);
      url.searchParams.set("variant", next);
      window.history.replaceState(null, "", url);
    },
    [at],
  );
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      const t = event.target as HTMLElement | null;
      // Arrows inside a field, a list, a menu or a toolbar are theirs.
      if (
        t?.closest(
          'input, textarea, [contenteditable], [role="grid"], [role="treegrid"], [role="listbox"], [role="toolbar"], [role="menu"], [role="dialog"]',
        )
      )
        return;
      event.preventDefault();
      go(event.key === "ArrowLeft" ? -1 : 1);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [go]);
  const { name, layout } = VARIANTS[at];
  const size = FRAMES[frame];
  return (
    <div className="rvp-stage">
      <div className="rvp-window">
        <LeftBar data={data} />
        <div style={{ inlineSize: size.inline, blockSize: size.block }} className="rvp-frame">
          <Panel variant={frame === "sidebar" ? "side" : "bottom"}>
            <div className="rvp-scroll" role="region" aria-label="Repos" tabIndex={-1}>
              <ReposView
                data={data}
                layout={layout}
                did={did}
                remember={remember}
                everythingFolded={everythingFolded}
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
      <div className="rvp-switcher" role="group" aria-label="Prototype variants">
        <IconButton
          size="sm"
          aria-label="Previous variant"
          tooltip="←"
          icon={<ChevronLeft />}
          onPress={() => go(-1)}
        />
        <span className="rvp-switcher-label">
          {variant} ({name})
        </span>
        <IconButton
          size="sm"
          aria-label="Next variant"
          tooltip="→"
          icon={<ChevronRight />}
          onPress={() => go(1)}
        />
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
