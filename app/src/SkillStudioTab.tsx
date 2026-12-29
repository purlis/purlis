// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { memo, startTransition, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { afterPaint } from "./projectShown";
import { MessageSquarePlus, Plus, Search, Sparkle, Sparkles } from "lucide-react";
import {
  commands,
  type DeletedRename,
  type DeletedSkill,
  type NeedsYou,
  type DoctorFix,
  type SkillGrant,
  type SkillLevel,
  type SkillTemplateId,
  type SkillDraft,
  type SkillPinner,
  type SkillSetAct,
  type SkillSetGone,
  type Studio,
  type StudioSkill,
} from "./bindings";
import { BUILT_IN_FIXED, MAKE_MY_OWN_COPY, SkillCopy } from "./SkillCopy";
import { studioOpeningRead, studioOpeningReadDrawn } from "./studioReadAhead";
import { counted } from "./dispatches";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { HarnessItem, HarnessList, harnessGroups, harnessRowAt } from "./SkillStudioHarnesses";
import { RoutedChatItem, RoutedChats, RoutingFacts } from "./SkillStudioRouting";
import {
  RouterGradeChatPage,
  RouterGradePlanPage,
  RouterGradeRunningPage,
  RouterGradeScorecardPage,
  useRouterGradeRunning,
} from "./RouterGrade";
import { Button } from "./ui/button/Button";
import { Checkbox } from "./ui/choice/Checkbox";
import { Badge } from "./ui/badge/Badge";
import { TextField } from "./ui/field/Field";
import { List, ListRow, type Selection } from "./ui/list/List";
import { ListRun } from "./ui/list/Fold";
import { RowBelow, RowLabel, RowLead, RowTrail } from "./ui/list/Row";
import { ViewFrame, ViewListHead, type ViewPage } from "./ui/panel/ViewFrame";
import { ViewBar, type Crumb } from "./ui/panel/ViewBar";
import { useViewHistory } from "./ui/panel/viewHistory";
import { NEEDS_YOU_LEAD, NeedsYouItem, NeedsYouList, needShown } from "./SkillStudioNeedsYou";
import { proposeOldKeysRemoval } from "./oldHarnessPlugins";
import { GradingPage, gradingCrumbTo, gradingPath, type GradingGo } from "./SkillGrades";
import { Notice } from "./Notice";
import { DraftPage, DraftsList } from "./SkillStudioDrafts";
import { DeletedList, DeletedPage, type DeletedGroup } from "./SkillStudioDeleted";
import { DRAFT_WITH_A_CHAT, NEW_SKILL_MENU } from "./SkillStarts";
import { NewSkillDialog } from "./NewSkillDialog";
import { askDraft, askSkillChat, draftLevel, useSkillDraftsRead } from "./skillDraftAsks";
import { SkillSourcesPage } from "./SkillSources";
import { ExportDialog, SkillPublishPage } from "./SkillPublish";
import { NotRead, ReadingRows } from "./SkillPanels";
import { Select } from "./ui/select/Select";
import { Choice } from "./settings/components";
import { askAChat, labelOf, levelFrom, levelOf, levelsFor, sameLevel } from "./skillChanges";
import { DeleteDialog, MoveDialog, RenameDialog } from "./SkillChangeDialogs";
import { StudioWhosePicker } from "./StudioWhosePicker";
import { cloneChosen, placesOf, studioIn } from "./studioPlace";
import {
  SkillPage,
  changed as answered,
  lowerFirst,
  markOf,
  type Answer,
  type Change,
  type Said,
} from "./SkillPage";
import {
  AT_THE_ROOT,
  SKILL_PAGE_TAB_NAMES,
  SKILL_STUDIO_ASKED,
  SKILL_STUDIO_VIEW,
  backIsTo,
  STUDIO_PAGE_NAMES,
  STUDIO_START,
  inWorkspace,
  harnessSkillNamed,
  pinnerOf,
  routedChatId,
  ROUTER_GRADE_PLAN,
  routerGradeItem,
  routerGradeOfItem,
  routerGradingItem,
  routerGradingOfItem,
  sameScope,
  scopeChat,
  scopeKey,
  scopeListing,
  samePlace,
  skillOfRowId,
  skillRowId,
  skillRowNamed,
  startedIn,
  studioHistoryOf,
  useStudioStart,
  whoseChats,
  type SkillStudioAsk,
  type SourcesAt,
  type StudioPage,
  type StudioPlace,
  type StudioScope,
} from "./skillStudio";
import { PINNABLE } from "./skillsListing";
import type { ViewRef } from "./tabs";
import type { Offer } from "./actions";
import { PersonaSkillAdd, changePersonaSkill } from "./personaSkills";
import { usePromptRoutingMoved } from "./promptRouting";
import { useRead } from "./SkillRead";
import { MAKE_ROOM_LEAD, hiddenCount, leastUsedFirst, usesSaid } from "./makeRoom";
import {
  DeletedSelectionPage,
  DeletedSetReview,
  SelectAllKeys,
  SelectReviewPage,
  SelectionPage,
  reachOf,
  type DeletedAct,
  type SelectFor,
  type Selecting,
} from "./SkillLibrarySelect";
import { applySet } from "./SkillSetReview";
import { GradeSetReview, GradesRunningPage } from "./SkillLibraryGrade";
import { SetUpdateReviewPage, applySetUpdate } from "./SkillSetUpdateReview";
import { useSkillEditInPlace } from "./SkillEditInPlace";

/** A change in progress: New skill… (#3684), Rename, Move or Delete, each a dialog (S4, #3685),
 *  with what the core refused the last time it was asked. */
type Doing =
  | { what: "new"; refused?: string }
  | { what: "rename"; skill: StudioSkill; level: SkillLevel; refused?: string }
  | { what: "move"; skill: StudioSkill; from: SkillLevel; refused?: string }
  | { what: "delete"; skill: StudioSkill; level: SkillLevel; refused?: string }
  | { what: "export"; skill: StudioSkill; level: SkillLevel; refused?: string };

/** What the path calls a change to several skills from a source's page (#5331). */
const SET_PATH: Record<SkillSetAct, string> = {
  delete: "Delete all",
  "turn-off": "Turn all off",
  "turn-on": "Turn all on",
  pin: "Pin all",
  unpin: "Unpin all",
  archive: "Archive all",
  unarchive: "Unarchive all",
  move: "Move all",
  export: "Export all",
};

/** **The path inside Sources** (#3687): the source, then the review, as the prototype names
 *  them. Pressing the source goes to its page, and Install all to its list of skills to tick
 *  (#4024); the last is where the person is. */
function sourcesPath(at: SourcesAt): Crumb[] {
  const source = { id: "source", label: at.label };
  const choose = { id: "choose", label: "Install all" };
  if (at.at === "source") return [source];
  if (at.at === "choose") return [source, choose];
  if (at.at === "install-all") return [source, choose, { id: at.at, label: "Review" }];
  if (at.at === "set-choose") return [source, { id: at.at, label: SET_PATH[at.act] }];
  if (at.at === "set-review") return [source, { id: at.at, label: `Review: ${SET_PATH[at.act]}` }];
  if (at.at === "set-update") return [source, { id: at.at, label: "Review updates" }];
  return [
    source,
    { id: at.at, label: `${at.at === "install" ? "Install" : "Update"} ${at.skill}` },
  ];
}

// --- The Library's list ------------------------------------------------------------------------

/** **A Library row's source, as a tag that narrows the list to it** (#5331). */
function SourceTag({ label, onPress }: { label: string; onPress: (label: string) => void }) {
  return (
    <Button
      size="sm"
      variant="ghost"
      tooltip="Show only this source"
      data-testid="skill-source-tag"
      onPress={() => onPress(label)}
    >
      {label}
    </Button>
  );
}

/** **The Library's filter chips** (S2): each narrows the list, and none ticked shows all. */
const CHIPS = [
  { value: "own", label: "The project's own" },
  { value: "built-in", label: "Built-in" },
  { value: "on", label: "On" },
  { value: "out", label: "Off or left out" },
] as const;
type Chip = (typeof CHIPS)[number]["value"];

/** Whether `skill` is one a chip asks for. Chips of a kind (own, built-in) widen each other, as
 *  chips of a state (on, off or left out) do; a kind and a state both have to hold. */
function chipsKeep(skill: StudioSkill, chips: ReadonlySet<Chip>): boolean {
  const kinds = (["own", "built-in"] as const).filter((one) => chips.has(one));
  const states = (["on", "out"] as const).filter((one) => chips.has(one));
  const kind =
    kinds.length === 0 ||
    kinds.some((one) => (one === "own" ? PINNABLE.has(skill.level) : skill.level === "built-in"));
  const state = states.length === 0 || states.some((one) => (one === "on") === skill.on);
  return kind && state;
}

/** The sources the Library's skills came from, each once, in name order (#5331). */
function sourcesOf(skills: readonly StudioSkill[]): string[] {
  return [
    ...new Set(skills.map((skill) => skill.source_label).filter((one) => one !== null)),
  ].sort();
}

/** Whether `skill` matches what is typed in the search box: its name or its description. */
function searchKeeps(skill: StudioSkill, query: string): boolean {
  const typed = query.trim().toLowerCase();
  if (typed === "") return true;
  return `${skill.name}\n${skill.description}`.toLowerCase().includes(typed);
}

/** A Library row's height at its least, near enough: a line for its name and one under it. A row
 *  drawn smaller than this only leaves the foot of the list to the next frame. */
const ROW_PX = 40;
/** The fewest rows a screen is, so a window that gives no height still fills in a few frames. */
const LEAST_ROWS = 20;
/** The most rows a screen is, however tall the window: what one frame can build and stay quick. */
const MOST_ROWS = 40;

/** **How many of the Library's rows make a screen, and so its first frame** (#4351): what the
 *  window's height can show. Each row past what shows delays the first frame: in jsdom, an
 *  opening that drew all two hundred rows took 140 ms to the row, against 28 ms for a screen of
 *  them (#5276). */
function rowsThatFit(): number {
  return Math.min(MOST_ROWS, Math.max(LEAST_ROWS, Math.ceil(window.innerHeight / ROW_PX)));
}

/**
 * **The Library's rows, a screen a frame** (#4351): the first screen at once, then one more
 * screen after each frame has painted, so the tab shows a list at once and no frame waits on the
 * rest. Built in one go, the rest of two hundred held the next frame for a quarter of a second:
 * React Aria builds a collection's rows without yielding. Mounted with the
 * list and keyed by scope, so each list it draws starts from the top.
 *
 * **A row chosen past the screens drawn has its own screen drawn ahead** (#5276): on its frame,
 * with the screens drawn and none of those between, so an opening at row 200 of 200 builds two
 * screens, not all two hundred, and the chosen row has the rows either side of it at once. A
 * screen drawn ahead is keyed as the screens reaching it key it, so it is never drawn afresh and
 * the keyboard on its rows stays there. What is drawn never shrinks while the list stands, so a
 * row drawn stays drawn, and a press, the keyboard and the search box work on the rows there
 * while the rest come. A screen's size is read once, as the list is mounted: a window taller than
 * it has the rest a frame on.
 */
function LibraryRows({
  rows,
  row,
  chosen,
}: {
  rows: readonly StudioSkill[];
  row: (skill: StudioSkill) => ReactNode;
  /** The chosen row's id, drawn at once wherever it is, with its screen. */
  chosen: string | undefined;
}) {
  const [rowsPerScreen] = useState(rowsThatFit);
  const [screens, setScreens] = useState(1);
  /** The screens drawn ahead of the rest, each for a row chosen in it before they reached it. */
  const [ahead, setAhead] = useState<readonly number[]>([]);
  const at = chosen === undefined ? -1 : rows.findIndex((one) => skillRowId(one) === chosen);
  const its = Math.floor(at / rowsPerScreen);
  // Adjusted as it is drawn (React's state set while rendering), so the chosen row's frame has it.
  if (its >= screens && !ahead.includes(its)) setAhead([...ahead, its]);
  const more = screens * rowsPerScreen < rows.length;
  useEffect(() => {
    if (!more) return;
    return afterPaint(() => startTransition(() => setScreens((was) => was + 1)));
  }, [more, screens]);
  // A screen at a time, each kept as it was drawn, so a screen added draws its own rows alone.
  const drawn = [
    ...Array.from({ length: screens }, (_, n) => n),
    ...ahead.filter((n) => n >= screens).sort((a, b) => a - b),
  ].filter((n) => n * rowsPerScreen < rows.length);
  return drawn.map((n) => (
    <LibraryScreen
      key={n}
      rows={rows}
      from={n * rowsPerScreen}
      to={Math.min(rows.length, (n + 1) * rowsPerScreen)}
      row={row}
    />
  ));
}

/** One screen of the Library's rows, `from` up to `to`: drawn again only when they change. */
const LibraryScreen = memo(function LibraryScreen({
  rows,
  from,
  to,
  row,
}: {
  rows: readonly StudioSkill[];
  from: number;
  to: number;
  row: (skill: StudioSkill) => ReactNode;
}) {
  return rows.slice(from, to).map(row);
});

/** The row's line under its name: why it is left out where it is, else what it does. */
function lineOf(skill: StudioSkill): string {
  if (skill.left_out !== null) return `Left out: ${skill.left_out}`;
  return skill.description === "" ? "It says nothing of what it does." : skill.description;
}

/** **The Library's built-in skills, folded** (S12): their run's key, whose quiet line is
 *  `built-in:fold` and closing line `built-in:end`, rows the list never chooses (#3769). */
const BUILT_IN_RUN = "built-in";

/**
 * **A built-in skill drawn on its own, outside the fold** (S12): one that needs the person (a
 * lint, a folder to accept, or one no chat gets), one a skill of the project's clashes with (a
 * clash the core found, or a row of the same name at another level), one the search matched, or
 * the one chosen, so the row of the page beside the list is always in sight.
 */
function builtInStandsOut(
  skill: StudioSkill,
  studio: Studio | undefined,
  { query, chosen }: { query: string; chosen: string | undefined },
): boolean {
  if (query.trim() !== "" || skillRowId(skill) === chosen) return true;
  if (skill.lint.length > 0 || skill.accept !== null || !skill.on) return true;
  return (
    (studio?.clashes ?? []).some((clash) => clash.name === skill.name) ||
    (studio?.skills ?? []).some((one) => one.level !== "built-in" && one.name === skill.name)
  );
}

/** **The scope whose Library lists a new skill made at `level`** (#3684): a workspace's or a
 *  persona's own; a project skill starts granted to the project's root alone, so the root's
 *  Library is the one sure to list it. */
function scopeOfNew(level: SkillLevel, shown: StudioScope): StudioScope {
  return level.at === "project" ? AT_THE_ROOT : scopeListing(level, shown);
}

/** Whether `skill`, a row of the studio showing `scope`, is at `level`. */
function atLevel(skill: StudioSkill, scope: StudioScope, level: SkillLevel): boolean {
  const its = levelOf(skill, scope);
  return its !== null && sameLevel(its, level);
}

/** A change's result notice (S4): what was done, then what the core noted on it. */
function resultOf(label: string, text: string, notes: readonly string[]): Said {
  return { tone: "news", label, text: [text, ...notes].join(" ") };
}

/**
 * **The Skill studio's tab** (SK-2, #2765; spec #3679, the amendment's S2): one view tab per
 * project, laid out by the view frame (`ui/panel/ViewFrame.tsx`) as pages in a left navigation,
 * with its own back and forward and a path (`ViewBar.tsx`), and a scope picker for whose chats it
 * covers. Each place it goes to is a step of the tab's own history (`useViewHistory`), which an
 * entry point opens it at (`skillStudioAt`, `studioOpening`).
 *
 * - **Library**: every skill the scope's chats can get, a row each (its name, its skill level,
 *   one mark, and its one-line description under them), with a search box and filter chips. The
 *   skill chosen opens its page beside the list (`SkillPage.tsx`, #3682), or alone with a way
 *   back where the tab is narrow.
 * - **Needs you** and **Drafts** are in the navigation only while they hold something.
 * - **Sources** is the person's sources and the ones offered, each source a page of its own and
 *   each install or update a review page (#3687, `SkillSources.tsx`), each a step of the history.
 * - **Deleted**, **Harness skills** and **Routing** hold what the old page's sections held, each
 *   scrolling on its own, until their own tickets build them.
 *
 * Each change is one commit (the core's `skills::verbs`). **What it offers when it opens**
 * (SK-22, #2785; decision 42) is the core's (`skills::first_open`).
 */
export function SkillStudioTab({
  plane,
  tab = "",
  changed,
  narrow,
  offerFor,
  onPress,
  onOpenView,
}: {
  plane: string;
  /** The studio tab's own key: `""` for the project's studio, `#2` for one opened beside it. */
  tab?: string;
  changed: number;
  /** The catalogue, for the ways out a skill's Runs offer (a new chat where it has none). */
  offerFor?: (id: string) => Offer | undefined;
  onPress?: (offer: Offer) => void;
  /** Opens a tab from a skill's page: its file, a grade's scorecard. */
  onOpenView?: (view: ViewRef, title: string) => void;
  /** Narrow or wide whatever the width: for a story or a test. Measured when left out. */
  narrow?: boolean;
}) {
  const view = { ...SKILL_STUDIO_VIEW, key: tab };
  const historyId = studioHistoryOf(plane, view);
  const walked = useViewHistory<StudioPlace>(historyId, STUDIO_START);
  const at = walked.at;
  // Where the tab is now, for an answer that comes back after the person may have moved on.
  const placeNow = useRef(at);
  useEffect(() => {
    placeNow.current = at;
  });
  const scope = at.scope;
  const [read, setRead] = useState<{ key: string; studio?: Studio; refused?: string }>();
  const [asked, setAsked] = useState(0);
  /** Whether it has drawn a read yet: only its first may be the one its opening asked for. */
  const drawnOnce = useRef(false);
  const [said, setSaid] = useState<Said>();
  const [done, setDone] = useState(0);
  // **A change in progress belongs to the place it was started at**: back, forward or an entry
  // point leaves it behind, so it never stands under another skill's name. One started now binds
  // to the place the tab is drawn at next, which a step taken with it has already reached.
  const [inHand, setInHand] = useState<{ doing: Doing; at: StudioPlace | "next" }>();
  // The change in hand as last drawn, for an answer that comes back after it may have closed.
  const inHandNow = useRef(inHand);
  useEffect(() => {
    inHandNow.current = inHand;
  });
  const setDoing = (next: Doing | undefined) =>
    setInHand(next === undefined ? undefined : { doing: next, at: "next" });
  // Bound as it is drawn (React's state adjusted while rendering, not in an effect).
  if (inHand?.at === "next") setInHand({ doing: inHand.doing, at });
  const doing =
    inHand !== undefined && (inHand.at === "next" || samePlace(inHand.at, at))
      ? inHand.doing
      : undefined;
  const [busy, setBusy] = useState(false);
  // Edit in place (#3683): the editor on a skill's page, and every way out of it asked first.
  const edits = useSkillEditInPlace({
    plane,
    tab: historyId,
    view,
    walked,
    busy,
    setBusy,
    say: setSaid,
    onSaved: () => setDone((n) => n + 1),
  });
  const history = edits.history;
  const [deleted, setDeleted] = useState<readonly DeletedSkill[]>([]);
  const [switched, setSwitched] = useState(0);
  // The item of Needs you chosen, by its id: on a wide tab the first is shown until one is.
  const [need, setNeed] = useState<string>();
  // A way in from outside that names an item of Needs you (R-357's Go to) beats one chosen
  // before it: the item it names is the one shown.
  useEffect(() => {
    const asked = (event: Event) => {
      const wanted = (event as CustomEvent<SkillStudioAsk>).detail;
      if (wanted.plane === plane && wanted.page === "needs" && wanted.item !== undefined)
        setNeed(undefined);
    };
    window.addEventListener(SKILL_STUDIO_ASKED, asked);
    return () => window.removeEventListener(SKILL_STUDIO_ASKED, asked);
  }, [plane]);
  const [query, setQuery] = useState("");
  const [chips, setChips] = useState<ReadonlySet<Chip>>(new Set());
  /** The source the Library is narrowed to (#5331), by its label; "" for every source. */
  const [fromSource, setFromSource] = useState("");
  /** **Select** (#5332), while it is on: on the Library or on Deleted, in one scope, and what is
   *  chosen there. Off, nothing of it is drawn or read. */
  const [selected, setSelected] = useState<{
    page: "library" | "deleted";
    scope: string;
    sel: Selecting;
    /** Deleted's action under review. */
    deletedAct?: DeletedAct;
    /** What the group under review was deleted from, where its Bring all back opened it
     *  (#5457): what its Undo says the group is from again. */
    from?: string | null;
  }>();
  /** **The grades Select started** (#5356), by their batch's id, while their page is shown. */
  const [gradesShown, setGradesShown] = useState<string>();
  // The stopped grades of a batch whose Resume was pressed (#5718): their review, under one
  // new limit, in the batch's place.
  const [resuming, setResuming] = useState<string[]>();
  // Whether the Library's built-in skills are folded: those folded away are not shown.
  const [builtInsFolded, setBuiltInsFolded] = useState(true);
  // The studio's own element: where ⌘A takes everything while Select is on.
  const root = useRef<HTMLDivElement>(null);
  // Make my own copy (#3686): of the built-in `from`, or of one the person picks; and why the
  // core did not make the last one asked for.
  const [copying, setCopying] = useState<{ from?: string; refused?: string }>();
  const { workspace, persona } = whoseChats(scope);
  // A router's grade told as it goes, from whichever page: its end reads the router's line again.
  const gradeRunning = useRouterGradeRunning(plane, workspace, persona, () =>
    setDone((was) => was + 1),
  );
  const key = scopeKey(scope);
  // What was read for another scope is not this one's: placeholders until this one's is.
  const asRead = read?.key === key ? read.studio : undefined;
  // **Where the chat it previews starts** (#4227): every page draws the studio as a chat started
  // there sees it, from the one read, which covers every place.
  const where = scope.where;
  const studio = useMemo(
    () => (asRead === undefined ? undefined : studioIn(asRead, where)),
    [asRead, where],
  );
  const refused = read?.key === key ? read.refused : undefined;
  const on = studio?.on === true;
  // Read once the studio has said it is on: a scope picked later reads its skills, not these.
  const [opened, setOpened] = useState(false);
  if (on && !opened) setOpened(true);
  // The Routing page reads a chat's latest prompt from the studio's answer (#4445), which lists
  // only this scope's chats, so a chat it does not list reads nothing. A read refused leaves no
  // list, and listening does not stop for it.
  usePromptRoutingMoved(plane, opened, (session) => {
    if (studio === undefined || studio.router?.chats.some((one) => one.session === session))
      setAsked((n) => n + 1);
  });
  const draftsRead = useSkillDraftsRead(plane, changed + done);
  const drafts = draftsRead ?? [];
  // A start the Skills view asked this studio to open on (#3266): New skill…'s dialog (#3684).
  // Make my own copy, asked from the Skills view's folded built-in skills (#3693).
  useStudioStart(tab, on, (start) =>
    edits.leave(() => {
      if (start === "copy") setCopying({});
      else setDoing({ what: "new" });
    }),
  );
  useEffect(() => {
    let live = true;
    // Its first read is the one asked as it was opened (#4351), when there is one; every read
    // after the first it draws is its own.
    const reading =
      (drawnOnce.current ? undefined : studioOpeningRead(historyId, key)) ??
      commands.skillStudio(plane, workspace, persona);
    void reading.then((answer) => {
      if (!live) return;
      drawnOnce.current = true;
      studioOpeningReadDrawn(reading);
      if (answer.status === "ok") setRead({ key, studio: answer.data });
      else setRead({ key, refused: answer.error });
    });
    return () => {
      live = false;
    };
  }, [plane, historyId, key, workspace, persona, changed, done, switched, asked]);
  // A delete a crash or a quit cut short is finished or undone as the studio opens (SK-35),
  // said in one line each, and the lists read again.
  useEffect(() => {
    let live = true;
    if (!opened) return;
    void commands
      .skillDeletesCutShort(plane)
      .then((answer) => {
        if (!live || answer.status !== "ok") return;
        const { settled, unsettled } = answer.data;
        if (settled.length + unsettled.length === 0) return;
        // One it could neither finish nor put back is trouble, and named first.
        setSaid(
          unsettled.length > 0
            ? {
                tone: "trouble",
                label: "A skill delete could not be finished",
                text: [...unsettled, ...settled].join(" "),
              }
            : { tone: "news", label: "Skill delete cut short", text: settled.join(" ") },
        );
        setDone((n) => n + 1);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [plane, opened]);
  useEffect(() => {
    let live = true;
    if (!opened) return;
    void commands
      .skillsDeleted(plane)
      .then((answer) => {
        if (live && answer.status === "ok") setDeleted(answer.data ?? []);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [plane, opened, changed, done]);
  // **Make room** (#5355): each skill's runs of the last 30 days, read only while it is on.
  const { read: usesRead } = useRead(
    selected?.sel.room === true && selected.scope === key ? key : undefined,
    () => commands.skillUses(plane),
  );
  const uses = useMemo(
    () =>
      usesRead?.data === undefined
        ? undefined
        : new Map(usesRead.data.map((one) => [one.skill, one.runs])),
    [usesRead],
  );

  // **The copy a scorecard or a grade's chat says it graded** (#3978), by the grade open: the
  // studio goes to the scope that lists that copy (a retired tab comes back at the project's
  // root), to a workspace only while the project has it, and then to the row of that copy, so
  // a same-named copy at another level is never the one the page's ways act on.
  const [graded, setGraded] = useState<{ grade: string; level: SkillLevel }>();
  useEffect(() => {
    const open = at.grading;
    if (graded === undefined || open === undefined || studio === undefined) return;
    if (open.at !== "scorecard" && open.at !== "chat") return;
    if (open.grade !== graded.grade || at.skill === undefined) return;
    const there = scopeListing(graded.level, at.scope);
    if (!sameScope(there, at.scope)) {
      if (there.at === "workspace" && !studio.workspaces.includes(there.name)) return;
      history.replace({ ...at, scope: there });
      return;
    }
    const name = skillOfRowId(at.skill);
    const row = studio.skills.find((one) => {
      const its = one.name === name ? levelOf(one, at.scope) : null;
      return its !== null && sameLevel(its, graded.level);
    });
    if (row !== undefined && skillRowId(row) !== at.skill)
      history.replace({ ...at, skill: skillRowId(row) });
    // The history's steps are the tab's own: `at` and the studio read say all it acts on.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [graded, at, studio]);

  if (studio !== undefined && !studio.on)
    return (
      <EmptyState
        headline="The Skill studio is not on yet"
        body="Turn it on in Settings › You › Previews to try it while it is being built."
        mark={Sparkles}
        testid="skill-studio-off"
      />
    );

  /** Goes to `place`, a step of the tab's history; a change in progress is left, as is the item
   *  of Needs you chosen. */
  const go = (place: StudioPlace) =>
    edits.leaveFor(place, () => {
      setDoing(undefined);
      setNeed(undefined);
      walked.go(place);
    });

  /** Goes to a grading page under the chosen skill (S6), or back to its Grades tab. */
  const grading: GradingGo = (to, how) => {
    // A draft's grading pages stand under the draft, which has no tabs.
    const next: StudioPlace = page === "drafts" ? { ...at } : { ...at, tab: "grades" };
    if (to === undefined) delete next.grading;
    else next.grading = to;
    if (how === "go") go(next);
    // Back where the step behind is where it goes (a chat's scorecard, a skill's grades), so
    // walking never piles up steps; else said in place, so it lands where it names (#3978).
    else if (how === "back" && backIsTo(history.behind, next)) history.back();
    else history.replace(next);
  };

  /** Told the level of the copy a scorecard or a grade's chat is of, once read (#3978). */
  const gradedAt = (level: SkillLevel) => {
    const open = placeNow.current.grading;
    if (open !== undefined && "grade" in open) setGraded({ grade: open.grade, level });
  };

  const change: Change = (label, run, then, refusedIn) => {
    setBusy(true);
    return run()
      .then(async (answer) => {
        if (answer.status === "error") {
          if (refusedIn !== undefined) refusedIn(answer.error);
          else setSaid({ tone: "trouble", label, text: answer.error });
          return;
        }
        setDoing(undefined);
        const notes = answer.data.notes;
        const next = then === undefined ? undefined : await then(notes);
        if (next !== undefined) setSaid(next);
        else if (notes.length > 0)
          setSaid({ tone: "news", label: "Skill changed", text: notes.join(" ") });
        else setSaid(undefined);
      })
      .catch((err: unknown) =>
        refusedIn !== undefined
          ? refusedIn(String(err))
          : setSaid({ tone: "trouble", label, text: String(err) }),
      )
      .finally(() => {
        setBusy(false);
        setDone((n) => n + 1);
      });
  };
  /** Why the core refused the dialog `asked`'s change: said in that dialog, which stays open;
   *  or in the notice where the person closed it meanwhile, or another is open now. */
  const refusedInDialog =
    (asked: Doing, label: string) =>
    (why: string): void => {
      if (inHandNow.current?.doing === asked)
        setInHand((was) =>
          was === undefined || was.doing !== asked
            ? was
            : { ...was, doing: { ...was.doing, refused: why } },
        );
      else setSaid({ tone: "trouble", label, text: why });
    };
  /** A field of the dialog in hand changed: the core's last refusal no longer stands. */
  const editedInDialog = () =>
    setInHand((was) =>
      was === undefined || was.doing.refused === undefined
        ? was
        : { ...was, doing: { ...was.doing, refused: undefined } },
    );
  /** **Rename** (S4, #3685): done, its place follows the new name, and Undo renames it back. */
  const rename = (asked: Doing, skill: StudioSkill, level: SkillLevel, to: string) => {
    const from = skill.name;
    const back = () =>
      change(
        "The rename was not undone",
        () => commands.skillRename(plane, level, to, from),
        async (notes) => {
          history.replace({ ...placeNow.current, skill: skillRowNamed(from) });
          return resultOf("Rename undone", `${to} is ${from} again.`, notes);
        },
      );
    change(
      "The skill was not renamed",
      () => commands.skillRename(plane, level, from, to),
      async (notes) => {
        history.replace({ ...placeNow.current, skill: skillRowNamed(to) });
        // What followed it, and what was left as it was, is the core's to say: its notes.
        return { ...resultOf("Skill renamed", `${from} is ${to} now.`, notes), undo: back };
      },
      refusedInDialog(asked, "The skill was not renamed"),
    );
  };
  /** **Move** (S4, #3685): done, and Undo moves it back, with the grant it had where it was a
   *  project skill. */
  const move = (
    asked: Doing,
    skill: StudioSkill,
    from: SkillLevel,
    to: SkillLevel,
    grant: SkillGrant | null,
  ) => {
    const name = skill.name;
    const back = () =>
      change(
        "The move was not undone",
        async () =>
          commands.skillMove(
            plane,
            to,
            name,
            from,
            (await commands.skillMoveNeedsGrant(to, from))
              ? (skill.granted ?? { to: "root" })
              : null,
          ),
        async (notes) =>
          resultOf("Move undone", `${name} is a ${labelOf(levels, from)} skill again.`, notes),
      );
    change(
      "The skill was not moved",
      () => commands.skillMove(plane, from, name, to, grant),
      async (notes) => ({
        ...resultOf("Skill moved", `${name} is a ${labelOf(levels, to)} skill now.`, notes),
        undo: back,
      }),
      refusedInDialog(asked, "The skill was not moved"),
    );
  };
  /** Adds `written` to the persona's skills, or takes it out (SK-5, #2768), as a change. */
  const personaSkill = (who: string, written: string, how: "add" | "remove") =>
    change(how === "add" ? "The skill was not added" : "The skill was not removed", () =>
      changePersonaSkill(plane, who, written, how).then((why): Answer =>
        why === undefined ? { status: "ok", data: { notes: [] } } : { status: "error", error: why },
      ),
    );
  /** Bring back (S2's split of Restore): the deleted skill `id` names, back at its level, `under`
   *  a new name where its own is a built-in skill's now (#3729). */
  const bringBack = (id: string, under: string | null = null) =>
    change("The skill was not brought back", () => commands.skillRestore(plane, id, under));
  /** **Bring all back** (#5331): a group, as one change, with one Undo that deletes them again
   *  as the group they were. Where a name of one of them belongs to purlis now, the group's
   *  review opens instead, for its new name (#5457). */
  const bringAllBack = (group: DeletedGroup) => {
    if (group.skills.every((skill) => skill.clash === null))
      return bringSetBack(group.skills, group.from, change);
    else
      setSelected({
        page: "deleted",
        scope: key,
        sel: { keys: new Set(group.skills.map((skill) => skill.id)), only: false },
        deletedAct: "bring-back",
        from: group.from,
      });
  };
  /** **Brings `skills` back as one change** (#5331, and Select's Bring back, #5332), each
   *  `under` the new name the review gave it where its own belongs to purlis now (#5457), with
   *  one Undo that deletes them again as one group said to be `from`. */
  const bringSetBack = (
    back: readonly DeletedSkill[],
    from: string | null,
    asked: Change,
    under: readonly DeletedRename[] = [],
  ) => {
    const ids = back.map((skill) => skill.id);
    const nameOf = (skill: DeletedSkill) =>
      under.find((one) => one.id === skill.id)?.to ?? skill.name;
    return asked(
      "The skills were not brought back",
      () => commands.skillSetRestore(plane, ids, null, [...under]),
      async (notes) => ({
        ...resultOf(
          "Skills brought back",
          `${counted(back.length, "skill is", "skills are")} back.`,
          notes,
        ),
        undo: () =>
          change(
            "The bring back was not undone",
            () =>
              commands.skillSetDelete(
                plane,
                back.map((skill) => ({
                  level: skill.level,
                  name: nameOf(skill),
                  label: skill.label,
                })),
                from,
                null,
              ),
            async (undone) =>
              resultOf(
                "Bring back undone",
                `${counted(back.length, "skill is", "skills are")} in Deleted again.`,
                undone,
              ),
          ),
      }),
    );
  };
  /** **Delete now** (#5332): `skills` off Deleted, the one change there with no Undo. */
  const deleteNow = (skills: readonly DeletedSkill[], asked: Change) => {
    let gone: SkillSetGone | undefined;
    asked(
      "The skills were not deleted",
      () =>
        commands
          .skillSetDeleteNow(
            plane,
            skills.map((skill) => skill.id),
          )
          .then((answer) => {
            if (answer.status !== "ok") return answer;
            gone = answer.data;
            return { status: "ok" as const, data: { notes: [] } };
          }),
      async () => {
        const off = gone?.off_the_list ?? 0;
        const removed = gone?.removed ?? 0;
        const failed = gone?.failed ?? [];
        return {
          tone: failed.length > 0 ? "trouble" : "news",
          label: failed.length > 0 ? "Some skills were not deleted" : "Skills deleted now",
          text: [
            off > 0 &&
              `${counted(off, "skill left", "skills left")} Deleted; the project's history still holds ${off === 1 ? "it" : "them"}.`,
            removed > 0 &&
              `${counted(removed, "skill is", "skills are")} removed from this machine for good.`,
            failed.length > 0 && `Not deleted: ${failed.join(", ")}.`,
          ]
            .filter(Boolean)
            .join(" "),
        };
      },
    );
  };
  /** After a delete: Bring it back on the Notice, for the copy just deleted. */
  const restoreOffered = async (
    name: string,
    level: SkillLevel,
    notes: readonly string[],
  ): Promise<Said | undefined> => {
    const answer = await commands.skillsDeleted(plane);
    const one =
      answer.status === "ok"
        ? answer.data.find((d) => d.name === name && sameLevel(d.level, level))
        : undefined;
    // Where it is not found in Deleted, no days and no Bring it back are promised.
    if (one === undefined) return resultOf("Skill deleted", `${name} is deleted.`, notes);
    const days = counted(one.days_left, "day", "days");
    return {
      ...resultOf("Skill deleted", `${name} is deleted. It stays in Deleted for ${days}.`, notes),
      restore: one.id,
    };
  };

  /** **New skill…'s Write it yourself** (#3684, S4): made in one commit; then, while its dialog
   *  is still the change in hand, the studio goes to the Library that lists it and its page opens
   *  with the Text tab in Edit. From an extension's template the core keeps it as a draft
   *  instead (#3091), and the studio opens it in Drafts. The core's refusal is said in the
   *  dialog. */
  const make = (
    asked: Doing,
    level: SkillLevel,
    name: string,
    description: string,
    template: SkillTemplateId,
  ) => {
    let drafted: string | null = null;
    change(
      "The skill was not made",
      async () => {
        const answer = await commands.skillNew(plane, level, name, description, template);
        if (answer.status === "ok") drafted = answer.data.draft;
        return answer;
      },
      async (notes) => {
        const lands = labelOf(levels, level);
        if (drafted !== null) {
          const said = resultOf(
            "Draft ready",
            `${name} waits in Drafts. Try it, then accept it into the ${lands} skills or discard it.`,
            notes,
          );
          if (inHandNow.current?.doing !== asked) return said;
          go({ page: "drafts", scope: scopeOfNew(level, scope), item: drafted });
          return said;
        }
        // Closed while the core made it: the person went on, so the tab stays where it is.
        if (inHandNow.current?.doing !== asked)
          return resultOf("Skill made", `${name} is made in the ${lands} skills.`, notes);
        const where = scopeOfNew(level, scope);
        const place: StudioPlace = { page: "library", scope: where, skill: skillRowNamed(name) };
        const whose = whoseChats(where);
        const read = await commands.skillStudio(plane, whose.workspace, whose.persona);
        const made =
          read.status === "ok"
            ? read.data.skills.find((one) => one.name === name && atLevel(one, where, level))
            : undefined;
        go(place);
        if (made === undefined)
          return resultOf("Skill made", `${name} is made in the ${lands} skills.`, notes);
        edits.open(made, level, place);
        return resultOf(
          "Skill made",
          `${name} is made in the ${lands} skills. Its text is open to edit.`,
          notes,
        );
      },
      refusedInDialog(asked, "The skill was not made"),
    );
  };

  /** **Make my own copy** (#3686): the copy made, said with its built-in still loading, and its
   *  page opened; or the core's refusal, said in the dialog. */
  const copy = (name: string, level: SkillLevel, to: string, description: string) => {
    setBusy(true);
    const refusedWith = (why: string) =>
      setCopying((was) => (was === undefined ? was : { ...was, refused: why }));
    void commands
      .skillCopy(plane, name, level, to, description)
      .then((answer) => {
        if (answer.status === "error") {
          refusedWith(answer.error);
          return;
        }
        setCopying(undefined);
        go({ page: "library", scope: scopeListing(level, scope), skill: skillRowNamed(to) });
        setSaid({
          tone: "news",
          label: "Copy made",
          text: [
            `${to} is your own copy of ${name}. Chats still get ${name}.`,
            ...answer.data.notes,
          ].join(" "),
        });
      })
      .catch((err: unknown) => refusedWith(String(err)))
      .finally(() => {
        setBusy(false);
        setDone((n) => n + 1);
      });
  };

  /** Moves the project's skills into the studio's: the doctor's fix, said as it said it. */
  const moveSkills = (fix: DoctorFix) => {
    setBusy(true);
    void commands
      .planeDoctorFix(plane, fix)
      .then((answer) => {
        if (answer.status === "error")
          setSaid({ tone: "trouble", label: "The skills were not moved", text: answer.error });
        else if (answer.data.refused !== null)
          setSaid({
            tone: "trouble",
            label: "The skills were not moved",
            text: answer.data.refused,
          });
        else
          setSaid({
            tone: answer.data.complete ? "news" : "trouble",
            label: answer.data.complete ? "Skills moved" : "Some skills were not moved",
            text: answer.data.said.join(" "),
          });
      })
      .catch((err: unknown) =>
        setSaid({ tone: "trouble", label: "The skills were not moved", text: String(err) }),
      )
      .finally(() => {
        setBusy(false);
        setDone((n) => n + 1);
      });
  };

  /** Leaves the old plugin keys as they are: said once, as their Ask's Dismiss was. */
  const leaveOldKeys = () => {
    setBusy(true);
    void commands
      .dismissOldHarnessPlugins(plane)
      .then((answer) => {
        if (answer.status === "error")
          setSaid({ tone: "trouble", label: "The keys were not left", text: answer.error });
      })
      .catch((err: unknown) =>
        setSaid({ tone: "trouble", label: "The keys were not left", text: String(err) }),
      )
      .finally(() => {
        setBusy(false);
        setDone((n) => n + 1);
      });
  };

  /** **Runs an item's one fix** (#3689): a change, or a way to where it is made. */
  const fixNeed = (one: NeedsYou) => {
    const fix = one.fix;
    switch (fix.kind) {
      case "accept":
        change("The change was not accepted", () => commands.skillLevelAccept(plane, fix.folder));
        return;
      case "accept-folders":
        change("The folders were not accepted", () =>
          commands.skillLevelsConfirm(plane, fix.folders),
        );
        return;
      case "rename": {
        const skill = (studio?.skills ?? []).find(
          (row) =>
            row.name === fix.name &&
            row.level === fix.level &&
            row.local === fix.local &&
            row.owner === null,
        );
        if (skill === undefined) return go({ page: "library", scope });
        go({ page: "library", scope, skill: skillRowId(skill) });
        const level = levelOf(skill, scope);
        if (level !== null) setDoing({ what: "rename", skill, level });
        return;
      }
      case "open-text": {
        // The plane's own skill whose lint Needs you holds (#3780): its Text tab, in Edit.
        const skill = (studio?.skills ?? []).find(
          (row) =>
            row.name === fix.name &&
            row.level === fix.level &&
            row.local === fix.local &&
            row.owner === null,
        );
        if (skill === undefined) return go({ page: "library", scope });
        const place: StudioPlace = {
          page: "library",
          scope,
          skill: skillRowId(skill),
          tab: "text",
        };
        go(place);
        const level = levelOf(skill, scope);
        if (level !== null) edits.open(skill, level, place);
        return;
      }
      case "harness": {
        // The program's own skill the item is about, chosen beside the list with its switch.
        const program = (studio?.harnesses ?? []).find((harness) =>
          harness.skills.some((skill) => skill.name === one.title),
        );
        return go({
          page: "harness",
          scope,
          ...(program === undefined
            ? {}
            : { skill: harnessSkillNamed(program.harness, one.title) }),
        });
      }
      case "library":
        return go({ page: "library", scope });
      // A stopped grade's scorecard, where Resume shows its plan (#5718): a draft's on Drafts.
      case "open-grade": {
        if (fix.draft !== null)
          return go({
            page: "drafts",
            scope,
            item: fix.draft,
            grading: { at: "scorecard", grade: fix.grade },
          });
        const its = (studio?.skills ?? []).find((skill) => skill.name === fix.name);
        return go({
          page: "library",
          scope,
          ...(its === undefined
            ? {}
            : {
                skill: skillRowId(its),
                tab: "grades" as const,
                grading: { at: "scorecard" as const, grade: fix.grade },
              }),
        });
      }
      case "unpin":
        change("The pin was not removed", () => commands.skillPin(plane, fix.by, fix.name, false));
        return;
      case "move-skills":
        moveSkills(fix.fix);
        return;
      case "leave-old-keys":
        leaveOldKeys();
        return;
      case "remove-old-keys":
        // Each file's change is held for the person to apply in its own tab; nothing is
        // written before.
        setBusy(true);
        void proposeOldKeysRemoval(plane)
          .then((answer) => {
            if (answer.status === "error")
              setSaid({ tone: "trouble", label: "Nothing was proposed", text: answer.error });
          })
          .catch((err: unknown) =>
            setSaid({ tone: "trouble", label: "Nothing was proposed", text: String(err) }),
          )
          .finally(() => {
            setBusy(false);
            setDone((n) => n + 1);
          });
        return;
    }
  };
  // --- What each page holds ----------------------------------------------------------------

  // What needs the person, as the core works it out (#3689): the count and the page alike.
  const needs = studio?.needs ?? [];
  const needing = needs.length;
  const pages: ViewPage[] = [
    { id: "library", label: STUDIO_PAGE_NAMES.library },
    ...(needing > 0
      ? [
          {
            id: "needs",
            label: STUDIO_PAGE_NAMES.needs,
            count: needing,
            waiting: true,
            countSaid: `${needing} need you`,
          },
        ]
      : []),
    // Drafts stays while it is the page shown, so accepting or discarding its last draft never
    // takes the person to another page (S9).
    ...(drafts.length > 0 || at.page === "drafts"
      ? [
          {
            id: "drafts",
            label: STUDIO_PAGE_NAMES.drafts,
            count: drafts.length,
            countSaid: counted(drafts.length, "draft", "drafts"),
          },
        ]
      : []),
    { id: "sources", label: STUDIO_PAGE_NAMES.sources },
    {
      id: "deleted",
      label: STUDIO_PAGE_NAMES.deleted,
      count: deleted.length,
      countSaid: counted(deleted.length, "deleted skill", "deleted skills"),
    },
    { id: "harness", label: STUDIO_PAGE_NAMES.harness, startsGroup: true },
    { id: "routing", label: STUDIO_PAGE_NAMES.routing },
  ];
  // A page that holds nothing now (Needs you, Drafts) is not in the navigation: Library instead.
  const page: StudioPage = pages.some((one) => one.id === at.page) ? at.page : "library";
  const skills = studio?.skills ?? [];
  // Select (#5332) belongs to the page and the scope it was pressed on: anywhere else it is off.
  const selectedHere =
    selected !== undefined && selected.page === page && selected.scope === key
      ? selected
      : undefined;
  const sel = selectedHere?.sel;
  // Left for another page or scope, Select ends: back there, it is off (#5332).
  if (selected !== undefined && selectedHere === undefined) setSelected(undefined);
  const setSel = (next: (was: Selecting) => Selecting) =>
    setSelected((was) => (was === undefined ? was : { ...was, sel: next(was.sel) }));
  const selectOn = (on: "library" | "deleted") =>
    setSelected({ page: on, scope: key, sel: { keys: new Set(), only: false } });
  /** **Make room** (#5355): the Library's Select, least used first, nothing ticked. */
  const makeRoom = () => {
    const library: StudioPlace = { page: "library", scope };
    edits.leaveFor(library, () => {
      setDoing(undefined);
      setNeed(undefined);
      walked.go(library);
      setSelected({
        page: "library",
        scope: key,
        sel: { keys: new Set(), only: false, room: true },
      });
    });
  };
  const selectFor: SelectFor = { scope, workspace, pinner: pinnerOf(scope) };
  /** A change Select asked for: once it is made, Select ends, and its Undo is offered (#5332). */
  const changeThenEnd: Change = (label, run, then, refusedIn) =>
    change(
      label,
      run,
      async (notes) => {
        const said = then === undefined ? undefined : await then(notes);
        // An export the person did not place wrote nothing: Select stays as it was.
        if (then === undefined || said !== undefined) setSelected(undefined);
        return said;
      },
      refusedIn,
    );
  const chosen =
    page === "library" && at.skill !== undefined
      ? (skills.find((skill) => skillRowId(skill) === at.skill) ??
        // A skill renamed, shared or moved has a new row: the one of its name is it.
        skills.find((skill) => skill.name === skillOfRowId(at.skill ?? "")))
      : undefined;
  // A scorecard and a grade's chat read by the grade alone, so they draw for a copy this scope
  // cannot grade, or lists no row of, too: they say its level, and the studio goes there
  // (#3978).
  const gradingName =
    page !== "library" || at.grading === undefined
      ? undefined
      : (chosen?.name ?? (at.skill === undefined ? undefined : skillOfRowId(at.skill)));
  // A grading page under the chosen skill (S6) that runs a grade is the page of a skill this
  // studio can grade.
  const gradingLevel =
    chosen !== undefined && at.grading !== undefined ? levelOf(chosen, scope) : null;
  const gradingDrawn =
    at.grading !== undefined &&
    gradingName !== undefined &&
    gradingName !== "" &&
    (gradingLevel !== null || at.grading.at === "scorecard" || at.grading.at === "chat");
  // The project's, each workspace's and the persona's this studio shows (SK-32).
  const levels = studio === undefined ? [] : levelsFor(studio.levels, scope);
  const start = levelFrom(scope, levels);

  const picker = (
    <StudioWhosePicker
      scope={scope}
      whose={[
        AT_THE_ROOT,
        ...(studio?.workspaces ?? []).map(inWorkspace),
        // The workspace shown is always among them, while its skills are still being read too.
        ...(scope.at === "workspace" && !(studio?.workspaces ?? []).includes(scope.name)
          ? [startedIn(scope, undefined)]
          : []),
      ]}
      personas={studio?.personas ?? []}
      places={studio?.places ?? []}
      onScope={(next) => go({ page, scope: next })}
    />
  );
  const controls = (
    <>
      {picker}
      <Button
        size="sm"
        icon={<Plus aria-hidden="true" />}
        isDisabled={studio === undefined}
        unavailable={doing?.what === "new"}
        onPress={() => edits.leave(() => setDoing({ what: "new" }))}
      >
        {NEW_SKILL_MENU}
      </Button>
    </>
  );
  /** A chat's draft, asked for where drafts are listed: the Drafts page. The Library's way to it
   *  is New skill…'s Ask a chat to draft it (#3684), which asks what the skill should do first, so
   *  the Library's tools keep to search and chips (#4041, prototype S2). */
  const draftAsk = (
    <Button
      size="sm"
      icon={<MessageSquarePlus aria-hidden="true" />}
      isDisabled={studio === undefined}
      onPress={() => studio !== undefined && askDraft(plane, scope, studio.levels)}
    >
      {studio === undefined
        ? DRAFT_WITH_A_CHAT
        : askAChat(draftLevel(scope, studio.levels), "draft a skill", plane)}
    </Button>
  );
  // What is chosen on Harness skills (#3692): a program's own skill, by its place's id.
  const groups =
    page === "harness"
      ? harnessGroups(
          studio?.harnesses ?? [],
          studio?.not_supported ?? [],
          cloneChosen(studio, where)?.clone,
        )
      : [];
  const harnessRow = page === "harness" ? harnessRowAt(groups, at.skill) : undefined;
  // What is chosen on Routing: a chat's start, by its number.
  const routedChat =
    page === "routing"
      ? studio?.router?.chats.find((one) => routedChatId(one.session) === at.skill)
      : undefined;
  // Or a router's grade's scorecard, or one of its chats (#3617).
  const routerGrade = page === "routing" ? routerGradeOfItem(at.item) : undefined;
  // Or its grade plan, or a grade of it running (#4222), as a skill's grading pages are named.
  const routerPlan = page === "routing" && at.item === ROUTER_GRADE_PLAN;
  const routerGrading = page === "routing" ? routerGradingOfItem(at.item) : undefined;
  const itemName = routerPlan
    ? gradingPath({ at: "plan" })[0].label
    : routerGrading !== undefined
      ? gradingPath({ at: "running", grade: routerGrading })[0].label
      : routerGrade !== undefined
        ? routerGrade.chat === undefined
          ? "Grade"
          : "Grade's chat"
        : harnessRow !== undefined
          ? harnessRow.kind === "not-supported"
            ? harnessRow.one.title
            : harnessRow.kind === "none"
              ? harnessRow.title
              : harnessRow.skill.name
          : routedChat === undefined
            ? undefined
            : `Chat ${routedChat.session}`;
  const inSources = page === "sources" ? at.sources : undefined;
  const draftGraded = page === "drafts" ? drafts.find((one) => one.id === at.item) : undefined;
  const path: Crumb[] = [
    { id: page, label: STUDIO_PAGE_NAMES[page] },
    ...(chosen !== undefined
      ? [{ id: "skill", label: chosen.name }]
      : gradingDrawn && gradingName !== undefined
        ? [{ id: "skill", label: gradingName }]
        : []),
    ...(itemName === undefined ? [] : [{ id: "item", label: itemName }]),
    ...((chosen !== undefined || gradingDrawn) && at.tab !== undefined && at.tab !== "overview"
      ? [{ id: "tab", label: SKILL_PAGE_TAB_NAMES[at.tab] }]
      : []),
    ...((chosen !== undefined || gradingDrawn) && at.grading !== undefined
      ? gradingPath(at.grading)
      : []),
    ...(page === "drafts" && draftGraded !== undefined && at.grading !== undefined
      ? [{ id: "draft", label: draftGraded.name }, ...gradingPath(at.grading)]
      : []),
    ...(inSources === undefined ? [] : sourcesPath(inSources)),
    ...(chosen !== undefined && at.publishing !== undefined
      ? [{ id: "publishing", label: "Publish to a source" }]
      : []),
    // A change in progress is a dialog, which is no place; the editor is.
    ...(edits.editing !== undefined ? [{ id: "doing", label: "Edit" }] : []),
  ];
  const restoring = said?.restore;
  const undoing = said?.undo;
  const notice = said !== undefined && (
    <Notice
      cause="skill-change"
      tone={said.tone}
      label={said.label}
      fixes={
        restoring !== undefined
          ? [{ label: "Bring it back", onPress: () => bringBack(restoring) }]
          : undoing !== undefined
            ? [{ label: "Undo", onPress: undoing, busy }]
            : undefined
      }
      onDismiss={() => setSaid(undefined)}
    >
      {said.text}
    </Notice>
  );
  const bar = (
    <>
      <ViewBar
        history={history}
        path={path}
        onGo={(crumb, step) => {
          if (step === 0) go({ page, scope });
          else if (crumb.id === "skill")
            edits.leave(() => {
              setDoing(undefined);
              walked.replace({
                page,
                scope,
                ...(at.skill === undefined ? {} : { skill: at.skill }),
              });
            });
          else if (crumb.id === "draft") grading(undefined, "back");
          else if (crumb.id === "tab") {
            setDoing(undefined);
            edits.stop();
            if (at.publishing !== undefined) go({ ...at, publishing: undefined });
            if (at.grading !== undefined) grading(undefined, "go");
          } else if ((crumb.id === "source" || crumb.id === "choose") && inSources !== undefined)
            go({
              page,
              scope,
              sources: { at: crumb.id, source: inSources.source, label: inSources.label },
            });
          else if (at.grading !== undefined) {
            const to = gradingCrumbTo(at.grading, crumb.id);
            if (to !== undefined) grading(to, "back");
          }
        }}
      >
        {controls}
      </ViewBar>
      {notice}
    </>
  );

  /** The list pane of a page that is not Library: its heading, its lead line, what it holds. */
  const pageList = (lead: string, body: ReactNode, tools?: ReactNode, action?: ReactNode) => (
    <>
      <ViewListHead title={STUDIO_PAGE_NAMES[page]} lead={lead} action={action}>
        {tools !== undefined && <div className="skill-library-tools">{tools}</div>}
      </ViewListHead>
      <div className="skill-studio-page">{body}</div>
    </>
  );
  const reading = studio === undefined && refused === undefined;
  const notRead = refused !== undefined && (
    <NotRead
      what="this project's skills"
      why={refused}
      onAgain={() => setAsked((n) => n + 1)}
      testid="skill-studio-refused"
      variant="page"
    />
  );
  const held = (body: () => ReactNode) =>
    notRead ||
    (reading ? (
      <ReadingRows what="the project's skills" rows={5} testid="skill-studio-reading" />
    ) : (
      body()
    ));

  let list: ReactNode;
  let item: ReactNode;
  /** What ⌘A takes while Select is on: the page's to say. */
  let selectAll: (() => void) | undefined;
  /** An item other than a skill is chosen on its page (a draft): narrow, it is drawn alone. */
  let itemChosen = false;
  if (page === "library") {
    const matched = skills.filter(
      (skill) =>
        chipsKeep(skill, chips) &&
        searchKeeps(skill, query) &&
        (fromSource === "" || skill.source_label === fromSource),
    );
    // "3 not shown" pressed: the list shows only what is chosen, whatever else is typed.
    const shown =
      sel?.only === true ? skills.filter((skill) => sel.keys.has(skillRowId(skill))) : matched;
    const sourceLabels = sourcesOf(skills);
    // The first row of a name is the copy the chat gets, or its only copy; each row after it is
    // a copy that one hides. Counted in the core's order, before the built-ins go to the end.
    const seen = new Map<string, number>();
    const testids = new Map(
      shown.map((skill) => {
        const before = seen.get(skill.name) ?? 0;
        seen.set(skill.name, before + 1);
        const said = before === 0 ? `skill-${skill.name}` : `skill-${skill.name}-hidden-${before}`;
        return [skillRowId(skill), said];
      }),
    );
    // **Built-in skills fold into one quiet line at the end** (S12), unless the Built-in chip
    // asks for them alone; a built-in that needs the person, clashes or is searched for stands
    // out of the fold.
    // Make room (#5355): the least used in the last 30 days first, once their runs are read.
    const roomUses = sel?.room === true ? uses : undefined;
    const ordered = (rows: readonly StudioSkill[]) =>
      roomUses === undefined ? rows : leastUsedFirst(rows, (skill) => skill.name, roomUses);
    const own = ordered(shown.filter((skill) => skill.level !== "built-in"));
    const builtIns = shown.filter((skill) => skill.level === "built-in");
    const foldsBuiltIns = !chips.has("built-in");
    const row = (skill: StudioSkill) => {
      const mark = markOf(skill);
      return (
        <ListRow
          key={skillRowId(skill)}
          id={skillRowId(skill)}
          textValue={skill.name}
          data-testid={testids.get(skillRowId(skill))}
          data-row={skillRowId(skill)}
        >
          {sel !== undefined && (
            <RowLead>
              <Checkbox slot="selection" aria-label={`Select ${skill.name}, ${skill.label}`} />
            </RowLead>
          )}
          <RowLabel>{skill.name}</RowLabel>
          <RowTrail>
            {skill.source_label !== null && (
              <SourceTag label={skill.source_label} onPress={setFromSource} />
            )}
            <Badge>{skill.label}</Badge>
            {mark !== undefined && <Badge variant={mark.variant}>{mark.said}</Badge>}
            {roomUses !== undefined && skill.level !== "built-in" && (
              <Badge data-testid="skill-uses">{usesSaid(roomUses.get(skill.name))}</Badge>
            )}
          </RowTrail>
          {/* A reason cut short reads whole in the row's tooltip (#4711). */}
          <RowBelow clamp={1} tipWhenCut={skill.left_out !== null}>
            {lineOf(skill)}
          </RowBelow>
        </ListRow>
      );
    };
    const filtering = query.trim() !== "" || chips.size > 0 || fromSource !== "";
    const standsOut = (skill: StudioSkill) =>
      builtInStandsOut(skill, studio, {
        query,
        chosen: chosen === undefined || sel !== undefined ? undefined : skillRowId(chosen),
      });
    // What the list draws, a screen at a time or not yet: what Select calls shown (#5332). A
    // built-in folded away is not.
    // Read only while Select is on: off, it costs the Library nothing (#4351).
    const inTheList =
      sel === undefined
        ? new Set<string>()
        : new Set(
            [
              ...own,
              ...(foldsBuiltIns && builtInsFolded ? builtIns.filter(standsOut) : builtIns),
            ].map(skillRowId),
          );
    selectAll = () =>
      setSel((was) => ({ ...was, keys: new Set([...was.keys, ...shown.map(skillRowId)]) }));
    const chosenRows =
      sel === undefined
        ? []
        : // In the list's order: Make room's, least used first (#5355).
          ordered(skills)
            .filter((skill) => sel.keys.has(skillRowId(skill)))
            .map((skill) => ({ key: skillRowId(skill), skill }));
    list = (
      <>
        <ViewListHead
          title={STUDIO_PAGE_NAMES.library}
          action={
            <Button
              size="sm"
              data-testid="skill-library-select"
              isDisabled={studio === undefined || skills.length === 0}
              onPress={() =>
                edits.leave(() => {
                  setDoing(undefined);
                  if (sel === undefined) selectOn("library");
                  else setSelected(undefined);
                })
              }
            >
              {sel === undefined ? "Select" : "Done"}
            </Button>
          }
          lead={
            sel?.room === true
              ? MAKE_ROOM_LEAD
              : `Every skill ${lowerFirst(scopeChat(scope))} can get, and why any other is left out.${persona === null ? "" : " A persona brings its skills into every workspace."}`
          }
        >
          <div className="skill-library-tools">
            <TextField
              type="search"
              size="sm"
              icon={<Search aria-hidden="true" />}
              aria-label="Search skills"
              placeholder="Search skills"
              keepsFocus="skill-library-search"
              value={query}
              onChange={(typed) => {
                setQuery(typed);
                // What is typed asks the list again: it shows what matches, not only the chosen.
                if (sel?.only === true) setSel((was) => ({ ...was, only: false }));
              }}
            />
            <Choice
              ids={{ id: `skill-library-chips-${tab}`, label: "Show only" }}
              kind="chips"
              options={CHIPS}
              checked={chips}
              onCheckedChange={(value, ticked) =>
                setChips((was) => {
                  const next = new Set(was);
                  if (ticked) next.add(value as Chip);
                  else next.delete(value as Chip);
                  return next;
                })
              }
            />
            {(sourceLabels.length > 0 || fromSource !== "") && (
              <Select
                size="sm"
                aria-label="Source"
                data-testid="skill-library-source"
                value={fromSource}
                options={[
                  { value: "", label: "Every source" },
                  ...[...new Set([...sourceLabels, ...(fromSource === "" ? [] : [fromSource])])]
                    .sort()
                    .map((one) => ({ value: one, label: one })),
                ]}
                onValueChange={setFromSource}
              />
            )}
            {persona !== null && studio !== undefined && (
              /* The persona's own skills list (#2768): every skill choice is the studio's. A name
                 the studio lists has Add on its page; this takes one it does not. */
              <PersonaSkillAdd
                plane={plane}
                persona={persona}
                known={studio.skills.filter((skill) => !skill.named).map((skill) => skill.written)}
                onChanged={() => setDone((n) => n + 1)}
              />
            )}
          </div>
        </ViewListHead>
        {held(() => (
          <>
            {shown.length === 0 && skills.length > 0 ? (
              <EmptyState
                headline={
                  query.trim() === ""
                    ? "No skill is left by these filters"
                    : `No skill matches “${query.trim()}”`
                }
                body="Skills that match what is typed and the chips ticked are listed here."
                testid="skill-library-none"
                action={
                  filtering && (
                    <Button
                      onPress={() => {
                        setQuery("");
                        setChips(new Set());
                        setFromSource("");
                      }}
                    >
                      Show every skill
                    </Button>
                  )
                }
              />
            ) : skills.length === 0 ? (
              <EmptyState
                headline="No skill reaches these chats yet"
                body="Every skill these chats can get is listed here, with why any other is left out."
                testid="skill-library-empty"
                action={<Button onPress={() => setDoing({ what: "new" })}>{NEW_SKILL_MENU}</Button>}
              />
            ) : (
              <List
                aria-label="Skills"
                className="skill-library"
                {...(sel === undefined
                  ? {
                      selectionMode: "single" as const,
                      disallowEmptySelection: true,
                      selectedKeys:
                        chosen === undefined ? new Set() : new Set([skillRowId(chosen)]),
                      onSelectionChange: (keys: Selection) => {
                        const [first] = keys === "all" ? [] : [...keys];
                        if (first === undefined) return;
                        go({ page: "library", scope, skill: String(first) });
                      },
                    }
                  : {
                      // Select (#5332): what is chosen stays chosen across searches, and ⌘A
                      // takes every skill the search and the filters keep, drawn or not.
                      selectionMode: "multiple" as const,
                      selectedKeys: sel.keys,
                      onSelectionChange: (keys: Selection) =>
                        setSel((was) => ({
                          ...was,
                          keys:
                            keys === "all"
                              ? new Set([...was.keys, ...shown.map(skillRowId)])
                              : new Set([...keys].map(String)),
                        })),
                      onEscape: () => setSelected(undefined),
                    })}
              >
                <LibraryRows
                  key={key}
                  rows={own}
                  row={row}
                  chosen={
                    chosen === undefined || sel !== undefined ? undefined : skillRowId(chosen)
                  }
                />
                {foldsBuiltIns ? (
                  <ListRun
                    id={BUILT_IN_RUN}
                    items={builtIns}
                    folded={builtInsFolded}
                    onFoldedChange={setBuiltInsFolded}
                    standsOut={standsOut}
                    says={(count) => counted(count, "built-in skill", "built-in skills")}
                    mark={<Sparkle aria-hidden="true" />}
                    closing={{
                      says: BUILT_IN_FIXED,
                      children: (
                        <Button
                          size="sm"
                          variant="ghost"
                          unavailable={busy}
                          onPress={() => setCopying({})}
                        >
                          {`${MAKE_MY_OWN_COPY}…`}
                        </Button>
                      ),
                    }}
                  >
                    {row}
                  </ListRun>
                ) : (
                  builtIns.map(row)
                )}
              </List>
            )}
          </>
        ))}
      </>
    );
    const acting = sel?.acting;
    // Grade's reach (#5356) and Review updates' (#5354), each worked out only while its review
    // is open; any other act is a set's change.
    const setAct = acting === "grade" || acting === "update" ? undefined : acting;
    const grades =
      acting === "grade"
        ? reachOf(
            "grade",
            chosenRows.map((one) => one.skill),
            selectFor,
          )
        : undefined;
    const updating =
      acting === "update"
        ? reachOf(
            acting,
            chosenRows.map((one) => one.skill),
            selectFor,
          )
        : undefined;
    item =
      resuming !== undefined ? (
        <GradeSetReview
          key={`resume:${resuming.join(",")}`}
          plane={plane}
          members={[]}
          stays={[]}
          resume={resuming}
          onCancel={() => setResuming(undefined)}
          onStarted={(batch) => {
            setResuming(undefined);
            setGradesShown(batch);
          }}
        />
      ) : gradesShown !== undefined ? (
        <GradesRunningPage
          key={gradesShown}
          plane={plane}
          batch={gradesShown}
          onBack={() => setGradesShown(undefined)}
          onResume={(stopped) => {
            setGradesShown(undefined);
            setResuming(stopped);
          }}
          onOpen={(one) => {
            const its = skills.find((skill) => {
              const level = skill.name === one.name ? levelOf(skill, scope) : null;
              return level !== null && sameLevel(level, one.level);
            });
            if (its === undefined) return;
            setGradesShown(undefined);
            go({
              page: "library",
              scope,
              skill: skillRowId(its),
              tab: "grades",
              ...(one.grade !== null && one.state.state === "ended"
                ? { grading: { at: "scorecard" as const, grade: one.grade } }
                : {}),
            });
          }}
        />
      ) : sel !== undefined && grades !== undefined ? (
        <GradeSetReview
          plane={plane}
          members={grades.will}
          stays={grades.stays}
          onCancel={() => setSel((was) => ({ ...was, acting: undefined }))}
          onStarted={(batch) => {
            // Select ends once its action is under way, as after any other (#5332).
            setSelected(undefined);
            setGradesShown(batch);
          }}
        />
      ) : sel !== undefined && updating !== undefined ? (
        <SetUpdateReviewPage
          key="update"
          plane={plane}
          title={`Review updates for ${counted(chosenRows.length, "skill", "skills")}`}
          members={updating.will}
          stays={updating.stays}
          busy={busy}
          onCancel={() => setSel((was) => ({ ...was, acting: undefined }))}
          onApply={(updates) =>
            applySetUpdate({ plane, updates, change: changeThenEnd, undo: change })
          }
        />
      ) : sel !== undefined && setAct !== undefined ? (
        <SelectReviewPage
          key={setAct}
          plane={plane}
          act={setAct}
          reach={reachOf(
            setAct,
            chosenRows.map((one) => one.skill),
            selectFor,
          )}
          workspace={workspace}
          levels={levels}
          workspaces={studio?.workspaces ?? []}
          busy={busy}
          onCancel={() => setSel((was) => ({ ...was, acting: undefined }))}
          onApply={({ members, to, grant, zip }) =>
            applySet({
              plane,
              act: setAct,
              members,
              from: null,
              removes: null,
              workspace,
              by: selectFor.pinner,
              to,
              grant,
              zip,
              change: changeThenEnd,
              undo: change,
            })
          }
        />
      ) : sel !== undefined ? (
        <SelectionPage
          room={sel.room === true}
          chosen={chosenRows}
          notShown={new Set(chosenRows.map((one) => one.key).filter((one) => !inTheList.has(one)))}
          only={sel.only}
          at={selectFor}
          busy={busy}
          onAct={(act) => setSel((was) => ({ ...was, acting: act }))}
          onOut={(out) =>
            setSel((was) => ({ ...was, keys: new Set([...was.keys].filter((one) => one !== out)) }))
          }
          onClear={() => setSel(() => ({ keys: new Set(), only: false }))}
          onOnly={() => setSel((was) => ({ ...was, only: !was.only }))}
        />
      ) : gradingDrawn && at.grading !== undefined && gradingName !== undefined ? (
        <GradingPage
          // A page of each kind and grade, by the skill's name: a row found or pinned once the
          // studio is read reads nothing anew.
          key={`${gradingName}:${at.grading.at}:${"grade" in at.grading ? at.grading.grade : ""}`}
          plane={plane}
          name={gradingName}
          level={gradingLevel}
          grading={at.grading}
          changed={changed + done}
          onGrading={grading}
          onGradedAt={gradedAt}
        />
      ) : chosen !== undefined && at.publishing !== undefined ? (
        <SkillPublishPage
          key={`${skillRowId(chosen)}:publish`}
          plane={plane}
          name={chosen.name}
          level={at.publishing}
          onCancel={() => {
            go({ ...at, publishing: undefined });
          }}
          onExport={() => {
            if (at.publishing !== undefined)
              setDoing({ what: "export", skill: chosen, level: at.publishing });
          }}
          // The move ends this review: its level is another, so publishing starts again from there.
          onMove={() => {
            const from = at.publishing;
            if (from === undefined) return;
            go({ ...at, publishing: undefined });
            setDoing({ what: "move", skill: chosen, from });
          }}
          onSources={() => go({ page: "sources", scope })}
        />
      ) : chosen !== undefined && studio !== undefined ? (
        <SkillPage
          key={skillRowId(chosen)}
          plane={plane}
          studio={studio}
          skill={chosen}
          scope={scope}
          inPlaces={placesOf(
            // As read: its marks at the root beside each clone's.
            asRead?.skills.find((one) => skillRowId(one) === skillRowId(chosen)) ?? chosen,
            studio.places,
          )}
          drafts={drafts}
          tab={at.tab ?? "overview"}
          run={at.run}
          busy={busy}
          changed={changed + done}
          change={change}
          doing={edits.editor !== undefined ? { what: "edit", drawn: edits.editor } : undefined}
          unsaved={edits.unsaved}
          onTab={(tab) => history.replace({ ...at, tab })}
          onGo={(to, item) => go({ page: to, scope, ...(item === undefined ? {} : { item }) })}
          onEdit={(level) =>
            edits.leave(() => {
              // Edit takes the place of a change in progress (Rename, Move, Delete).
              setDoing(undefined);
              edits.open(chosen, level);
            })
          }
          onStopEditing={edits.stop}
          onRename={(level) =>
            edits.leave(() => setDoing({ what: "rename", skill: chosen, level }))
          }
          onMove={(level) =>
            edits.leave(() => setDoing({ what: "move", skill: chosen, from: level }))
          }
          onDelete={(level) =>
            edits.leave(() => setDoing({ what: "delete", skill: chosen, level }))
          }
          onPublish={(level) => edits.leave(() => go({ ...at, publishing: level }))}
          onExport={(level) =>
            edits.leave(() => setDoing({ what: "export", skill: chosen, level }))
          }
          onPersona={personaSkill}
          onCopy={() => setCopying({ from: chosen.name })}
          offerFor={offerFor}
          onPress={onPress}
          onOpenView={onOpenView}
          onGrading={grading}
        />
      ) : (
        <EmptyState
          headline="Pick a skill"
          body="What it does, who gets it and what can be changed open here."
          testid="skill-studio-unpicked"
        />
      );
  } else if (page === "needs") {
    // The item a way in named (R-357's Accept the folders), until the person chooses another.
    const chosen = need ?? at.item;
    const shown = needShown(needs, chosen);
    list = pageList(
      NEEDS_YOU_LEAD,
      held(() => (
        <NeedsYouList
          needs={needs}
          chosen={needs.some((one) => one.id === chosen) ? chosen : undefined}
          onChoose={(id) => setNeed(id)}
        />
      )),
    );
    item =
      shown === undefined ? undefined : (
        <NeedsYouItem need={shown} busy={busy} onFix={fixNeed} onLeave={leaveOldKeys} />
      );
  } else if (page === "drafts") {
    /* A chat's drafts (S9, #3690; SK-9, #2772): the list, and the draft chosen beside it. */
    const draftLevel = (draft: SkillDraft) => labelOf(studio?.levels ?? [], draft.level);
    const draft = drafts.find((one) => one.id === at.item);
    const none = draftsRead !== undefined && drafts.length === 0;
    list = pageList(
      "Skills a chat drafted for you. Try one, then accept it into the project or discard it.",
      draftsRead === undefined
        ? held(() => (
            <ReadingRows what="the project's skills" rows={5} testid="skill-studio-reading" />
          ))
        : held(() =>
            none ? (
              <EmptyState
                headline="No drafts"
                body="Ask a chat to draft a skill, and what it writes waits here for you to try."
                testid="skill-drafts-none"
                action={draftAsk}
              />
            ) : (
              <DraftsList
                drafts={drafts}
                labelOf={draftLevel}
                chosen={draft?.id}
                onChoose={(id) => go({ page: "drafts", scope, item: id })}
              />
            ),
          ),
      none ? undefined : draftAsk,
    );
    itemChosen = draft !== undefined;
    item =
      draft !== undefined && at.grading !== undefined ? (
        <GradingPage
          key={`${draft.id}:${at.grading.at}:${"grade" in at.grading ? at.grading.grade : ""}`}
          plane={plane}
          name={draft.name}
          level={draft.level}
          grading={at.grading}
          changed={changed + done}
          onGrading={grading}
          draft={draft.id}
        />
      ) : draft !== undefined ? (
        <DraftPage
          key={draft.id}
          plane={plane}
          draft={draft}
          label={draftLevel(draft)}
          local={draft.level.local}
          busy={busy}
          changed={changed + done}
          onGrading={grading}
          onBack={() => go({ page: "drafts", scope })}
          onAccept={(one) =>
            change(
              "The draft was not accepted",
              () => commands.skillDraftAccept(plane, one.id),
              // The skill it made, or changed, in the Library of chats that get it: accepted,
              // it is no draft now. A workspace's or a persona's is not the root's.
              async () => {
                go({
                  page: "library",
                  scope: scopeListing(one.level, scope),
                  skill: skillRowNamed(one.name),
                });
                return undefined;
              },
            )
          }
          onDiscard={(one) =>
            change(
              "The draft was not discarded",
              () => commands.skillDraftReject(plane, one.id).then(answered),
              async () => {
                go({ page: "drafts", scope });
                return {
                  tone: "news",
                  label: "Draft discarded",
                  text: `${one.name} is discarded.`,
                };
              },
            )
          }
        />
      ) : none ? undefined : (
        <EmptyState
          headline="Pick a draft"
          body="What it writes, Try it, and Accept or Discard open here."
          testid="skill-drafts-unpicked"
        />
      );
  } else if (page === "sources") {
    // Sources and the pages inside it (#3687): each heads itself, as a source's page and the
    // reviews name what they are about, not the page they are on.
    list = held(() => (
      <SkillSourcesPage
        plane={plane}
        at={at.sources}
        onGo={(sources) => go({ page: "sources", scope, ...(sources && { sources }) })}
        stillAt={(sources) => edits.isAt({ page: "sources", scope, ...(sources && { sources }) })}
        onOpenSkill={(name) => go({ page: "library", scope, skill: skillRowNamed(name) })}
        levels={levels}
        workspaces={studio?.workspaces ?? []}
        start={start}
        busy={busy}
        change={change}
        changed={changed + done}
        workspace={workspace}
        room={
          studio?.router?.budget === undefined
            ? undefined
            : { workspace, persona, budget: studio.router.budget, onMakeRoom: makeRoom }
        }
      />
    ));
  } else if (page === "deleted") {
    /* Deleted (S9, #3691): the skills deleted in the last 30 days, and the one chosen beside. */
    const one = sel === undefined ? deleted.find((each) => each.id === at.item) : undefined;
    const ticked = sel === undefined ? [] : deleted.filter((each) => sel.keys.has(each.id));
    selectAll = () => setSel((was) => ({ ...was, keys: new Set(deleted.map((each) => each.id)) }));
    list = pageList(
      "Skills deleted in the last 30 days. Bring one back and chats started after that get it again.",
      held(() =>
        deleted.length === 0 ? (
          <EmptyState
            headline="Nothing deleted in the last 30 days."
            body="A skill you delete waits here for 30 days, to be brought back."
            testid="skill-deleted-none"
            action={<Button onPress={() => go({ page: "library", scope })}>Go to Library</Button>}
          />
        ) : (
          <DeletedList
            deleted={deleted}
            chosen={one?.id}
            busy={busy}
            selecting={
              sel === undefined
                ? undefined
                : {
                    keys: sel.keys,
                    onChange: (keys) => setSel((was) => ({ ...was, keys })),
                    onEscape: () => setSelected(undefined),
                  }
            }
            onChoose={(id) => go({ page: "deleted", scope, item: id })}
            onBringAllBack={bringAllBack}
          />
        ),
      ),
      undefined,
      deleted.length === 0 ? undefined : (
        <Button
          size="sm"
          data-testid="skill-deleted-select"
          onPress={() => (sel === undefined ? selectOn("deleted") : setSelected(undefined))}
        >
          {sel === undefined ? "Select" : "Done"}
        </Button>
      ),
    );
    itemChosen = one !== undefined;
    const deletedAct = selectedHere?.deletedAct;
    item =
      sel !== undefined && deletedAct !== undefined ? (
        <DeletedSetReview
          key={deletedAct}
          act={deletedAct}
          chosen={ticked}
          busy={busy}
          onCancel={() =>
            setSelected((was) => (was === undefined ? was : { ...was, deletedAct: undefined }))
          }
          onApply={(going, under) =>
            deletedAct === "delete-now"
              ? deleteNow(going, changeThenEnd)
              : bringSetBack(going, selectedHere?.from ?? null, changeThenEnd, under)
          }
        />
      ) : sel !== undefined ? (
        <DeletedSelectionPage
          chosen={ticked}
          busy={busy}
          onAct={(act) =>
            setSelected((was) => (was === undefined ? was : { ...was, deletedAct: act }))
          }
          onOut={(out) =>
            setSel((was) => ({ ...was, keys: new Set([...was.keys].filter((id) => id !== out)) }))
          }
          onClear={() => setSel(() => ({ keys: new Set(), only: false }))}
        />
      ) : one !== undefined ? (
        <DeletedPage
          key={one.id}
          plane={plane}
          deleted={one}
          busy={busy}
          onBringBack={(it, under) => bringBack(it.id, under ?? null)}
        />
      ) : deleted.length === 0 ? undefined : (
        <EmptyState
          headline="Pick a deleted skill"
          body="How long it can be brought back, Bring back and its last text open here."
          testid="skill-deleted-unpicked"
        />
      );
  } else if (page === "harness") {
    const row = harnessRow;
    list = pageList(
      "The skills each program finds itself: your own, a repo's and a plugin's. You can switch your own and a repo's for these chats; a plugin's come and go with the plugin, which its program turns on or off.",
      held(() => (
        <HarnessList
          groups={groups}
          chosen={row}
          onChoose={(id) => go({ page: "harness", scope, skill: id })}
        />
      )),
    );
    item =
      studio === undefined ? undefined : (
        <HarnessItem
          key={row?.id}
          plane={plane}
          workspace={workspace}
          row={row}
          onSwitched={() => setSwitched((n) => n + 1)}
        />
      );
  } else {
    const router = studio?.router ?? null;
    const chats = router?.chats ?? [];
    const chat = routedChat;
    const by: SkillPinner | null = pinnerOf(scope);
    list = pageList(
      "When a chat's list of skills is over its budget, a router decides which it sees. The router is asked at a chat's start.",
      held(() =>
        router === null ? null : (
          <>
            <RoutingFacts
              plane={plane}
              router={router}
              by={by}
              persona={persona}
              busy={busy}
              onChoose={(whose, chosen, text) =>
                change(
                  "The router was not changed",
                  () => commands.skillRouterChoose(plane, whose, chosen),
                  () => Promise.resolve({ tone: "news", label: "Router changed", text }),
                )
              }
              onReadsPrompts={(id, on, text) =>
                change(
                  "What the router reads was not changed",
                  () => commands.skillRouterReadsPrompts(plane, id, on),
                  () => Promise.resolve({ tone: "news", label: "Router changed", text }),
                )
              }
              budgetWorkspace={workspace}
              onBudget={(write, told) =>
                change(
                  "The skill budget was not changed",
                  () =>
                    commands
                      .skillBudgetSet(
                        plane,
                        workspace,
                        write.program.key,
                        write.skills,
                        write.chars,
                      )
                      .then(answered),
                  () => {
                    told.done();
                    return Promise.resolve({
                      tone: "news",
                      label: "Skill budget changed",
                      text: write.said,
                    });
                  },
                  told.refused,
                )
              }
              gradeRunning={gradeRunning}
              onGradeRunning={(grade) =>
                go({ page: "routing", scope, item: routerGradingItem(grade) })
              }
              onGradePlan={() => go({ page: "routing", scope, item: ROUTER_GRADE_PLAN })}
              onScorecard={(grade) =>
                go({ page: "routing", scope, item: routerGradeItem({ grade }) })
              }
              hidden={hiddenCount(skills)}
              onMakeRoom={makeRoom}
            />
            <ViewListHead title="How it did at each chat's start" />
            <RoutedChats
              chats={chats}
              chosen={chat}
              onChoose={(id) => go({ page: "routing", scope, skill: id })}
            />
          </>
        ),
      ),
    );
    const graded = router?.extension ?? null;
    /** Back to Routing's list from a grading page beside it: a step back where that is it. */
    const toRouting = () => {
      const list: StudioPlace = { page: "routing", scope };
      if (backIsTo(history.behind, list)) history.back();
      else history.replace(list);
    };
    item =
      studio === undefined ? undefined : routerPlan && graded !== null ? (
        <RouterGradePlanPage
          plane={plane}
          router={graded}
          workspace={workspace}
          persona={persona}
          changed={changed + done}
          onStarted={(grade) =>
            history.replace({ page: "routing", scope, item: routerGradingItem(grade) })
          }
          onRunning={(grade) => go({ page: "routing", scope, item: routerGradingItem(grade) })}
          onCancel={toRouting}
        />
      ) : routerGrading !== undefined ? (
        <RouterGradeRunningPage
          plane={plane}
          router={graded}
          grade={routerGrading}
          onEnded={() =>
            history.replace({
              page: "routing",
              scope,
              item: routerGradeItem({ grade: routerGrading }),
            })
          }
          onBack={toRouting}
        />
      ) : routerGrade !== undefined && graded !== null ? (
        routerGrade.chat === undefined ? (
          <RouterGradeScorecardPage
            plane={plane}
            router={graded}
            workspace={workspace}
            persona={persona}
            grade={routerGrade.grade}
            onChat={(chat) =>
              go({
                page: "routing",
                scope,
                item: routerGradeItem({ grade: routerGrade.grade, chat }),
              })
            }
          />
        ) : (
          <RouterGradeChatPage
            plane={plane}
            router={graded}
            workspace={workspace}
            persona={persona}
            grade={routerGrade.grade}
            chat={routerGrade.chat}
            // The previous and next chat stand in for this one, as a skill's grade's do.
            onChat={(chat) =>
              history.replace({
                page: "routing",
                scope,
                item: routerGradeItem({ grade: routerGrade.grade, chat }),
              })
            }
            onScorecard={() => {
              const card: StudioPlace = {
                page: "routing",
                scope,
                item: routerGradeItem({ grade: routerGrade.grade }),
              };
              if (backIsTo(history.behind, card)) history.back();
              else history.replace(card);
            }}
          />
        )
      ) : chats.length === 0 ? undefined : (
        <RoutedChatItem chat={chat} />
      );
  }

  const builtInNames = [
    ...new Set(skills.filter((skill) => skill.level === "built-in").map((skill) => skill.name)),
  ];
  return (
    <div className="skill-studio" data-testid="skill-studio" ref={root}>
      {sel !== undefined && selectAll !== undefined && (
        <SelectAllKeys within={root} onAll={selectAll} />
      )}
      {copying !== undefined && studio !== undefined && (
        <SkillCopy
          builtIns={builtInNames}
          descriptionOf={(name) =>
            skills.find((skill) => skill.level === "built-in" && skill.name === name)
              ?.description ?? ""
          }
          from={copying.from}
          levels={levels}
          start={start}
          busy={busy}
          refused={copying.refused}
          onEdit={() => setCopying((was) => (was === undefined ? was : { from: was.from }))}
          onCopy={copy}
          onCancel={() => setCopying(undefined)}
        />
      )}
      {doing?.what === "new" && studio !== undefined && (
        <NewSkillDialog
          plane={plane}
          levels={levels}
          start={start}
          takenAt={(level) =>
            skills.filter((one) => atLevel(one, scope, level)).map((one) => one.name)
          }
          busy={busy}
          refused={doing.refused}
          onEdit={editedInDialog}
          onMake={(level, name, description, template) =>
            make(doing, level, name, description, template)
          }
          onDraft={(level, what) => {
            setDoing(undefined);
            askSkillChat({ plane, kind: "draft", level, what });
          }}
          onSources={() => go({ page: "sources", scope })}
          onClose={() => setDoing(undefined)}
        />
      )}
      {doing?.what === "rename" && (
        <RenameDialog
          plane={plane}
          skill={doing.skill}
          level={doing.level}
          taken={skills
            .filter((one) => one !== doing.skill && atLevel(one, scope, doing.level))
            .map((one) => one.name)}
          busy={busy}
          refused={doing.refused}
          onEdit={editedInDialog}
          onRename={(to) => rename(doing, doing.skill, doing.level, to)}
          onClose={() => setDoing(undefined)}
        />
      )}
      {doing?.what === "move" && (
        <MoveDialog
          plane={plane}
          skill={doing.skill}
          from={doing.from}
          levels={levels}
          workspaces={studio?.workspaces ?? []}
          busy={busy}
          refused={doing.refused}
          onEdit={editedInDialog}
          onMove={(to, grant) => move(doing, doing.skill, doing.from, to, grant)}
          onClose={() => setDoing(undefined)}
        />
      )}
      {doing?.what === "export" && (
        <ExportDialog
          plane={plane}
          name={doing.skill.name}
          level={doing.level}
          onClose={() => setDoing(undefined)}
          onExported={(to) => {
            setDoing(undefined);
            setSaid({ tone: "news", label: "Skill exported", text: `Written to ${to}.` });
          }}
        />
      )}
      {doing?.what === "delete" && (
        <DeleteDialog
          plane={plane}
          skill={doing.skill}
          level={doing.level}
          busy={busy}
          refused={doing.refused}
          onDelete={() =>
            change(
              "The skill was not deleted",
              () => commands.skillDelete(plane, doing.level, doing.skill.name),
              (notes) => restoreOffered(doing.skill.name, doing.level, notes),
              refusedInDialog(doing, "The skill was not deleted"),
            )
          }
          onClose={() => setDoing(undefined)}
        />
      )}
      {edits.question}
      <ViewFrame
        label="Skill studio pages"
        pages={pages}
        page={page}
        onPage={(id) => go({ page: id as StudioPage, scope })}
        list={list}
        item={item}
        opened={
          // While Select is on, the list is what a narrow tab shows, and an action's review
          // alone once it is pressed (#5332).
          sel !== undefined
            ? sel.acting !== undefined || selectedHere?.deletedAct !== undefined
            : chosen !== undefined ||
              itemName !== undefined ||
              itemChosen ||
              (page === "needs" && need !== undefined && needs.some((one) => one.id === need))
        }
        onBack={() => go({ page, scope })}
        narrow={narrow}
        bar={bar}
        history={history}
      />
    </div>
  );
}
