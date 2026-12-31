// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { forgetDismissed } from "./SetAsideLines";
import { OPEN_POOL_SETUP_ASK } from "./poolSetupAsked";
import { doneWithTheAddedPool, goOnSettingUpAPool, showPool, stopAddingAPool } from "./pools";
import { saidOfLate, useLateAnswers } from "./answerWatch";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { Menued } from "./Menus";
import { listen } from "./here";
import { afterDrop } from "./reorder";
import "./styles.css";
import {
  commands,
  type Ask,
  type AwayRefusal,
  type ForgeRow,
  type ForgeWord,
  type FoundFile,
  type ArtifactFound,
  type GoneProject,
  type OpenedRepo,
  type PlaneId,
  PROJECT_READY,
  type ProjectReady,
  type ProjectRetried,
  type RelaunchChoice,
  type RelaunchQuestion,
  type SettingsInHolder,
  type SlowStart,
  type TabWindow,
  type ProtectionWord,
  type TemplateChoice,
} from "./bindings";
import type { ForgeAsk } from "./ForgeQuestion";

/** What trying to open a repo came to: refused, a question about its forge, or opened. */
type RepoTried = { refused?: string; asksForge?: string };
import { SessionBusNotice } from "./SessionBusNotice";
import { EngineDownloadNotice } from "./EngineDownloadNotice";
import { EngineSandboxNotice } from "./EngineSandboxNotice";
import { PoolDiskNotice } from "./PoolDiskNotice";
import { PoolMintingNotice } from "./PoolMintingNotice";
import { PoolNoRoomNotice } from "./PoolNoRoomNotice";
import { PoolPinChangedNotice } from "./PoolPinChangedNotice";
import { PhoneNewKeyNotice } from "./PhoneNewKeyNotice";
import { PoolSignInAgainNotice } from "./PoolSignInAgainNotice";
import {
  AnotherBuildNotice,
  HostFailingNotice,
  NotInTheBackgroundNotice,
} from "./HostFailingNotice";
import { VaultsWaitingNotice } from "./VaultsWaitingNotice";
import { Notice, NoticeList } from "./Notice";
import { ReportCrashNotice } from "./ReportCrashNotice";
import { UsageDataNotice } from "./UsageDataNotice";
import { AskWhatPurlisMaySend } from "./WhatPurlisMaySend";
import { ForgeSignInEnded } from "./ForgeSignInEnded";
import { AddDockerPoolHost } from "./AddDockerPool";
import { ActionResultNotice, ResultsGroup, SaidAloud } from "./ActionResultNotice";
import {
  AT_STATUS,
  dormantCause,
  dormantSays,
  freshOn,
  placeOfSaid,
  useChipNotices,
  type ChipNotices,
  type StandingNotice,
} from "./ChipNotices";
import { chipsOf } from "./noticePlace";
import { SeenRowsOf, type SeenRows } from "./seenRows";
import { dismissGone, GoneProjectNotice, settleGone, useGoneDismissed } from "./GoneProjectNotice";
import {
  goneCause,
  goneKept,
  keepGoneDismissed,
  letGoneGo,
  settleGoneKept,
  useDismissals,
} from "./dismissals";
import { askUpdate, tellSaved, useRepoSaving } from "./saving";
import { OPEN_LICENCES } from "./LicencesView";
import {
  catalogue,
  catalogued,
  CHAT_KEYBOARD,
  runsUnderSettings,
  OUTSIDE,
  perform,
  projectRows,
  saidOf,
  type Doing,
  type Offer,
  type Project,
  type Ran,
  type Said,
} from "./actions";
import { useScreenReaderMode } from "./screenReader";
import { useSkillStudioSaid } from "./skillStudio";
import { useLatestSaid } from "./latestSaid";
import { passing, resultsFor, useKeptResults } from "./keptResults";
import { useAlerts } from "./alerts";
import {
  LAYOUT_FIX,
  LAYOUT_FIX_LABEL,
  useAlertsOfEach,
  type InboxAlertsDo,
  type WindowAlerts,
} from "./InboxAlerts";
import { useAlertFix } from "./alertFix";
import { showOffer, type Elsewhere, type WaitingHere } from "./InboxElsewhere";
import { fleetStore, type EveryChat, type FleetDoes } from "./AllChats";
import type { FleetChat } from "./everyChat";
import { ApprovePlane } from "./ApprovePlane";
import { Extensions } from "./Extensions";
import { WindowLinesAt } from "./DoorPage";
import { Onboarding } from "./Onboarding";
import { useGitPresence } from "./gitPresence";
import { useOnboarding } from "./useOnboarding";
import { SettingsCover } from "./settings/Cover";
import {
  groupShownAt,
  levelOf,
  linkToGroup,
  settingsPlace,
  type SettingsLink,
} from "./settings/links";
import { appliesAtStart } from "./settings/catalogue";
import { offerRetry } from "./settings/retry";
import { hearWritten } from "./settings/written";
import { onSandboxCommand } from "./sandboxAsked";
import { enterSettings, PATIENCE } from "./settings/entering";
import { closeTheDialog, dialogPressedIn, openOverSettings } from "./settings/entryGate";
import { OpensOnceClosed } from "./settings/OpensOnceClosed";
import {
  hearLeaving,
  LEAVING_PATIENCE,
  leaveSettingsFor,
  type LeavingAsk,
} from "./settings/leaving";
import {
  hearSettingsShown,
  SETTINGS_ASKED_HERE,
  showSettings,
  showSettingsLink,
  type SettingsAt,
  type SettingsOrigin,
} from "./settings/show";
import { machineChanged, whenRecentSettled } from "./settings/thisMachine";
import { useExtensionsOn, useExtensionsOnUnread } from "./extensionsOn";
import { useProjectTheme } from "./projectTheme";
import { drawTint, facesAfterTheFirstFrame } from "./theme/theme";
import { useContributedPanels } from "./Panels";
import { useExtensionCommands, useExtensionViews } from "./Views";
import { Palette } from "./Palette";
import { useProfileNames } from "./profileNames";
import { placeOf, scopeLadder } from "./fileFind";
import { useJumpAsks, type Pending } from "./fileJump";
import type { Place } from "./pieceViews";
import { ClosingProject } from "./ClosingProject";
import {
  discardGoingWithSettings,
  discardUnsavedIn,
  keepEditing,
  unsavedIn,
  unsavedNow,
} from "./unsavedWork";
import { carriedBack, carryOut, useUnsavedAcrossWindows } from "./unsavedWindows";
import { UnsavedWorkQuestion, type UnsavedAsk } from "./UnsavedWorkQuestion";
import { QuitWarning, type Ending } from "./QuitWarning";
import { RelaunchAsk } from "./RelaunchAsk";
import { useNoBrowserMenu } from "./Menus";
import { NewProject } from "./NewProject";
import { PlaneView } from "./PlaneView";
import { drawnOverTheWindow, keptOf } from "./projectShown";
import { useWindowTheme } from "./windowTheme";
import { switched } from "./switchClock";
import { withSessionRows } from "./sessionOffers";
import type { FirstChat, PlaneReport, WindowDoing } from "./planeReport";
import { TitleBar, useTitleBarRoom } from "./TitleBar";
import {
  closeTheSwitch,
  TitleBarSwitch,
  type SwitchDoes,
  type SwitchProject,
} from "./TitleBarSwitch";
import { slideTowards } from "./workspaceSlide";
import { pinsChanged } from "./workspacePins";
import type { Hand, Needing, Quiet } from "./NeedsYou";
import { asksMoved, notSnoozed, useAsks } from "./asks";
import { askedIn, handOf } from "./askedIn";
import { useDockBadge } from "./dockBadge";
import { giveKeyboardTo } from "./paneKeyboard";
import { landsOn, useNotificationLanding, type Landing } from "./askNotices";
import { aQuestionIsUp, useCloseHanded } from "./closeHanded";
import { useAwayRefusals } from "./dispatchAway";
import { UpdatesHere, useUpdates } from "./Updates";
import { noTabs } from "./tabs";
import { MAIN, runElsewhere, thisWindow, useOtherWindows, useRunHere } from "./windows";
import { IconButton } from "./ui/button/Button";
import { SidebarIcon } from "./ui/rail/Rail";
import { ProjectRail } from "./ProjectRail";
import {
  inTurn,
  isFailed,
  isLoading,
  loadOf,
  loadSaid,
  offersRetry,
  withoutLoad,
  placed,
  railOrder,
  STILL_LOADING_AFTER,
  type ProjectLoad,
} from "./projectLoads";
import { FOCUS_BACK, FOCUS_MODE, useFocusMode } from "./keys/focusMode";
import { unsavedOf } from "./SavingView";
import { unsavedMark } from "./unsavedMark";
import { draftsFollow, renameIn, useUnsavedDrafts } from "./settings/drafts";
import { useRailMode } from "./railMode";
import { Measured } from "./slowLog";
import { DialogEdge, DialogEdges } from "./DialogEdges";
import { DrawingBoundary, DrawingBroke } from "./DrawingBoundary";
import { mergeFocusOf, useMergeFocus } from "./mergeFocus";
import { inADialog, SETTINGS_COVER } from "./keys/contexts";
import { isKey } from "./keys/registry";

/**
 * Puts the app's own `charter` on a terminal's `PATH`, and answers what the core said — the
 * link it made, or why it made none. Nothing else in the window is involved, so it is not a
 * hook: the core decides and the operating system asks for the password.
 */
async function installCli(): Promise<Ran> {
  const answer = await commands
    .installCliOnPath()
    .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
  return answer.status === "ok"
    ? { ok: true, said: answer.data }
    : { ok: false, refused: answer.error };
}

/** What the window says while an open waits for its own close of the same project (#1949). */
const STILL_CLOSING =
  "Waiting for purlis to finish letting go of this project before it opens again…";

/**
 * The window, which holds projects.
 *
 * **A project is a plane and a window may hold several** (ADR 0033, spec decision 23).
 * The operator asked for Zed's shape by name and gave the reason Zed has it: eight projects is
 * eight things to arrange, and the thing an operating system gives you to arrange is a window.
 * So the top-level tabs here are projects; everything inside one is `PlaneView`'s, which is
 * the extraction that made a second project possible at all.
 *
 * **Switching projects is navigation, never a teardown.** The project left behind stays
 * mounted, keeps its tabs, its splits and its focused workspace, and goes on being told what
 * its chats are doing — fifty chats in project A are not torn down because the operator
 * glanced at project B, which is the whole reason he wanted one window per project.
 *
 * What lives up here is what belongs to the WINDOW: which projects it holds, which one is in
 * front, the opener and the trust ask in front of every open, the cold-launch restore, a
 * second launch handing its directory over, and the quit that ends every project's chats at
 * once.
 */
/**
 * **What the layout's Update does, said from one workspace's chip** (#3930's review): it updates
 * every workspace behind the layout, so it names the others it touches.
 */
function layoutUpdates(name: string, behind: readonly string[]): string {
  const others = behind.filter((one) => one !== name);
  if (others.length === 0) return `${LAYOUT_FIX_LABEL} brings it up to date.`;
  const named =
    others.length === 1
      ? others[0]
      : `${others.slice(0, -1).join(", ")} and ${others[others.length - 1]}`;
  return `${LAYOUT_FIX_LABEL} brings it up to date, and ${named} too.`;
}

/** The window root's attribute in a tab window (#4768): its number in its project. */
export const TAB_WINDOW = "data-tab-window";

/** What a tab window tells the other windows: nothing (#4768). One value each, so a render
 *  says nothing new. */
const NOTHING_NEEDING: Needing[] = [];
const NOTHING_QUIET: Quiet[] = [];
const NOTHING_ENDING: Ending[] = [];
const NOTHING_IN_THE_FLEET: FleetChat[] = [];

/** The status item's "new" pip, alone: what the status bar's own list is handed (#6004). */
const ONLY_STATUS: ReadonlySet<string> = new Set([AT_STATUS]);

function App() {
  // The WebView's own menu, taken away from the whole window (`Menus.tsx`). One listener, on
  // the window, so it covers every surface including the ones with no charter menu of their
  // own — a shipped app that answers a right-click with `Reload` and `Inspect Element` is
  // showing the operator the browser it is built on.
  useNoBrowserMenu();
  /** Which window this is (charter#126): the main window, or a split window a project tab was
   *  moved into. Tauri's label, read once — a window never becomes another. */
  const own = useMemo(() => thisWindow(), []);
  const split = own !== MAIN;
  /**
   * **What this window is a tab window of** (#4768), or null: a bare window of one project,
   * holding the strip and panes of its own tabs, with no sidebar, no project strip and no
   * opener. Asked once, as a split window first draws.
   */
  const [tabWindow, setTabWindow] = useState<TabWindow | null>(null);
  /** What the launch resolved, asked once. `undefined` while the core has not answered. */
  const [launch, setLaunch] = useState<{ plane: PlaneId | null; here: boolean; reason: string }>();
  /** The projects this window holds, left to right as the strip shows them. */
  const [planes, setPlanes] = useState<PlaneId[]>([]);
  /** The same, as of the last render, for a verb that is kept stable across renders. */
  const planesNow = useRef(planes);
  useLayoutEffect(() => {
    planesNow.current = planes;
  });
  /**
   * **Projects loading independently at a launch** (#5323, `projectLoads.ts`). `coming` is the
   * remembered projects whose open has not answered yet, each drawn on the rail all the same;
   * `remembered` is the order the rail keeps while they come, emptied once the restore is over;
   * `loads` is how each project's load is going, by its root, from the restore and the core's
   * `project-ready` (#5322).
   */
  const [coming, setComing] = useState<string[]>([]);
  const [remembered, setRemembered] = useState<string[]>([]);
  const rememberedNow = useRef<string[]>([]);
  const [loads, setLoads] = useState<Record<string, ProjectLoad>>({});
  /** The restore's queue, while it has one: a waiting project the person chooses goes next. */
  const turn = useRef<
    { toFront: (path: string) => void; waits: (path: string) => boolean } | undefined
  >(undefined);
  /** The same loads, as of the last render, for a verb kept stable across renders. */
  const loadsNow = useRef(loads);
  useLayoutEffect(() => {
    loadsNow.current = loads;
  });
  /** Projects whose open failed: their row stays `coming`, for its Retry, after the restore. */
  const failedOpens = useRef(new Set<string>());
  /** Projects a Retry asked the trust question about: the yes goes on to put them back. */
  const askedByRetry = useRef(new Set<string>());
  /** The waiting project the person chose, which comes in front as its open answers. */
  const chosen = useRef<string | undefined>(undefined);
  /** Projects this window held before it was reloaded, whose opening is long over. */
  const heldBefore = useRef(new Set<string>());
  /** The time the rows' words are said at: moved on when a load has gone on 15 s. */
  const [loadsAt, setLoadsAt] = useState(() => Date.now());
  /** What is on screen: one of the projects, or the opener. The opener is not only the state
   *  of an empty window — it is also how a window holding eight gets a ninth. */
  const [showing, setShowing] = useState<{ at: "opener" } | { at: "plane"; plane: PlaneId }>({
    at: "opener",
  });
  /** **Git first** (#1813): the window's gate, which holds an act that needs git until git is
   *  there. The guided steps put each project act behind it. */
  const gitGate = useGitPresence();
  /** **The guided steps** (#1817): where the person is in setting up, kept on this machine. A
   *  project they asked for is held behind the harness step, and arrives through the window's
   *  own ways of opening one. */
  const steps = useOnboarding({ gateOpen: gitGate.open, adding: planes.length > 0 });
  /** The same, for the stable verbs below that a project arrives through. */
  const stepsNow = useRef(steps);
  useLayoutEffect(() => {
    stepsNow.current = steps;
  });
  /** A repo the steps opened that waits on the trust question: where its first chat starts,
   *  for the harness step once the answer opens it. */
  const madeAsking = useRef<{ asking: string; cwd: string; workspace: string }>(undefined);
  /** What each project has open and whether it has found out yet. Reported by the project. */
  const [reports, setReports] = useState<Record<string, PlaneReport>>({});
  /** Whether the operator is being asked about quitting. */
  const [asking, setAsking] = useState(false);
  /** The trust asks waiting to be answered, oldest first. A restore can raise several at
   *  once — one project's committed settings changed while charter was not running — and
   *  they are answered one at a time rather than drawn on top of one another. */
  const [approving, setApproving] = useState<Ask[]>([]);
  /** Why the last attempt to open a project opened nothing. Shown on the opener, which is
   *  where the operator is standing when it happens. */
  const [openTrouble, setOpenTrouble] = useState<string>();
  /** The projects this window asked the core to let go of, until it has (#1949). */
  const closingNow = useRef(new Map<string, Promise<unknown>>());
  /** How many of them are still letting go: on the project strip, for whoever waits on it. */
  const [lettingGo, setLettingGo] = useState(0);
  /** What a window-level action answered, when it had something to say. */
  const [report, setReport] = useState<Said>();
  // A command the core has not answered for a while is said on the window's line (#1949): a
  // dialog waiting on it would otherwise wait in silence (`answerWatch.ts`).
  // Said once per command while it is late, however often it is asked meanwhile, and taken
  // away once its answer comes (#2029's review).
  const lateAnswers = useLateAnswers();
  const saidLate = useRef(new Set<string>());
  useEffect(() => {
    const waiting = new Set(
      lateAnswers.filter((one) => one.ms === undefined).map((one) => one.command),
    );
    for (const command of [...saidLate.current])
      if (!waiting.has(command)) {
        saidLate.current.delete(command);
        setReport((now) => (now?.from === `answer.late.${command}` ? undefined : now));
      }
    for (const one of lateAnswers) {
      if (one.ms !== undefined || saidLate.current.has(one.command)) continue;
      saidLate.current.add(one.command);
      setReport({ from: `answer.late.${one.command}`, refused: true, words: saidOfLate(one) });
    }
  }, [lateAnswers]);
  /** Whether the palette is up, so what an action answered is said in one place rather than
   *  two: the palette is modal and draws over the line below it. */
  const [paletteOpen, setPaletteOpen] = useState(false);
  /** Whether the new-project dialog is up, and why the last attempt made nothing. The
   *  window's, like the opener: what it ends in is a project this window holds. */
  const [creating, setCreating] = useState(false);
  const [createTrouble, setCreateTrouble] = useState<string>();
  /** Whether charter is scaffolding one right now, so the answer cannot be given twice. */
  const [makingProject, setMakingProject] = useState(false);
  /** Whether the extension list is up. The window's, not a project's: an extension is machine
   *  state, so it is the same list whichever project is in front. */
  const [extensions, setExtensions] = useState(false);
  /** Focus mode (#2921, N32): the work alone, held for this launch and written nowhere. */
  const focusMode = useFocusMode();
  const toggleFocusMode = focusMode.toggle;
  /**
   * **The window's one Settings state** (#9997, spec #9987 § Window state): whether Settings
   * shows, and what the last way into it asked for (`settings/show.ts`): the level, the project
   * it was asked in, the workspace, the deep link and the origin. While it shows it covers the
   * window (#10011): every project view is told it is not in front, and Settings is drawn over
   * everything but the title bar and the project rail, its target the window's front project.
   * With no project open it is the Welcome's Settings, at You.
   */
  const [settings, setSettings] = useState<WindowSettings>({ level: "you", shows: false });
  /** The same, as the last draw left it: read by what is heard between draws. */
  const settingsNow = useRef(settings);
  /** Where the group Settings shows is remembered (`links.ts`), as the last draw left it. */
  const settingsPlaceNow = useRef<string>(undefined);
  /** **The workspace Settings last showed in each project** (spec #9987 § Targeting): what its
   *  Workspace select starts on where no way in names one. Held for this launch, and written
   *  only where a workspace is named (a way in, the select, a chip or a switcher's row), never
   *  with one the select fell back on. */
  const [lastShownWorkspace, setLastShownWorkspace] = useState<ReadonlyMap<PlaneId, string>>(
    () => new Map(),
  );
  /** **Why Settings shows another target than the one it showed** (#10004, spec #9987 story 73):
   *  the workspace it showed in `plane` was removed. Said in its head until it is dismissed,
   *  another level is picked, another project comes to the front or Settings is left. */
  const [settingsNote, setSettingsNote] = useState<{
    plane: PlaneId;
    cause: string;
    words: string;
  }>();
  /** The cause of the note Settings' head said last that was dismissed: kept away until the
   *  note is forgotten. */
  const [noteDismissed, setNoteDismissed] = useState<string>();
  /** Forgets the note and its dismissal: Settings shown or left, another level picked, or
   *  another project in front. */
  const forgetSettingsNote = useCallback(() => {
    setSettingsNote(undefined);
    setNoteDismissed(undefined);
  }, []);
  const rememberShownWorkspace = useCallback((plane: PlaneId, workspace: string) => {
    setLastShownWorkspace((was) =>
      was.get(plane) === workspace ? was : new Map(was).set(plane, workspace),
    );
  }, []);
  /**
   * How many times the project switcher has been asked for from outside the palette (FR-27) —
   * the title bar's button, or the row run from a menu. A count, so that asking twice opens it
   * twice; the palette opens on each new value.
   */
  const [switcherAsk, setSwitcherAsk] = useState(0);
  /**
   * The last file ⌘P was asked to open (FM-7): its project, its branch, its path and a count.
   * The project's own `PlaneView` opens its file tab, because its tabs are its own; the window
   * brings the project to the front first.
   */
  const [fileAsk, setFileAsk] = useState<{
    plane: PlaneId;
    place: Place;
    path: string;
    /** A jump to a line (a search hit, FM-8): the branch's file tab lands on it. */
    line?: number;
    at: number;
  }>();
  /**
   * The last artifact the palette found and was asked to open (#5968): its project, its
   * workspace and folder, and a count. That project's own `PlaneView` opens its tab.
   */
  const [artifactAsk, setArtifactAsk] = useState<{
    plane: PlaneId;
    found: ArtifactFound;
    at: number;
  }>();
  /**
   * A jump to a file at a line (FM-8, `fileJump.ts`): a search hit, possibly another project's.
   * That project comes to the front and opens the branch's file tab, which lands on the line.
   */
  const jumped = useCallback((jump: Pending) => {
    setShowing({ at: "plane", plane: jump.plane });
    setFileAsk((was) => ({
      plane: jump.plane,
      place: jump.place,
      path: jump.path,
      line: jump.line,
      at: (was?.at ?? 0) + 1,
    }));
  }, []);
  useJumpAsks(jumped);
  /** The last ask for a project's Saving tab (charter-app#294): which project, and a count. */
  const [savingAsk, setSavingAsk] = useState<{ plane: PlaneId; at: number }>();
  /** The last ask for the Licences tab from About (#1719): the project in front when it was
   *  asked, which opens it, as Saving's ask is. */
  const [licencesAsk, setLicencesAsk] = useState<{ plane: PlaneId; at: number }>();
  /** The Inbox the title bar's ✋ asked for (#1692, I-2): the project it opens on, and a count;
   *  and the chat whose group it opens at, for a clicked notification (#1694). */
  const [inboxAsk, setInboxAsk] = useState<{
    plane: PlaneId;
    at: number;
    session?: number;
    /** A task's line in Updates a clicked notification opens (#6005). */
    update?: string;
  }>();
  /**
   * The first chat a repo opened into the local project asks for (FR-4): the workspace named
   * after the repo, the clone the chat starts in, and a count.
   * `plane` is the project once it is open; until the trust question about it is answered it
   * is `null` and `asking` names the path that question is about. The project's own
   * `PlaneView` starts the chat, because the picker and the tabs are its own.
   */
  const [firstChat, setFirstChat] = useState<
    FirstChat & { plane: PlaneId | null; asking: string | null }
  >();
  /**
   * A shell tab asked for with a command already typed in it — `gh auth login` or `glab auth
   * login`, from the first run's "Sign in to GitHub" or "Sign in to GitLab" (FR-4, W10) — in
   * the same two stages as `firstChat`.
   */
  const [shellAsk, setShellAsk] = useState<{
    plane: PlaneId | null;
    asking: string | null;
    typed: string;
    at: number;
  }>();
  /** Whether a repo is being opened right now, and why the last one opened nothing. */
  const [openingRepo, setOpeningRepo] = useState(false);
  const [repoTrouble, setRepoTrouble] = useState<string>();
  /** The first run's question about the forge, when the repo's remote did not say (#839). */
  const [repoForgeAsk, setRepoForgeAsk] = useState<ForgeAsk>();
  /** The New project dialog's, for either of its forms. */
  const [createForgeAsk, setCreateForgeAsk] = useState<ForgeAsk>();
  /** Where the window's own lines are listed while no project is in front: the top of the
   *  opener's page (D-LB-1). Unset, they stand under the title bar. */
  const [windowLinesAt, setWindowLinesAt] = useState<HTMLDivElement | null>(null);
  /** Where they are listed while a project is in front: the top of its Inbox's Notices
   *  (D-LB-1, #1695), the place its PlaneView gives them. Unset, under the title bar. */
  const [inboxLinesAt, setInboxLinesAt] = useState<HTMLDivElement | null>(null);
  /** How many lines the window lists now: counted in the front project's status line. */
  const [windowLinesListed, setWindowLinesListed] = useState(0);
  /** Where the window's kept results are drawn: under the front project's Inbox's Notices
   *  (#3344). */
  const [resultsAt, setResultsAt] = useState<HTMLDivElement | null>(null);
  /** **The seen record of the project in front** (#6004), as its view hands it up: what is New
   *  on the chips, the status item, the cards and the Results this window draws. */
  const [seenAt, setSeenAt] = useState<{ plane: PlaneId; rows: SeenRows }>();
  const onSeen = useCallback((plane: PlaneId, rows: SeenRows) => setSeenAt({ plane, rows }), []);
  const onWindowLines = useCallback((_counted: number, listed: number) => {
    setWindowLinesListed(listed);
  }, []);
  /** The project in front, for a verb that is kept stable across renders. */
  const inFrontNow = useRef<PlaneId | undefined>(undefined);
  /** Each project's harness profiles, for the palette's rows to their pages (#1201): read for
   *  the project in front as the palette opens over it. Held here, so a project's view is given
   *  only its own list, and the palette opening or closing draws no project again (#4351). */
  const profileNames = useProfileNames();
  const readProfileNames = profileNames.read;
  /** Why this launch took longer than the limit, when it did — and nothing when it did not
   *  (charter-app#24). The core decides that; the window only draws it. */
  const [slowStart, setSlowStart] = useState<SlowStart>();
  /** Projects the last quit had open that charter would not take back, each with its line.
   *  Never an error dialog: a restore is a convenience (ADR 0033). */
  const [notRestored, setNotRestored] = useState<string[]>([]);
  /** The projects the last quit had open that have moved or gone: Locate… and Forget (NO-5). */
  const [goneAtLaunch, setGoneAtLaunch] = useState<GoneProject[]>([]);
  /** The gone projects the opener is drawing now. It owns those, so they are drawn once. */
  const [openerGone, setOpenerGone] = useState<readonly string[] | "unread">("unread");
  /** Bumped when a gone project is located or forgotten up here, so an opener reads again. */
  const [goneChanged, setGoneChanged] = useState(0);
  const goneSettled = useCallback(
    (path: string) => setGoneAtLaunch((was) => was.filter((one) => one.path !== path)),
    [],
  );
  /** The gone projects dismissed, this run or kept from an earlier one (#1291). */
  const goneDismissed = useGoneDismissed();
  // Forgotten or located from Settings › You › This machine settles this window's line about it
  // too, and an opener drawing it reads again (#1291).
  useEffect(
    () =>
      whenRecentSettled((path) => {
        goneSettled(path);
        letGoneGo(path);
        setGoneChanged((n) => n + 1);
      }),
    [goneSettled],
  );
  /** Whether the cold-launch restore is still going. Until it is done the window has not
   *  finished saying which projects it holds, so neither the quit nor the arrangement it
   *  writes down may act on what it holds so far. */
  const [restoring, setRestoring] = useState(true);
  /** The launch's question, while it waits for the operator (charter-app#250): what would be
   *  put back, and how the answer reaches the restore that is waiting on it. */
  const [relaunchAsking, setRelaunchAsking] = useState<{
    question: RelaunchQuestion;
    answer: (choice: RelaunchChoice) => void;
  }>();
  /** Settled when the cold-launch restore is over, so a second launch's directory waits for
   *  it: opening a project starts its chats, and nothing may start while the launch's
   *  question is up. */
  const restoreOver = useMemo(() => {
    let settle = () => {};
    const done = new Promise<void>((resolve) => (settle = resolve));
    return { done, settle };
  }, []);
  /** Whether this window has ever held a project.
   *
   *  After it has, the opener is no longer the launch reporting what it could not resolve:
   *  the operator closed what was open, and "charter found no project here" would be charter
   *  answering a question nobody asked about a directory nobody is standing in. */
  const [heldSomething, setHeldSomething] = useState(false);
  useEffect(() => {
    if (planes.length > 0) setHeldSomething(true);
  }, [planes.length]);

  /**
   * **Every open project's alerts, read once for the window** (`alerts.ts`): an alert is about a
   * plane, and the plane that matters is often not the one on screen. Each project's Inbox lists
   * its own as Notices and names each other project that has some (#1695): the Alerts drawer
   * that listed them all folded into the Inbox (spec #1688, I-4).
   */
  const { reading: alertsRead, reread: rereadAlerts } = useAlerts(planes, restoring);

  /**
   * The panels approved extensions contribute to every project's side region.
   *
   * **Here and not in each `PlaneView`, for the reason the alerts are here**: this is about the
   * MACHINE and not about a project. An extension is installed per machine (ADR 0041 —
   * *an extension never travels in a plane*), so a window holding eight projects would
   * otherwise take the same survey eight times — and a survey re-hashes every installed
   * extension's whole directory, which is 0041's named cost of fingerprinting code.
   *
   * Asked once, after the first frame. Nothing waits on it: a window with no extensions gets an
   * empty list and charter's own two panels, which is every window until one is installed.
   */
  const contributedPanels = useContributedPanels();
  /** The views approved extensions offer — the persona statistics button is one — asked once
   *  per window for the same reason as the panels above. */
  const extensionViews = useExtensionViews();
  const extensionCommands = useExtensionCommands();

  /** The projects, as the strip and the palette name them. */
  const projects = useMemo<Project[]>(
    () => planes.map((plane) => ({ plane, name: calledOn(plane) })),
    [planes],
  );

  /**
   * The projects this operator has pinned, by root (ADR 0039).
   *
   * **The window's and not a project's**, because the project strip is the window's: a
   * project that is not in front draws nothing, and its own pin still has to be on the strip.
   * Each `PlaneView` reports its own, and this is where they meet.
   *
   * It is a list of roots rather than a flag per project for the reason `actions.ts` gives:
   * a pin is the operator's arrangement of the projects and not a property of one, so it is
   * held once, here, instead of copied onto each.
   */
  const [pinnedProjects, setPinnedProjects] = useState<string[]>([]);

  // What this machine already remembers as pinned, asked once per project it holds. A pin
  // outlives the app, so a window that did not ask would draw an operator's arrangement as
  // if they had never made it. Asked per plane rather than as one list, because the machine
  // store's answer for a plane is what `plane_pins` gives and there is no second reader of
  // that file in the app.
  useEffect(() => {
    let gone = false;
    for (const plane of planes) {
      void commands
        .planePins(plane)
        .then((answer) => {
          if (gone || answer.status !== "ok" || !answer.data.project) return;
          setPinnedProjects((was) => (was.includes(plane) ? was : [...was, plane]));
        })
        // A window that cannot ask simply draws nothing pinned. Every project is still there.
        .catch(() => undefined);
    }
    return () => {
      gone = true;
    };
  }, [planes]);

  /**
   * Pins or unpins one project. The core's refusal travels back whole — the store is
   * bounded, and "unpin one first" is a sentence the operator can act on.
   *
   * **`early` draws the pin before the core has written it**, and takes it back if the core
   * refuses. A drop across the pinned boundary asks for it (SI-6b): the strip's order changes
   * with the drop, and a pin that waited for the core would draw the tab in its old group
   * until the answer came — a jump under the pointer. Every other way in waits, so a mark is
   * never drawn that the store does not have.
   */
  const pinProject = useCallback(
    async (plane: string, pinned: boolean, { early = false } = {}): Promise<Ran> => {
      const mark = (on: boolean) =>
        setPinnedProjects((was) =>
          on ? (was.includes(plane) ? was : [...was, plane]) : was.filter((one) => one !== plane),
        );
      if (early) mark(pinned);
      const answer = await commands
        .pinProject(plane, pinned)
        .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
      if (answer.status === "error") {
        if (early) mark(!pinned);
        return { ok: false, refused: answer.error };
      }
      mark(pinned);
      // Settings › You › This machine lists the pins, and may be on screen (#1240).
      machineChanged();
      return { ok: true };
    },
    [],
  );

  /**
   * Takes a project into this window, as a tab.
   *
   * **The one path for all five ways in**: a recents row, a picked folder, a typed path, a
   * second launch handing its directory over, and the cold-launch restore. Every one of them
   * reaches `open_plane`, so the trust gate (ADR 0035) is the same gate — the core reads this
   * machine's record against the project as it is on disk at that instant and either opens it
   * or answers with the question. **A window that formed its own opinion about trust would be
   * a second gate beside the one that bites.**
   *
   * Answers with the project when one opened, so a restore can decide which of several ends
   * up in front rather than landing on whichever answered last.
   *
   * **A project another window holds is not taken in twice** (charter#126): one project is
   * one tab in one window, so opening it here brings that window to the front instead. And
   * `into: false` opens it without taking it into this window at all, for a restore that is
   * about to move it into a window of its own. `refused` takes the core's refusal where the
   * project's own row says it (#5324), and it is then said nowhere else.
   */
  const openInto = useCallback(
    async (
      path: string,
      andShow: boolean,
      into = true,
      refused?: (error: string) => void,
    ): Promise<PlaneId | undefined> => {
      setOpenTrouble(undefined);
      // A project this window is still letting go of opens once that is done (#1949): the
      // core would make it wait anyway, and the window says why in the meantime.
      const closing = closingNow.current.get(path);
      if (closing !== undefined) {
        setOpenTrouble(STILL_CLOSING);
        await closing;
        setOpenTrouble((said) => (said === STILL_CLOSING ? undefined : said));
      }
      const answer = await commands
        .openPlane(path)
        .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
      // Verbatim: the sentence names the path and what was wrong with it, and an operator shown
      // a reworded version of it can neither act on it nor search for it.
      if (answer.status === "error") {
        if (refused !== undefined) refused(answer.error);
        else setOpenTrouble(answer.error);
        return undefined;
      }
      if (answer.data.plane === null) {
        // The operator has to be asked first. Nothing was attached and nothing was started.
        const ask = answer.data.ask;
        if (ask)
          setApproving((queue) =>
            queue.some((q) => q.path === ask.path) ? queue : [...queue, ask],
          );
        return undefined;
      }
      const plane = answer.data.plane;
      if (!planesNow.current.includes(plane)) {
        // The project is opened (not shown again from the strip): a set-aside line dismissed
        // before comes back (R-641).
        forgetDismissed(plane);
        const holder = await commands.showWindowHolding(plane).catch(() => null);
        if (holder !== null && holder !== own) return undefined;
        // This window held it already, before a reload: it is back, and the core has nothing
        // more to say of its opening (#5323).
        if (holder === own) heldBefore.current.add(plane);
      }
      if (!into) return plane;
      // A project already in the strip keeps its place: "open it" for one this window holds
      // means "show me that project", which is what a recents row and a second launch both
      // mean when they name one that is already a tab.
      setPlanes((was) => (was.includes(plane) ? was : [...was, plane]));
      if (andShow) {
        setShowing({ at: "plane", plane });
        // A project the guided steps asked for is held behind their harness step (#1817).
        if (stepsNow.current.awaiting)
          stepsNow.current.arrived({ plane, cwd: plane, workspace: OUTSIDE });
      }
      return plane;
    },
    [own],
  );

  /**
   * One remembered project's open answered, at a launch or on its row's Retry: in among the rest
   * at its place, with its row its own. `error` is a refused open: the row stays, for its Retry.
   */
  const cameBack = useCallback(
    (path: string, plane: PlaneId | undefined, error: string | undefined) => {
      if (error !== undefined) {
        failedOpens.current.add(path);
        setLoads((was) => ({ ...was, [path]: { kind: "failed", error } }));
        return;
      }
      failedOpens.current.delete(path);
      setComing((was) => was.filter((one) => one !== path));
      setLoads((was) => {
        const { [path]: load, ...rest } = was;
        // Back already, or answered with nothing to load: no mark. Otherwise it is loading
        // under its root until the core says how it came out.
        if (plane === undefined || heldBefore.current.has(plane))
          return isLoading(load) ? rest : was;
        if (plane === path || load === undefined || rest[plane] !== undefined) return was;
        return { ...rest, [plane]: load };
      });
      if (plane === undefined) return;
      rememberedNow.current = rememberedNow.current.map((one) => (one === path ? plane : one));
      setRemembered(rememberedNow.current);
      // The order as it is now: the updater may run after the restore has let go of it.
      const order = rememberedNow.current;
      setPlanes((was) => placed(was, plane, order) as PlaneId[]);
    },
    [],
  );

  /**
   * **Retry on a project** (#5324, the rulings of 2026-11-05): the one action behind its row on
   * the rail and a waiting task's row in its sidebar. Reopens that project alone, its chats with
   * it, and its row is loading afresh until the core says how it came out (`project-ready`).
   *
   * **A press on a row still loading joins that load** (#8409): its still-loading time is kept,
   * and where the core says its restore is still going, the row says how far it has got.
   *
   * One this window does not hold yet opens, through the gate every open goes through, or goes
   * next if it is still waiting its turn. The core does the rest (`retry_project`).
   */
  const retryProject = useCallback(
    async (path: string): Promise<ProjectRetried | undefined> => {
      const before = loadsNow.current[path];
      setLoads((was) => {
        const load = was[path];
        if (load?.kind === "loading") return was;
        return { ...was, [path]: { kind: "loading", since: Date.now() } };
      });
      if (!planesNow.current.includes(path)) {
        if (turn.current?.waits(path)) {
          turn.current.toFront(path);
          return undefined;
        }
        let error: string | undefined;
        const plane = await openInto(path, false, false, (said) => (error = said));
        cameBack(path, plane, error);
        if (plane !== undefined && chosen.current === path) setShowing({ at: "plane", plane });
        return undefined;
      }
      const said = await commands
        .retryProject(path)
        .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
      if (said.status === "error") {
        setLoads((was) => ({ ...was, [path]: { kind: "failed", error: said.error } }));
        return undefined;
      }
      const restoring = said.data.restoring;
      if (restoring !== null)
        setLoads((was) => {
          const load = was[path];
          return load?.kind === "loading" ? { ...was, [path]: { ...load, restoring } } : was;
        });
      const ask = said.data.ask;
      if (ask !== null) {
        // Its record read again asks more than this machine approved: nothing ran, and the row
        // says what it said until the person answers.
        askedByRetry.current.add(ask.path);
        setApproving((queue) => (queue.some((q) => q.path === ask.path) ? queue : [...queue, ask]));
        setLoads((was) => {
          if (before !== undefined) return { ...was, [path]: before };
          return withoutLoad(was, path);
        });
      }
      return said.data;
    },
    [cameBack, openInto],
  );

  /** A project whose open failed, put away: its row goes, until it is opened again. */
  const putAwayFailed = useCallback((path: string) => {
    failedOpens.current.delete(path);
    setComing((was) => was.filter((one) => one !== path));
    setLoads((was) => withoutLoad(was, path));
  }, []);

  /**
   * The operator said yes. The approval carries back the contribution they were shown, so it
   * is an answer to the question that was asked and not to whatever the project says by the
   * time the button is pressed.
   *
   * A refusal closes the dialog rather than keeping it up with a message: the one refusal
   * this command gives is "it changed while you were reading it", and the only honest repair
   * is to ask again about what it says now — which is what opening it again does.
   */
  const approveProject = useCallback(
    async (ask: Ask) => {
      const answer = await commands
        .approvePlane(ask.path, ask.contributes)
        .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
      setApproving((queue) => queue.filter((q) => q.path !== ask.path));
      if (answer.status === "error") {
        setOpenTrouble(answer.error);
        return;
      }
      setOpenTrouble(undefined);
      const plane = answer.data;
      setPlanes((was) => (was.includes(plane) ? was : [...was, plane]));
      setShowing({ at: "plane", plane });
      // The question a Retry raised (#5324): the yes puts its chats back too, and takes one press.
      if (askedByRetry.current.delete(ask.path)) void retryProject(plane);
      // A project the guided steps asked for is held behind their harness step (#1817): a repo's
      // where its first chat starts, any other at its root.
      if (stepsNow.current.awaiting) {
        const repo = madeAsking.current?.asking === ask.path ? madeAsking.current : undefined;
        stepsNow.current.arrived({
          plane,
          cwd: repo?.cwd ?? plane,
          workspace: repo?.workspace ?? OUTSIDE,
        });
      }
      // A repo opened into this project was waiting on this yes for its first chat.
      setFirstChat((was) =>
        was?.asking === ask.path ? { ...was, plane, asking: null, at: was.at + 1 } : was,
      );
      setShellAsk((was) =>
        was?.asking === ask.path ? { ...was, plane, asking: null, at: was.at + 1 } : was,
      );
    },
    [retryProject],
  );

  /** Lets go of one project. Its chats end, its record is written into it, and its tab goes.
   *  Nothing of the project on disk goes. Reached through {@link closeProject}, which asks
   *  first when there is anything to end. */
  /** Takes one project's tab out of this window, and nothing else: closing it and moving it to
   *  another window both end here. */
  const takeOut = useCallback((plane: string) => {
    setPlanes((was) => {
      const at = was.indexOf(plane);
      // Twice is once: the window that asked the close takes the tab out, and then hears the
      // core say `plane-closed` about the same project (#1242).
      if (at < 0) return was;
      const left = was.filter((held) => held !== plane);
      // The tab beside it comes to the front, which is `closeTab`'s rule one scope up. With
      // nothing left, the opener — the window has to stay useful with no project (#111).
      setShowing((on) =>
        on.at === "plane" && on.plane === plane
          ? left.length === 0
            ? { at: "opener" }
            : { at: "plane", plane: left[Math.max(at - 1, 0)] }
          : on,
      );
      return left;
    });
    // And the window forgets what that project had open: its report is about chats that have
    // just been ended, or that another window now draws, and a quit warning listing them here
    // would list them twice or list nothing.
    setReports((was) => {
      const { [plane]: gone, ...rest } = was;
      void gone;
      return rest;
    });
    // And the unsaved work its views held (#3929): asked about first where the close was this
    // window's, and never drawn here again.
    discardUnsavedIn(plane);
  }, []);

  const letGoOf = useCallback(
    async (plane: string): Promise<Ran> => {
      // The core takes the project out of what it holds as it is asked, then writes its record
      // and ends its chats off the window's thread (#1949), which can take a while. Its tab goes
      // now, so nothing in it is pressed again meanwhile: a second close of a project already
      // let go of is refused.
      const asked = commands
        .closePlane(plane)
        .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
      closingNow.current.set(plane, asked);
      setLettingGo((now) => now + 1);
      void asked.finally(() => {
        if (closingNow.current.get(plane) === asked) closingNow.current.delete(plane);
        setLettingGo((now) => now - 1);
      });
      takeOut(plane);
      const answer = await asked;
      if (answer.status === "error") return { ok: false, refused: answer.error };
      return { ok: true, said: `purlis let go of ${plane}. Nothing in it was changed.` };
    },
    [takeOut],
  );

  /** **A project's close or a quit waiting on the answer about the unsaved work it
   *  would lose** (#3929, `unsavedWork.ts`), asked before what it ends is. */
  const [unsavedAsk, setUnsavedAsk] = useState<UnsavedAsk>();
  const unsavedAskNow = useRef(unsavedAsk);
  /** Asks about `ask`'s work, unless a question about unsaved work is up already: that one is
   *  answered first, and this ask is one not taken (`kept`). */
  const askUnsaved = useCallback((ask: UnsavedAsk) => {
    if (unsavedAskNow.current !== undefined) return ask.kept?.();
    unsavedAskNow.current = ask;
    setUnsavedAsk(ask);
  }, []);
  const unsavedAnswered = useCallback(() => {
    unsavedAskNow.current = undefined;
    setUnsavedAsk(undefined);
  }, []);

  /** **Unsaved work across windows** (#4028): a project moved out takes its work along, and
   *  a quit asks in every window that holds some. */
  const { askAtQuit } = useUnsavedAcrossWindows({ planes, askUnsaved });

  /**
   * Moves one project into another window — a new one when `to` is null (charter#126).
   *
   * **Nothing is closed.** Its chats go on running in the core, and the window it arrives in
   * draws them from what the core has open, as a window that reloaded would, and its views'
   * unsaved work from what this window carried out (#4028). This window only takes its tab out.
   * A split window left holding nothing goes (`windows.rs`), and the main window left holding
   * nothing shows the opener.
   */
  const moveProject = useCallback(
    async (plane: string, to: string | null, unsavedAsked = false): Promise<Ran> => {
      // **Its views' unsaved work goes with it** (#4028): carried out before the move, and
      // registered again in the window it goes to. Where it cannot be carried, it is asked
      // about first, as before (#3929): the move would lose it.
      const work = unsavedAsked ? [] : unsavedIn(plane);
      const carried = work.length === 0 || (await carryOut(plane));
      if (!carried) {
        askUnsaved({ work, then: () => void moveProject(plane, to, true) });
        return { ok: true };
      }
      const answer = await commands
        .moveProjects([plane], plane, to)
        .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
      if (answer.status === "error") {
        if (work.length > 0) carriedBack(plane);
        return { ok: false, refused: answer.error };
      }
      takeOut(plane);
      return { ok: true };
    },
    [askUnsaved, takeOut],
  );

  /** The project whose close is waiting on the operator's answer (`ClosingProject`). */
  const [closing, setClosing] = useState<string>();

  /** Every project's report as of the last render, read when a close arrives rather than
   *  closed over, so the verb below stays one function. */
  const reportsNow = useRef(reports);
  useLayoutEffect(() => {
    reportsNow.current = reports;
  });

  /**
   * The `project.close:<plane>` row's verb: **ask first when the project has chats open**, and
   * let go of it at once when it has none — the operator's ruling on charter-app#239, where
   * Delete on a project's tab put "end every chat in it" one key away.
   *
   * Here, where the row is carried out, and not on any one button, so the `×`, Delete, the
   * tab's menu and the palette all ask it (`EndingChat` is the same rule one scope down). A
   * project that has not yet said what it has open is asked about too: "no tabs" there is
   * "not yet", the quit warning's rule. It answers `{ ok: true }` for a row it has only asked
   * about, as `PlaneView`'s `run` does.
   */
  const closeProject = useCallback(
    async (plane: string, unsavedAsked = false): Promise<Ran> => {
      // **Its views' unsaved work is asked about first** (#3929): then what the close ends. The
      // work goes with the project once it is let go of (`takeOut`).
      const work = unsavedAsked ? [] : unsavedIn(plane);
      if (work.length > 0) {
        askUnsaved({ work, then: () => void closeProject(plane, true) });
        return { ok: true };
      }
      const said = reportsNow.current[plane];
      // A task that waits on its request ends with the project, and most have no tab (#10654).
      if (said?.settled && said.ending.length === 0 && (said.waitingOnRequests ?? 0) === 0)
        return letGoOf(plane);
      setClosing(plane);
      return { ok: true };
    },
    [askUnsaved, letGoOf],
  );

  /**
   * Scaffolds a new project and takes it into this window — **through the same gate**.
   *
   * `create_project` writes the plane and then answers with `open_if_approved`'s own answer,
   * so this handles it exactly as `openInto` handles a recents row: a project, or the question
   * to ask first. A plane charter has just made is still one this machine has approved nothing
   * about (ADR 0035), so the ordinary end of this dialog is the trust dialog.
   *
   * A refusal stays IN the dialog rather than behind it: `init`'s refusal in a repository is
   * four lines naming what to do instead, and the operator is still standing at the box.
   */
  const makeProject = useCallback(
    async (
      path: string,
      planeIsThisRepo: boolean,
      adopt: string,
      protection: ProtectionWord | null,
      forge: ForgeWord | null = null,
    ) => {
      setMakingProject(true);
      setCreateForgeAsk(undefined);
      const answer = await commands
        .createProject(path, planeIsThisRepo, adopt === "" ? null : adopt, forge, null, protection)
        .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
      setMakingProject(false);
      if (answer.status === "error") {
        setCreateTrouble(answer.error);
        return;
      }
      const made = answer.data.opened;
      const protectionSaid = answer.data.protection_said;
      if (protectionSaid)
        setReport({ from: "setup.protection", refused: true, words: protectionSaid });
      if (made === null) {
        // The repo's remote did not say which forge (#839): asked in the dialog, and the
        // answer makes the project.
        const why = answer.data.asks_forge ?? "";
        setCreateForgeAsk({
          why,
          answer: (named) => void makeProject(path, planeIsThisRepo, adopt, protection, named),
        });
        return;
      }
      setCreating(false);
      setCreateTrouble(undefined);
      if (made.plane === null) {
        const ask = made.ask;
        if (ask)
          setApproving((queue) =>
            queue.some((q) => q.path === ask.path) ? queue : [...queue, ask],
          );
        return;
      }
      const opened = made.plane;
      setPlanes((was) => (was.includes(opened) ? was : [...was, opened]));
      setShowing({ at: "plane", plane: opened });
    },
    [],
  );

  /** What an opened repo puts in the window: its first chat, through the trust gate, and what
   *  taking it in did to the project's forges, where there is something to say (#1669). */
  const openedRepo = useCallback((repo: OpenedRepo) => {
    const { opened, workspace, cwd, harness, none_installed, instructions, forge_said } = repo;
    // Said once, on the window's line: the repo is open either way, and a forge that was not
    // added names its own fix (Settings › Project › Forges).
    const forge: Said | undefined = forge_said
      ? { from: "repo.forge", refused: false, words: forge_said }
      : undefined;
    // The Protection row's answer the core did not keep (Q241): the project is open all the same.
    // Said in the same breath as the forges' line, which it carries, so that one is kept under
    // Results rather than lost to a render that draws only the newer (#8500).
    if (repo.protection_said)
      setReport({
        from: "setup.protection",
        refused: true,
        words: repo.protection_said,
        ...(forge === undefined ? {} : { after: forge }),
      });
    else if (forge !== undefined) setReport(forge);
    const plane = opened.plane;
    const ask = opened.ask;
    setFirstChat((was) => ({
      workspace,
      cwd,
      harness,
      noneInstalled: none_installed,
      instructions,
      plane,
      asking: plane === null ? (ask?.path ?? null) : null,
      at: (was?.at ?? 0) + 1,
    }));
    if (plane === null) {
      if (ask) {
        madeAsking.current = { asking: ask.path, cwd, workspace };
        setApproving((queue) => (queue.some((q) => q.path === ask.path) ? queue : [...queue, ask]));
      }
      return;
    }
    setPlanes((was) => (was.includes(plane) ? was : [...was, plane]));
    setShowing({ at: "plane", plane });
    // The repo the guided steps asked for: held behind their harness step (#1817).
    if (stepsNow.current.awaiting) stepsNow.current.arrived({ plane, cwd, workspace });
  }, []);

  /**
   * Opens a repo into this machine's local project and asks for the first chat in it
   * (FR-4, #603). Nothing asks where the project goes: the core makes it in charter's own
   * directory when there is none, clones the repo into a workspace named after it, and
   * answers as `create_project` does — a project, or the trust question to ask first.
   *
   * Answers why nothing was opened (`refused`), or that the forge has to be asked first
   * (`asksForge`, #839), or neither when something was opened, so the first run and the New
   * project dialog can each keep the refusal or the question where the operator is standing.
   * `forge` is the answer to that question, on the call after it.
   */
  const openRepo = useCallback(
    async (
      path: string,
      template: TemplateChoice,
      protection: ProtectionWord | null,
      forge: ForgeWord | null = null,
    ): Promise<RepoTried> => {
      setOpeningRepo(true);
      const answer = await commands
        .openRepo(path, template, forge, protection)
        .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
      setOpeningRepo(false);
      if (answer.status === "error") return { refused: answer.error };
      if (answer.data.opened === null) return { asksForge: answer.data.asks_forge ?? "" };
      openedRepo(answer.data.opened);
      return {};
    },
    [openedRepo],
  );

  /**
   * The first run's repo, opened, with its refusal or its forge question kept on the first-run
   * screen. The question's answer opens it again, with the forge named.
   */
  const firstRunRepo = useCallback(
    (
      path: string,
      template: TemplateChoice,
      protection?: ProtectionWord,
      forge: ForgeWord | null = null,
    ) => {
      setRepoTrouble(undefined);
      setRepoForgeAsk(undefined);
      void openRepo(path, template, protection ?? null, forge).then(({ refused, asksForge }) => {
        setRepoTrouble(refused);
        if (asksForge !== undefined)
          setRepoForgeAsk({
            why: asksForge,
            answer: (named) => firstRunRepo(path, template, protection, named),
          });
      });
    },
    [openRepo],
  );

  /**
   * Create a project on this Mac: a project with no repo, in the folder its name gave it, with its
   * refusal kept on the page that asked. It comes through the trust gate, and the guided steps
   * take it up as they take up a repo opened there.
   *
   * **It lives only on this Mac, so nothing asks which forge** (#1810 story 8): with no repo to read
   * one from, the project is written with the first run's default (publishing leaves it: #4627).
   */
  const firstRunMake = useCallback(
    (
      folder: string,
      template: string | null,
      protection: ProtectionWord | undefined,
      forge: ForgeWord,
    ) => {
      setRepoTrouble(undefined);
      setRepoForgeAsk(undefined);
      setOpeningRepo(true);
      void commands
        .createProject(folder, false, null, forge, template, protection ?? null)
        .catch((err: unknown) => ({ status: "error" as const, error: String(err) }))
        .then((answer) => {
          setOpeningRepo(false);
          if (answer.status === "error") {
            setRepoTrouble(answer.error);
            return;
          }
          const made = answer.data.opened;
          const protectionSaid = answer.data.protection_said;
          if (protectionSaid)
            setReport({ from: "setup.protection", refused: true, words: protectionSaid });
          if (made === null) {
            setRepoForgeAsk({
              why: answer.data.asks_forge ?? "",
              answer: (named) => firstRunMake(folder, template, protection, named),
            });
            return;
          }
          if (made.plane === null) {
            const ask = made.ask;
            if (ask)
              setApproving((queue) =>
                queue.some((q) => q.path === ask.path) ? queue : [...queue, ask],
              );
            return;
          }
          const plane = made.plane;
          setPlanes((was) => (was.includes(plane) ? was : [...was, plane]));
          setShowing({ at: "plane", plane });
          if (stepsNow.current.awaiting)
            stepsNow.current.arrived({ plane, cwd: plane, workspace: "" });
        });
    },
    [],
  );

  /** The same, from the New project dialog, which closes once the repo is open. */
  const dialogRepo = useCallback(
    (path: string, protection: ProtectionWord | null, forge: ForgeWord | null = null) => {
      setCreateTrouble(undefined);
      setCreateForgeAsk(undefined);
      // The New project dialog lays out no template: the first run is where one is chosen
      // (FR-17).
      void openRepo(path, { kind: "no-template" }, protection, forge).then(
        ({ refused, asksForge }) => {
          if (asksForge !== undefined)
            setCreateForgeAsk({
              why: asksForge,
              answer: (named) => dialogRepo(path, protection, named),
            });
          else if (refused === undefined) setCreating(false);
          else setCreateTrouble(refused);
        },
      );
    },
    [openRepo],
  );

  /**
   * "Sign in to GitHub" or "Sign in to GitLab" on the first run (FR-4, W10's "detected and
   * offered"): the local project is opened — made first when there is none, and through the
   * trust gate — and `<cli> auth login` is typed into a shell tab at its root. The forge CLI's
   * own login, in a tab the operator can leave; nothing here asks anything. `cli` is the one the
   * core's first-run row names (`gh`, `glab`). With no repo to read, the forge whose sign-in
   * was pressed is the one a project made here tracks (#839).
   */
  const signInToForge = useCallback(async (row: ForgeRow): Promise<string | undefined> => {
    const cli = row.cli;
    const answer = await commands
      .openLocalProject(row.forge)
      .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
    if (answer.status === "error") return answer.error;
    const { plane, ask } = answer.data;
    setShellAsk((was) => ({
      plane,
      asking: plane === null ? (ask?.path ?? null) : null,
      typed: `${cli} auth login`,
      at: (was?.at ?? 0) + 1,
    }));
    if (plane === null) {
      if (ask)
        setApproving((queue) => (queue.some((q) => q.path === ask.path) ? queue : [...queue, ask]));
      return undefined;
    }
    setPlanes((was) => (was.includes(plane) ? was : [...was, plane]));
    setShowing({ at: "plane", plane });
    return undefined;
  }, []);

  const onReport = useCallback((plane: PlaneId, mine: PlaneReport) => {
    setReports((was) => (was[plane] === mine ? was : { ...was, [plane]: mine }));
  }, []);
  /** Each project's session rows, which travel apart from its report (#1160): a record written
   *  hands up its two rows without the project view being drawn to build its catalogue. */
  const [sessionRows, setSessionRows] = useState<Record<string, readonly Offer[]>>({});
  const onSessionRows = useCallback((plane: PlaneId, rows: readonly Offer[]) => {
    setSessionRows((was) => {
      if ((was[plane] ?? []).length === 0 && rows.length === 0) return was;
      return was[plane] === rows ? was : { ...was, [plane]: rows };
    });
  }, []);

  /**
   * **Where every way into Settings lands** (#9997, `settings/show.ts`): the window resolves the
   * target project (the one asked for, else the one in front), brings it to the front, and shows
   * Settings over the window at the level asked for, the link's group at its place with the
   * keyboard sent there (`settings/entering.ts`). With no project open, only You can be shown. A
   * chat origin is given the tab window the press was in.
   *
   * **The entry gate** (spec #9987 § The kept-view rule at entry): a project that leaves the front
   * while something is drawn over the window loses its kept view, so Settings shows only once
   * nothing is. The title bar's popover is closed in the same press; a dialog the press was made
   * in is closed (a way in from inside a dialog leaves it); anything else over the window is
   * waited for, up to {@link PATIENCE}, and a way in that waited longer is dropped. What a tab
   * window asked (`ask_settings_in_holder`) waits until nothing is (spec #9987 story 68): the
   * person was not in this window when they asked. One way in waits at a time: a later one takes
   * its place, and leaving Settings lets it go.
   */
  const tabWindowNumber = tabWindow?.number;
  const settingsWaiting = useRef<ReturnType<typeof setTimeout>>(undefined);
  /** Whether a tab window's ask waits for what is open over this window, which is said while it
   *  does (`OpensOnceClosed`). A way in made here waits only for its own press's surface to go. */
  const [waitSaid, setWaitSaid] = useState(false);
  /** Lets go of a way in that waits, and of the line that says so. */
  const stopWaiting = useCallback(() => {
    clearTimeout(settingsWaiting.current);
    settingsWaiting.current = undefined;
    setWaitSaid(false);
  }, []);
  useEffect(() => {
    /** Shows Settings here at `at`, in `plane`: at once, or once nothing is drawn over the
     *  window, if that is within `patience` milliseconds. */
    const showHere = (at: SettingsAt, plane: PlaneId | undefined, patience: number) => {
      const show = () => {
        // A project closed while the way in waited is no target any more.
        if (plane !== undefined && !planesNow.current.includes(plane)) return;
        const workspace = at.level === "workspace" ? at.workspace : undefined;
        const level = at.level === "workspace" && workspace === undefined ? "project" : at.level;
        const place = settingsPlace(level, plane, workspace);
        const link = at.link;
        if (link !== undefined) linkToGroup(place, link.group, link.setting, link.control);
        if (plane !== undefined && plane !== inFrontNow.current) setShowing({ at: "plane", plane });
        setSettings({ level, plane, workspace, link, origin: at.origin, shows: true });
        forgetSettingsNote();
        if (plane !== undefined && workspace !== undefined)
          rememberShownWorkspace(plane, workspace);
        enterSettings(place);
      };
      stopWaiting();
      closeTheSwitch();
      const slot = projectSlotNow.current;
      if (slot === null || !drawnOverTheWindow(slot)) return show();
      const asked = Date.now();
      const tryNow = () => {
        settingsWaiting.current = undefined;
        // The project it asked for was closed meanwhile: nothing opens, so nothing waits.
        if (plane !== undefined && !planesNow.current.includes(plane)) return stopWaiting();
        // The slot is drawn unconditionally for as long as the window is, and this wait is
        // cleared as the window goes, so it is never out of the document here with a dialog up.
        if (!drawnOverTheWindow(slot)) {
          stopWaiting();
          return show();
        }
        setWaitSaid(patience === Number.POSITIVE_INFINITY);
        const waited = Date.now() - asked;
        // Looked at often while a press's own surface closes, then seldom while a dialog is
        // answered: a tab window's ask may wait for as long as the person takes.
        if (waited < patience)
          settingsWaiting.current = setTimeout(tryNow, waited < PATIENCE ? 30 : 250);
      };
      settingsWaiting.current = setTimeout(tryNow, 0);
    };
    const stopHearing = hearSettingsShown((at: SettingsAt) => {
      const front = inFrontNow.current;
      const plane = at.plane ?? front;
      if (plane === undefined && at.level !== "you") return;
      // A project this window does not hold is no target: its Settings is another window's.
      if (plane !== undefined && !planesNow.current.includes(plane)) return;
      const origin: SettingsOrigin | undefined =
        at.origin === undefined
          ? undefined
          : {
              ...at.origin,
              ...(tabWindowNumber === undefined ? {} : { window: tabWindowNumber }),
            };
      // **A tab window shows no Settings of its own** (#10012, spec #9987 story 67): the window
      // holding its project comes to the front and shows it there.
      if (tabWindowNumber !== undefined && plane !== undefined) {
        void commands
          .askSettingsInHolder(inTheHolder({ ...at, origin }, plane))
          .catch((err: unknown) => ({ status: "error" as const, error: String(err) }))
          .then((asked) => {
            // Nothing shows here, so a refusal is said, never dropped (docs/ui-copy.md).
            if (asked.status === "error")
              setReport({ from: "settings.holder", refused: true, words: asked.error });
          });
        return;
      }
      closeTheSwitch();
      const pressedIn = dialogPressedIn();
      if (pressedIn !== undefined) closeTheDialog(pressedIn);
      showHere({ ...at, origin }, plane, PATIENCE);
    });
    // What a tab window of a project this window holds asked (`ask_settings_in_holder`): shown
    // once nothing is open over this window, however long the person takes to close it (spec
    // #9987 story 68). A window that cannot listen (a unit test whose core refuses everything)
    // hears nothing: caught where it is made, so the refusal is never an unhandled rejection.
    const listening = listen<SettingsInHolder>(SETTINGS_ASKED_HERE, ({ payload }) => {
      if (!planesNow.current.includes(payload.plane)) return;
      // **⌘, there while Settings shows that project here raises it, never changes it** (story
      // 69): the window has come forward, and what shows, Back included, stays. A link still
      // lands, and so does another project's ⌘,. The project shown is the one in front, which a
      // rail press moves without a new way in (`settings.plane` stays the one asked for).
      if (
        settingsNow.current.shows &&
        payload.plane === inFrontNow.current &&
        payload.link === null &&
        payload.origin === null
      )
        return;
      showHere(fromTheTabWindow(payload), payload.plane, Number.POSITIVE_INFINITY);
    }).catch(() => undefined);
    return () => {
      stopHearing();
      void listening.then((stop) => stop?.());
    };
  }, [tabWindowNumber, rememberShownWorkspace, forgetSettingsNote, stopWaiting]);
  useEffect(() => () => clearTimeout(settingsWaiting.current), []);
  /** **Closes Settings**: the work comes back as it was, the keyboard where it was in it. A way
   *  in still waiting at the entry gate is let go with it, or it would show Settings again. */
  const closeSettings = useCallback(() => {
    stopWaiting();
    setSettings((was) => (was.shows ? { ...was, shows: false } : was));
    forgetSettingsNote();
  }, [forgetSettingsNote, stopWaiting]);
  /**
   * **Leaves Settings**, then does `then`: closed at once, unless work that goes with Settings is
   * registered (a pool's sign-in that runs, #10005, spec #9987 story 65), which is asked about
   * first. Every way out comes here: Done, Esc, ⌘,, the hand, Back and each ask that leaves.
   * Keep editing leaves nothing, does nothing of `then`, and is told to `kept`. Discard and leave
   * lets that work go before Settings closes, so a sign-in the person chose to end is cancelled,
   * not handed to the core to finish as one whose strip only went is (#10170).
   */
  const leaveSettings = useCallback(
    (then?: () => void, kept?: () => void) => {
      const leave = () => {
        closeSettings();
        then?.();
      };
      const goes = unsavedNow().filter((one) => one.goesWithSettings === true);
      if (!settingsNow.current.shows || goes.length === 0) return leave();
      askUnsaved({
        work: goes,
        then: () => {
          discardGoingWithSettings();
          leave();
        },
        kept,
      });
    },
    [askUnsaved, closeSettings],
  );
  /**
   * **A change written while Settings shows for a chat** (#10002): where the group on screen
   * applies only at a chat's start, Back's chat offers to restart before it types Try again.
   * Heard from the levels' writes (`written.ts`) and from the window's sandbox commands
   * (`sandboxAsked.ts`), which the Network, Allowed and Your level pages send themselves. That
   * signal says a command returned, not that it wrote: a failed one counts too, which at worst
   * offers a restart the chat did not need, never a plain Try again that misses a change.
   */
  useEffect(() => {
    const changed = () => {
      const now = settingsNow.current;
      const place = settingsPlaceNow.current;
      if (!now.shows || now.origin === undefined || place === undefined) return;
      const group = groupShownAt(place);
      if (group === undefined || !appliesAtStart(group)) return;
      setSettings((was) =>
        was.shows && !was.startsOnlyChanged ? { ...was, startsOnlyChanged: true } : was,
      );
    };
    const stopWritten = hearWritten(changed);
    const stopSandbox = onSandboxCommand(changed);
    return () => {
      stopWritten();
      stopSandbox();
    };
  }, []);
  /**
   * **Back to the chat** (#10002, spec #9987 § Back to the chat): Settings closes, the chat's
   * project comes to the front with the chat shown and the keyboard in it, and the chat offers
   * Try again, or Restart chat and try again after a change only its next start takes. A chat in
   * a tab window is shown there: the project's `showChat` asks `press_elsewhere`, which raises
   * the tab window holding it (spec #9987 story 54).
   */
  const backToTheChat = useCallback(() => {
    const { origin, startsOnlyChanged } = settingsNow.current;
    if (origin === undefined) return;
    const { plane, chat } = origin;
    // An ask that leaves Settings: closed first, the chat shown once its project has settled in
    // front, so the keyboard lands in it after the work has put back its own focus.
    leaveSettingsFor({
      plane,
      go: () => {
        // Offered only once Settings is left: Keep editing on its question offers nothing.
        offerRetry(plane, chat, startsOnlyChanged === true);
        void reportsNow.current[plane]?.run({
          id: `settings.back:${chat}`,
          title: "Back to the chat",
          available: true,
          reason: "",
          does: { verb: "showChat", session: chat },
        });
        giveKeyboardTo(plane, chat);
      },
    });
  }, []);
  /**
   * **The ask that leaves Settings, waiting** (#10012, `settings/leaving.ts`): Settings is closed
   * first, and the ask runs once its project is in front, settled, and offers its row. One per
   * window: a later ask takes its place, and a retarget before it runs drops it.
   */
  const [leaving, setLeaving] = useState<LeavingAsk>();
  /** Under Settings, closes it first; then brings `plane` to the front and runs `open` there. */
  const leaveSettingsToOpen = useCallback(
    (plane: string, open: () => void) =>
      leaveSettingsFor({
        plane,
        go: () => {
          setShowing({ at: "plane", plane });
          open();
        },
      }),
    [],
  );
  useEffect(
    () =>
      hearLeaving((ask) => {
        if (!settingsNow.current.shows) return ask.go();
        if (!planesNow.current.includes(ask.plane)) return;
        leaveSettings(() => {
          // An ask about another of this window's projects brings it forward as Settings closes.
          if (ask.plane !== inFrontNow.current) setShowing({ at: "plane", plane: ask.plane });
          setLeaving(ask);
        });
      }),
    [leaveSettings],
  );

  /** Shows `plane`'s Saving tab, once its project is in front. */
  const showSaving = useCallback(
    (plane: PlaneId) => setSavingAsk((was) => ({ plane, at: (was?.at ?? 0) + 1 })),
    [],
  );

  const windowDoes = useMemo<WindowDoing>(
    () => ({
      // Not a retarget: under Settings, it closes Settings first (spec #9987 T1's stopgap).
      openProject: () => leaveSettings(() => setShowing({ at: "opener" })),
      retryProject,
      createProject: () => {
        setCreateTrouble(undefined);
        setCreating(true);
      },
      showExtensions: () => setExtensions(true),
      toggleFocusMode,
      installCli,
      selectProject: (plane: string) => setShowing({ at: "plane", plane }),
      switchProject: () => setSwitcherAsk((was) => was + 1),
      closeProject,
      moveProject,
      // Pinned once Settings is left: Keep editing on its question pins nothing.
      pinProject: (plane: string, pinned: boolean) =>
        new Promise<Ran>((done) =>
          leaveSettings(
            () => done(pinProject(plane, pinned)),
            () => done({ ok: true }),
          ),
        ),
      openSettings: (plane: string) => showSettings({ level: "project", plane }),
      // Saving is a tab: under Settings, it closes it first (`leaving.ts`).
      openSaving: (plane: string) => leaveSettingsToOpen(plane, () => showSaving(plane)),
      // A pool's setup runs in Settings › Pools (#10265).
      openPoolSetup: (plane: string) => void goOnSettingUpAPool(plane),
      // ⌘, and Settings… (SE-16) open at the focused level (SE-23): the focused workspace's,
      // else the project's (the plane root is not a workspace), else You with no project.
      showSettingsAtFocus: () => {
        const plane = inFrontNow.current;
        if (plane === undefined) return showSettings({ level: "you" });
        const focused = reportsNow.current[plane]?.workspaces?.focused;
        const workspace = focused === undefined || focused === OUTSIDE ? undefined : focused;
        showSettings(
          workspace === undefined
            ? { level: "project", plane }
            : { level: "workspace", plane, workspace },
        );
      },
      openYourSettings: () => showSettings({ level: "you" }),
      quit: () => void commands.askToQuit().catch(() => undefined),
    }),
    [
      closeProject,
      leaveSettings,
      leaveSettingsToOpen,
      showSaving,
      moveProject,
      pinProject,
      retryProject,
      toggleFocusMode,
    ],
  );

  /**
   * **Follows a link into a You group, or into a project's** (SE-22, `settings/links.ts`): a
   * You group opens in the project in front, or over the Welcome with none. A project's
   * group — what an alert about that project names in its Inbox (NO-6) — brings that project to
   * the front and opens its Settings there; one about no project opens nothing. Never through
   * Settings… (⌘,), which opens at the level that is focused rather than the one the link names.
   */
  const openSettingsAt = useCallback((group: string, about?: PlaneId, setting?: string) => {
    const level = levelOf(group);
    // The setting itself, where the row names one: the link focuses its control (#1289).
    const link: SettingsLink = setting === undefined ? { group } : { group, setting };
    if (level === "project" && about !== undefined) showSettingsLink(link, about);
    else if (level === "you") showSettingsLink(link);
  }, []);

  /**
   * **Follows a refusal's way to its setting** (#1201): the link beside the last action's words,
   * on the line under the title bar or in the palette, in the project in front, at the link's
   * level and group. A refusal of the person's own action has no origin (spec #9987).
   */
  const followSaid = useCallback((link: SettingsLink) => showSettingsLink(link), []);

  /** What the alerts' ways out do in the window (NO-6), from whichever project's Inbox. */
  const alertsDo = useMemo<InboxAlertsDo>(
    () => ({
      openSettings: openSettingsAt,
      openProject: (path: string) => void openInto(path, true),
      openSaving: windowDoes.openSaving,
      openPoolSetup: windowDoes.openPoolSetup,
      reread: rereadAlerts,
      openInboxOf: (plane: PlaneId) => {
        setShowing({ at: "plane", plane });
        setInboxAsk((was) => ({ plane, at: (was?.at ?? 0) + 1 }));
      },
    }),
    [openInto, openSettingsAt, rereadAlerts, windowDoes],
  );
  const alerts = useMemo<WindowAlerts>(
    () => ({ reading: alertsRead, planes, nameOf: calledOn, does: alertsDo }),
    [alertsRead, planes, alertsDo],
  );
  /** Each project's view is handed its own, so an alert moving in one draws that one alone. */
  const alertsOfEach = useAlertsOfEach(alerts);

  // Which plane this launch opened — asked once, and the answer the first tab is built from.
  // The core resolved the working directory once to get it; nothing asks again.
  useEffect(() => {
    // A split window is not a launch: it was made to hold what was moved into it, and the
    // working directory was resolved once, for the main window (ADR 0034).
    if (split) {
      setLaunch({ plane: null, here: false, reason: "" });
      return;
    }
    void commands
      .planeAtLaunch()
      .then((it) =>
        setLaunch({
          plane: it.plane,
          // A directory it could read, that is in no plane, versus nothing to go on.
          here: it.from !== null,
          reason: it.why ?? "purlis has no plane open.",
        }),
      )
      // A command can also fail outright, with no answer of its own to give.
      .catch((err: unknown) => setLaunch({ plane: null, here: true, reason: String(err) }));
  }, [split]);

  /**
   * The window set the last quit left behind, put back (ADR 0033, spec decision 28).
   *
   * **Each project goes through `openInto`, which is the gate.** Opening one starts the
   * programs its reopen record names, so a restore may not be a way past the ask — a project
   * that has started contributing more than what was approved raises the same dialog it would
   * have raised from a recents row, and the rest of the restore carries on around it.
   *
   * **A project that has moved or is gone is dropped with a line saying so, never an error
   * dialog.** The core decides that; this draws the lines.
   *
   * Run once, after the launch has answered, and only then — the launch's own project is
   * attached by the core before there is a window, and its tab has to be the first one.
   *
   * **And not before the operator has answered the launch's question** (charter-app#250):
   * reopen every session, or start fresh. The core holds the launch's own project back until
   * `relaunch` has the answer, and the projects below are opened only after it, so nothing
   * starts while the question is up. A launch with nothing to put back asks nothing and
   * answers "Reopen all" itself — which is also what a question the core could not read
   * answers, because the other answer is the one that throws work away.
   */
  const restored = useRef(false);
  useEffect(() => {
    if (launch === undefined || restored.current) return;
    restored.current = true;
    // **A split window restores nothing and asks nothing.** It draws what was moved into it,
    // which the core already holds for it (`projects_handed`) — and asks again after a reload,
    // which is how a reloaded split window comes back with its tabs.
    if (split) {
      void (async () => {
        try {
          // A tab window draws its project's tabs that are its own, and nothing else.
          const tab = await commands.tabWindowHanded().catch(() => null);
          if (tab) {
            setTabWindow(tab);
            setPlanes([tab.plane]);
            setShowing({ at: "plane", plane: tab.plane });
            return;
          }
          const held = await commands.projectsHanded().catch(() => null);
          if (held) {
            setPlanes(held.planes);
            const front = held.active === null ? undefined : held.planes[held.active];
            if (front !== undefined) setShowing({ at: "plane", plane: front });
          }
        } finally {
          setRestoring(false);
          restoreOver.settle();
        }
      })();
      return;
    }
    void (async () => {
      try {
        const asked = await commands
          .relaunchAsk()
          .catch(() => ({ status: "error" as const, error: "" }));
        const question = asked.status === "ok" ? asked.data : null;
        const choice: RelaunchChoice = question
          ? await new Promise<RelaunchChoice>((answer) =>
              setRelaunchAsking({
                question,
                answer: (chosen) => {
                  setRelaunchAsking(undefined);
                  answer(chosen);
                },
              }),
            )
          : "ReopenAll";
        // Awaited, so the launch's project has its chats registered before its tab asks what it
        // holds: each is drawn at once, as restoring, and starts behind the window
        // (`restoring.rs`).
        await commands.relaunch(choice).catch(() => undefined);
        // The launch's own project, which the core already opened and has now put the record
        // back for. Its tab is first and it is the one in front: the operator ran charter THERE.
        const opened = launch.plane;
        if (opened !== null) {
          setPlanes((was) => (was.includes(opened) ? was : [...was, opened]));
          setShowing({ at: "plane", plane: opened });
          // Loading until the core says it is back (#5323), unless this window held it before a
          // reload, when its opening is long over and nothing more will be said of it.
          void commands
            .showWindowHolding(opened)
            .catch(() => null)
            .then((holder) => {
              if (holder === own) return;
              const since = Date.now();
              setLoads((was) =>
                was[opened] === undefined ? { ...was, [opened]: { kind: "loading", since } } : was,
              );
            });
        }
        const answer = await commands
          .planesToRestore()
          .catch(() => ({ status: "error" as const, error: "" }));
        const back = answer.status === "ok" ? answer.data : undefined;
        setNotRestored(back?.dropped ?? []);
        setGoneAtLaunch(back?.gone ?? []);
        // A gone project dismissed at an earlier launch stays dismissed only while the core
        // still says it is gone: asked once, whether or not the opener is drawn (#1291).
        if (goneKept().length > 0)
          void commands
            .recentPlanes()
            .then((recents) => {
              if (recents.status !== "ok") return;
              const stillGone = (recents.data?.gone ?? []).map((one) => one.path);
              settleGone(stillGone);
              settleGoneKept(stillGone);
            })
            .catch(() => undefined);
        const [first, ...splits] = back?.windows ?? [];
        // **Every remembered project opens side by side** (#5323): each has its row at once,
        // loading, in its remembered order; the one in front is asked first and at most four
        // open at a time (`projectLoads.inTurn`). Each is still opened through `openInto`, the
        // gate, and goes in among the window's projects at its remembered place as it answers.
        const here = first?.planes ?? [];
        const frontPath =
          first?.active === null || first?.active === undefined ? undefined : here[first.active];
        rememberedNow.current = opened === null ? [...here] : [opened, ...here];
        setRemembered(rememberedNow.current);
        const waiting = here.filter((path) => path !== opened);
        setComing(waiting);
        const since = Date.now();
        setLoads((was) => {
          const next = { ...was };
          for (const path of waiting) next[path] ??= { kind: "loading", since };
          return next;
        });
        /** One of this window's projects answered: its row its own, and in front when it is
         *  the one the person chose or the one remembered there. */
        const arrived = (path: string, plane: PlaneId | undefined, error: string | undefined) => {
          cameBack(path, plane, error);
          if (plane === undefined) return;
          // The remembered front tab, unless the launch already named one: a terminal launch
          // inside a project is the operator saying which project he means, and it outranks an
          // arrangement from yesterday. A project the person chose while it waited outranks both.
          if (
            chosen.current === path ||
            (chosen.current === undefined && opened === null && path === frontPath)
          )
            setShowing({ at: "plane", plane });
        };
        // **Every other remembered window comes back as a window of its own** (ADR 0033,
        // amended 2026-09-26), its projects opened in the same turn. Each is still opened here,
        // through the same gate — a project that raises the trust question asks it in this
        // window, and lands here once approved — and only then moved into its window. The
        // launch's own project stays here.
        const elsewhere = splits
          .flatMap((window) => window.planes)
          .filter((path) => !here.includes(path));
        const answered = new Map<string, PlaneId | undefined>();
        const going = inTurn([...new Set([...here, ...elsewhere])], frontPath, async (path) => {
          const mine = here.includes(path);
          let error: string | undefined;
          const plane = await openInto(
            path,
            false,
            false,
            mine ? (said) => (error = said) : undefined,
          );
          answered.set(path, plane);
          if (mine) arrived(path, plane, error);
          return plane;
        });
        turn.current = going;
        await going.done;
        turn.current = undefined;
        for (const window of splits) {
          const openedThere: PlaneId[] = [];
          let inFrontThere: PlaneId | null = null;
          for (const [at, path] of window.planes.entries()) {
            const plane = answered.get(path);
            if (plane === undefined || plane === launch.plane || here.includes(path)) continue;
            openedThere.push(plane);
            if (at === window.active) inFrontThere = plane;
          }
          if (openedThere.length > 0)
            await commands.moveProjects(openedThere, inFrontThere, null).catch(() => undefined);
        }
      } finally {
        // Whatever happened, the restore is over. A window that stayed `restoring` would
        // never write its arrangement down and would warn on every quit for the rest of the
        // day, which is a worse failure than the one that caused it.
        // A project whose open failed keeps its row and its place, for its Retry (#5324).
        const failed = [...failedOpens.current];
        setComing(failed);
        if (failed.length === 0) {
          rememberedNow.current = [];
          setRemembered([]);
        }
        chosen.current = undefined;
        setRestoring(false);
        restoreOver.settle();
      }
    })();
  }, [cameBack, launch, openInto, own, restoreOver, split]);

  // Nothing is ever drawn on a project this window does not hold. `showing` is set from
  // several places — a close, a restore, an approval — and a plane that went in between
  // would otherwise leave the window pointed at a project with no `PlaneView` behind it.
  // **And a project the guided steps hold behind their harness step is not drawn yet** (#1817):
  // the steps are, until the person picks a harness or skips it.
  const inFront =
    showing.at === "plane" && planes.includes(showing.plane) && showing.plane !== steps.holding
      ? showing.plane
      : undefined;
  // **What the forge poller paces itself to** (W3b, #735): a Work view drawn in the project in
  // front (W6), that project, or something else. Every window hidden is the core's own reading.
  useMergeFocus(
    mergeFocusOf({
      workView: inFront !== undefined && reports[inFront]?.workView === true,
      project: inFront,
    }),
  );
  /** Whether the opener — and the window's own palette with it — is what this window draws.
   *  Only once the core has said what the launch resolved and the restore has finished
   *  opening what it remembered: both are about to decide whether there is a project here. */
  const openerUp = inFront === undefined && launch !== undefined && !restoring;
  /** Run chats on another machine was pressed on the welcome (#4484): Pool setup opens over the
   *  next project that comes to the front, since it reads a project's personas and workspaces. A project another
   *  launch or another window hands this one takes it back, so only the person's own open from
   *  the welcome opens Pool setup. */
  const [runElsewhereNext, setRunElsewhereNext] = useState(false);
  // Needs you's Open Pool setup, on the entry that a cluster is ready (#4496).
  useEffect(() => {
    const heard = (event: Event) => {
      const plane = (event as CustomEvent<{ plane?: unknown }>).detail?.plane;
      if (typeof plane === "string") windowDoes.openPoolSetup(plane);
    };
    window.addEventListener(OPEN_POOL_SETUP_ASK, heard);
    return () => window.removeEventListener(OPEN_POOL_SETUP_ASK, heard);
  }, [windowDoes]);
  useEffect(() => {
    if (!runElsewhereNext || inFront === undefined) return;
    setRunElsewhereNext(false);
    windowDoes.openPoolSetup(inFront);
  }, [runElsewhereNext, inFront, windowDoes]);
  // A project arriving while the Welcome's Settings shows keeps it, at You, now over that
  // project (spec #9987 story 80): leaving lands on it.
  useLayoutEffect(() => {
    inFrontNow.current = inFront;
  }, [inFront]);
  useLayoutEffect(() => {
    settingsNow.current = settings;
  }, [settings]);
  /** **Settings covers the window** (#10011): it shows, and there is a project under it. */
  const covered = settings.shows && inFront !== undefined;
  // The ask that left Settings runs once its project is in front again, settled, and offers its
  // row; another project in front first drops it, and so does Settings shown again
  // (`leaving` above).
  //
  // **An ask with no row runs in the commit that closes Settings** (accepted in #10012's review,
  // a deviation from spec #9987's "when the target's report has settled"): a sign-in or sign-out
  // shell, the theme chat, the Inbox and Saving name no catalogue row, and their project's report
  // was settled before Settings showed, since the project stayed in front under it, so nothing is
  // waited for. Only a project brought forward by the ask waits for its report to settle again.
  const leavingReport = leaving === undefined ? undefined : reports[leaving.plane];
  useEffect(() => {
    if (leaving === undefined) return;
    if (settings.shows || inFront !== leaving.plane) return setLeaving(undefined);
    if (leavingReport?.settled !== true) return;
    const row = leaving.row;
    if (row !== undefined && !leavingReport.offers.some((one) => one.id === row && one.available))
      return;
    setLeaving(undefined);
    leaving.go();
  }, [leaving, leavingReport, settings.shows, inFront]);
  // A row its project never offers (a chat with no row here) is not waited for for ever.
  useEffect(() => {
    if (leaving === undefined) return;
    const drop = setTimeout(
      () => setLeaving((was) => (was === leaving ? undefined : was)),
      LEAVING_PATIENCE,
    );
    return () => clearTimeout(drop);
  }, [leaving]);
  /**
   * **The workspace Settings' Workspace select holds, and the level it shows** (spec #9987 §
   * Targeting): the workspace an explicit entry, a pick or a chip named in the project in front,
   * else the last one shown in that project, which the window remembers per project, else its
   * focused workspace, else its first. A name the project does not have (an entry naming a
   * workspace it never had, or one removed while Settings was at another level or hidden) is
   * passed over; until the project's names are read, a name an entry or a pick gave is taken
   * as given. The select offers every workspace of the project, pinned or not; the Workspace
   * level falls back to Project where it has none.
   */
  const workspacesInFront = inFront === undefined ? undefined : reports[inFront]?.workspaces;
  const focusedInFront = workspacesInFront?.focused;
  const shownBefore = inFront === undefined ? undefined : lastShownWorkspace.get(inFront);
  const named = settings.plane === inFront ? settings.workspace : undefined;
  const settingsWorkspace =
    (named !== undefined &&
    (workspacesInFront === undefined || workspacesInFront.names.includes(named))
      ? named
      : undefined) ??
    (shownBefore !== undefined && workspacesInFront?.names.includes(shownBefore) === true
      ? shownBefore
      : undefined) ??
    (focusedInFront === undefined || focusedInFront === OUTSIDE ? undefined : focusedInFront) ??
    workspacesInFront?.names[0];
  const settingsLevel =
    inFront === undefined
      ? "you"
      : settings.level === "workspace" && settingsWorkspace === undefined
        ? "project"
        : settings.level;
  /**
   * **The last project closed under Settings** (spec #9987 story 78): Settings stays, at You, as
   * the no-project Settings, and stays at You when a project opens again (story 80).
   */
  useEffect(() => {
    if (inFront === undefined && settings.level !== "you")
      setSettings((was) => ({ ...was, level: "you", plane: undefined, workspace: undefined }));
  }, [inFront, settings.level]);
  /** The workspaces whose unsaved draft went with them in the last reading, until one of the two
   *  effects after the next says so. */
  const draftsLost = useRef<readonly { plane: PlaneId; workspace: string }[]>([]);
  /** Each project's workspaces as last read. */
  const draftedNames = useRef<ReadonlyMap<PlaneId, readonly string[]>>(new Map());
  /**
   * **A workspace's draft follows it** (#10005): through a rename, in any of the window's
   * projects and whether or not Settings shows, and away with a workspace removed outside the
   * window. It runs before the effect that moves Settings itself, whose note says what went.
   */
  useEffect(() => {
    const seen = new Map<PlaneId, readonly string[]>();
    for (const plane of planes) {
      const before = draftedNames.current.get(plane);
      const names = reports[plane]?.workspaces?.names ?? before;
      if (names === undefined) continue;
      seen.set(plane, names);
      if (before === undefined || before === names) continue;
      const lost = draftsFollow(plane, before, names);
      draftsLost.current = [
        ...draftsLost.current,
        ...lost.map((workspace) => ({ plane, workspace })),
      ];
    }
    draftedNames.current = seen;
  }, [planes, reports]);
  /**
   * **The workspace Settings shows, gone from its project** (#10004, spec #9987 stories 73 and
   * 74), seen as the project's workspaces are read again. The window is told of no rename, and a
   * workspace carries nothing that outlives its name (its folder moves with it), so a rename is
   * told from a removal by the names alone: the shown one went, exactly one other came in the
   * same reading, and no other went. Settings follows that one. Anything else is a removal:
   * Settings moves to the Project level and says so.
   */
  const workspacesSeen = useRef<{ plane?: PlaneId; names?: readonly string[]; shown?: string }>({});
  const namesInFront = workspacesInFront?.names;
  useEffect(() => {
    const was = workspacesSeen.current;
    workspacesSeen.current = { plane: inFront, names: namesInFront, shown: settingsWorkspace };
    if (was.plane !== inFront) return forgetSettingsNote();
    const before = was.names;
    if (before === undefined || namesInFront === undefined || before === namesInFront) return;
    if (!settings.shows || settings.level !== "workspace" || inFront === undefined) return;
    const gone = was.shown;
    if (gone === undefined || namesInFront.includes(gone)) return;
    const renamed = renameIn(before, namesInFront);
    if (renamed !== undefined) {
      const { to } = renamed;
      setSettings((now) => ({ ...now, plane: inFront, workspace: to, link: undefined }));
      setLastShownWorkspace((now) =>
        now.get(inFront) === gone ? new Map(now).set(inFront, to) : now,
      );
      return;
    }
    setSettings((now) => ({ ...now, level: "project", workspace: undefined, link: undefined }));
    setNoteDismissed(undefined);
    const others = draftsLost.current.filter(
      (one) => one.plane !== inFront || one.workspace !== gone,
    );
    const went = others.length < draftsLost.current.length;
    draftsLost.current = others;
    setSettingsNote({
      plane: inFront,
      cause: `settings-workspace-gone:${gone}`,
      words: `${gone} was removed${went ? ", and its settings draft went with it" : ""}. Showing the project's settings.`,
    });
  }, [
    inFront,
    namesInFront,
    settingsWorkspace,
    settings.shows,
    settings.level,
    forgetSettingsNote,
  ]);
  // A draft gone with a workspace Settings was not showing is said on the window's own line.
  useEffect(() => {
    const lost = draftsLost.current;
    if (lost.length === 0) return;
    draftsLost.current = [];
    setReport({
      from: "settings.draft-gone",
      refused: true,
      words: lost
        .map(({ workspace }) => `${workspace} was removed, and its settings draft went with it.`)
        .join(" "),
    });
  }, [planes, reports]);
  /** **The note Settings' head says**, if any: the shown workspace removed, or the Workspace
   *  level asked of a project with no workspace (spec #9987 story 75), until it is dismissed. */
  const noteSaid = !settings.shows
    ? undefined
    : settings.level === "workspace" && inFront !== undefined && namesInFront?.length === 0
      ? {
          cause: `settings-no-workspace:${inFront}`,
          words: `${calledOn(inFront)} has no workspace. Showing the project's settings.`,
        }
      : settingsNote !== undefined && settingsNote.plane === inFront && settingsLevel === "project"
        ? settingsNote
        : undefined;
  const settingsNoteShown = noteSaid?.cause === noteDismissed ? undefined : noteSaid;
  /** **Back to the chat this way in came from** (#10002): offered while that chat is open, named
   *  with its project where Settings shows another. */
  const backFrom = settings.origin;
  const backChat =
    backFrom === undefined
      ? undefined
      : reports[backFrom.plane]?.fleet?.find((one) => one.session === backFrom.chat);
  const backOffered =
    backFrom === undefined || backChat === undefined
      ? undefined
      : {
          label:
            backFrom.plane === inFront
              ? `Back to ${backChat.name}`
              : `Back to ${backChat.name} in ${calledOn(backFrom.plane)}`,
          onBack: backToTheChat,
        };
  useLayoutEffect(() => {
    settingsPlaceNow.current = settingsPlace(settingsLevel, inFront, settingsWorkspace);
  }, [settingsLevel, inFront, settingsWorkspace]);
  /** **The Workspace select, a chip or a switcher's row picked `workspace` of `plane`**: Settings
   *  shows it, at the level it is at (the level changes only when the person picks another). */
  const pickSettingsWorkspace = useCallback(
    (plane: PlaneId, workspace: string) => {
      setSettings((was) => ({ ...was, plane, workspace, link: undefined }));
      rememberShownWorkspace(plane, workspace);
    },
    [rememberShownWorkspace],
  );
  // The profiles of the project the palette is over are read as it opens, and again when another
  // project comes to front under it (#1201); never as it closes (#4351).
  useEffect(() => {
    if (paletteOpen && inFront !== undefined) readProfileNames(inFront);
  }, [paletteOpen, inFront, readProfileNames]);
  // **Each switch is timed by the window itself** (`switchClock.ts`): once it has drawn the
  // project that came to the front, which is here, and the doctor's dialog lists what it took.
  useLayoutEffect(() => {
    if (inFront !== undefined) switched(inFront);
  }, [inFront]);
  /** About's Licences (#1719): opened as a tab of the project in front, which takes the ask.
   *  With none in front the ask is left, and About draws them in place. */
  useEffect(() => {
    const asked = (event: Event) => {
      const plane = inFrontNow.current;
      if (plane === undefined) return;
      event.preventDefault();
      setLicencesAsk((was) => ({ plane, at: (was?.at ?? 0) + 1 }));
    };
    window.addEventListener(OPEN_LICENCES, asked);
    return () => window.removeEventListener(OPEN_LICENCES, asked);
  }, []);
  /** What the project in front last said about itself, when it has said anything yet. The
   *  palette lists its catalogue and runs its rows, so a row reaches that project's live
   *  arrangement and no other's. */
  const saying = inFront === undefined ? undefined : reports[inFront];
  /** What the palette lists for the project in front: its catalogue, with its session rows. */
  const rowsInFront = inFront === undefined ? undefined : sessionRows[inFront];
  const paletteOffers = useMemo(
    () => (saying === undefined ? undefined : withSessionRows(saying.offers, rowsInFront ?? [])),
    [saying, rowsInFront],
  );
  /** The workspace the project in front is on, when it is on one (charter-app#281): its
   *  `workspace.json` is a layer of the theme the window draws, between the project's two files. */
  const workspaceInFront = saying?.workspace;
  /** The project in front once it knows which workspace it is on — its plane read — and not
   *  before: asked for the project alone first, the window would draw the project's theme and
   *  then repaint in the workspace's a moment later, a flash at every launch. */
  const settledInFront = saying?.read === true ? inFront : undefined;
  /** What the project in front has on in that workspace (charter-app#253, #280), for the one
   *  thing that is the window's and not a project's to draw: the theme. */
  const onInFront = useExtensionsOn(settledInFront, workspaceInFront);
  /** Why that could not be read, asked twice (#4822): the theme is still asked for, with none of
   *  its extensions on, and the window says why an extension's theme may not be drawn. */
  const unreadInFront = useExtensionsOnUnread(settledInFront, workspaceInFront);
  /** The theme the project in front picked there (charter-app#273, #281): `null` when nothing
   *  picked one. */
  const pickInFront = useProjectTheme(settledInFront, workspaceInFront);
  // The theme the window draws: the project and workspace in front's, or yours while Settings
  // shows (`windowTheme.ts`).
  useWindowTheme({
    inFront,
    workspace: workspaceInFront,
    on: onInFront,
    unread: unreadInFront,
    pick: pickInFront,
    restoring,
    settingsShows: settings.shows,
  });
  // And the workspace in front's colour on the window's accent and focus ring (charter-app#281),
  // live on every switch. The terminal is not told: nothing it draws is tinted.
  // Not while Settings shows, which is drawn in your own theme (`windowTheme.ts`).
  const colourInFront = settings.shows ? null : (saying?.colour ?? null);
  // Before the paint, as your theme is drawn (#10250): Settings is never painted in its colour.
  useLayoutEffect(() => {
    drawTint(colourInFront);
  }, [colourInFront]);
  /** What the last action answered: the newer of the project in front's answer and this
   *  window's own (#1669), so a window sentence is not hidden by an older project one. */
  const said = useLatestSaid(inFront, saying?.said, report);
  /** The result whose notice was closed: it stays closed until the next result (#3344). */
  const [closedSaid, setClosedSaid] = useState<Said>();
  /**
   * **What Settings' head says** (#10012, spec #9987 story 51): a result said since Settings
   * last showed, until it is closed. The project's status bar, where a result pops otherwise, is
   * under Settings. Kept as React keeps a value from the last draw: set again as Settings comes
   * and goes, so a result from before it showed is not said in it.
   */
  const [saidAtEntry, setSaidAtEntry] = useState<{
    shows: boolean;
    front: string | undefined;
    said?: Said;
  }>({ shows: false, front: undefined });
  // Taken again when the rail changes the project: its last answer is from before, too.
  if (saidAtEntry.shows !== settings.shows || saidAtEntry.front !== inFront)
    setSaidAtEntry({ shows: settings.shows, front: inFront, said });
  const saidInSettings =
    settings.shows && said !== undefined && said !== saidAtEntry.said && said !== closedSaid
      ? said
      : undefined;
  /** Every result said, kept for the Inbox's Notices under Results (#3344). */
  const { kept: keptResults, drop: dropResult } = useKeptResults(said, inFront);
  const resultsInFront = useMemo(() => resultsFor(keptResults, inFront), [keptResults, inFront]);
  /** The newest result while it stands (#6004): kept, or a line still under way. Said aloud
   *  until it is dismissed, wherever it is dismissed. */
  const saidStanding =
    said !== undefined && (passing(said) || keptResults.some((one) => one.said === said))
      ? said
      : undefined;
  /** The title bar's chips of the project in front, which a notice about a workspace hangs from
   *  (#3648, `noticePlace.ts`). */
  const chipsInFront = useMemo(
    () =>
      workspacesInFront === undefined
        ? []
        : chipsOf({
            pins: workspacesInFront.pins,
            dormant: workspacesInFront.dormant,
            focused: workspacesInFront.focused,
          }),
    [workspacesInFront],
  );
  /** **"X is gone, kept dormant", on its dormant chip** (#3651): the same line the Notices
   *  centre lists, with its Forget, and dismissed in the one per-project record both read. */
  const {
    dismissed: dismissedInFront,
    dismiss: dismissInFront,
    showAgain: showAgainInFront,
  } = useDismissals(inFront ?? "");
  const dormantInFront = workspacesInFront?.dormant;
  const forgetInFront = workspacesInFront?.forget;
  /** **The workspaces behind the current layout** (#3650): the project's `reinit` alert, by the
   *  names the core gave it, so each one's chip hangs it. */
  // Their names as one string first, so a reading that names the same ones (every poll) draws
  // nothing again.
  const behindNamed = useMemo(() => {
    if (inFront === undefined || alertsRead.at !== "read") return "";
    const read = alertsRead.planes.find((one) => one.plane === inFront);
    return (read?.alerts ?? [])
      .filter((one) => one.way.kind === "fix" && one.way.id === LAYOUT_FIX)
      .flatMap((one) => (Array.isArray(one.workspaces) ? one.workspaces : []))
      .join("\n");
  }, [alertsRead, inFront]);
  const behindInFront = useMemo(
    () => (behindNamed === "" ? [] : behindNamed.split("\n")),
    [behindNamed],
  );
  /** Its Update, pressed from a chip's card: the Inbox row's own fix, the one state both read
   *  for the project in front (`alertFix.ts`), then every project's alerts read again, so the
   *  line goes from both once the layout is mended. */
  const layoutFix = useAlertFix(inFront ?? "", LAYOUT_FIX, LAYOUT_FIX_LABEL, rereadAlerts);
  const layoutSaid = layoutFix.said;
  const layoutBusy = layoutFix.busy;
  /** The press, through a ref, so the lines are not drawn again for each new closure. */
  const applyLayout = useRef(layoutFix.apply);
  useLayoutEffect(() => {
    applyLayout.current = layoutFix.apply;
  });
  const staleInFront = workspacesInFront?.standing;
  const standingInFront = useMemo<StandingNotice[]>(
    () => [
      ...(dormantInFront ?? [])
        .filter((name) => !dismissedInFront.has(dormantCause(name)))
        .map((name) => ({
          workspace: name,
          cause: dormantCause(name),
          says: dormantSays(name),
          fixes: [{ label: "Forget", onPress: () => forgetInFront?.(name) }],
          dismiss: () => dismissInFront(dormantCause(name)),
        })),
      // **A stale repo** (#1985, #3650): read and dismissed by the project, the Inbox's line.
      ...(staleInFront ?? []),
      // **A layout behind** (#3650): goes when it is mended, as the Inbox's alert does, so it has
      // no Dismiss there or here. Its Update mends every workspace behind, as it does there.
      ...behindInFront.map((name): StandingNotice => ({
        workspace: name,
        cause: `alert:reinit:${name}`,
        says: `${name} is behind the current layout. ${layoutUpdates(name, behindInFront)}${layoutSaid === undefined ? "" : ` ${layoutSaid}`}`,
        fixes: [
          {
            label: LAYOUT_FIX_LABEL,
            busy: layoutBusy,
            onPress: () => applyLayout.current(LAYOUT_FIX),
          },
        ],
        kind: "warning",
        tone: layoutSaid === undefined ? "news" : "trouble",
      })),
    ],
    [
      dormantInFront,
      dismissedInFront,
      dismissInFront,
      forgetInFront,
      staleInFront,
      behindInFront,
      layoutSaid,
      layoutBusy,
    ],
  );
  /** **Every ask the registry derives, in every project** (#1690): what the hand's number
   *  counts, and where it opens the Inbox. */
  const registry = useAsks(planes);
  /** **Brings chat `session` of the project in front forward** (#3652): a ✋ dot's press, whose
   *  chat answers its question on its own band. The same `showChat` a Go of the Inbox runs. */
  const bringChat = useCallback((session: number) => {
    const plane = inFrontNow.current;
    if (plane === undefined) return;
    setShowing({ at: "plane", plane });
    void reportsNow.current[plane]?.run({
      id: `needs.show:${session}`,
      title: "Show the chat that asks",
      available: true,
      reason: "",
      does: { verb: "showChat", session },
    });
    // The asking chat types next even where it was in front already: `showChat` hands the
    // keyboard over only when its pane changes, and the press was on the ✋ (#3652's review).
    giveKeyboardTo(plane, session);
  }, []);
  /** The notices hung from those chips: a view onto the kept results, so a dismissal in either
   *  place is one (#3648); and the ✋ of a chat asking to remove a chip's workspace (#3652). */
  const seenInFront = seenAt !== undefined && seenAt.plane === inFront ? seenAt.rows : undefined;
  const chipNotices = useChipNotices({
    asks: inFront === undefined ? undefined : registry.held[inFront],
    bring: bringChat,
    said,
    kept: keptResults,
    plane: inFront,
    chips: chipsInFront,
    drop: dropResult,
    onSettings: followSaid,
    standing: standingInFront,
    // A dormant chip's press asks for its line again, dismissed or not (#3651).
    bringBack: (workspace) => {
      if (dormantInFront?.includes(workspace) === true) showAgainInFront(dormantCause(workspace));
    },
  });
  /** **The status bar's card** (#3653): the project's and the app's results, its own list alone,
   *  which keeps while the chips change, so the project's view handed it is drawn again only when
   *  what the status bar shows does. It stays drawn under the palette, as a chip's card does: the
   *  palette is modal and gives the keyboard back where it was as it closes (#3653's review). */
  const statusList = chipNotices.on.get(AT_STATUS);
  const statusUp = chipNotices.open === AT_STATUS;
  const { show: showNotices, hide: hideNotices, dismiss: dismissNotice } = chipNotices;
  /** **What is New on the chips and the status item** (ADR 0121 decision 10, #6004): read from
   *  the seen record of the project in front, which its Notices centre keeps. */
  const freshNotices = useMemo(
    () => freshOn(chipNotices.on, (key) => seenInFront?.isNew(key) === true),
    [chipNotices.on, seenInFront],
  );
  const chipNoticesNow = useMemo<ChipNotices>(
    () => ({ ...chipNotices, fresh: freshNotices }),
    [chipNotices, freshNotices],
  );
  const statusFresh = freshNotices.has(AT_STATUS);
  const statusNotices = useMemo<ChipNotices>(
    () => ({
      on: new Map(statusList === undefined ? [] : [[AT_STATUS, statusList]]),
      open: statusUp ? AT_STATUS : undefined,
      fresh: statusFresh ? ONLY_STATUS : undefined,
      show: showNotices,
      hide: hideNotices,
      dismiss: dismissNotice,
      onSettings: followSaid,
    }),
    [statusList, statusUp, statusFresh, showNotices, hideNotices, dismissNotice, followSaid],
  );
  const windowLines = useMemo(
    () => ({
      at: setInboxLinesAt,
      count: windowLinesListed,
      resultsAt: setResultsAt,
      results: resultsInFront.length,
    }),
    [windowLinesListed, resultsInFront.length],
  );

  // What this window holds and what it has in front, told to the core. It buys two things: a
  // notification about a chat in a project the operator is NOT looking at is sent rather than
  // suppressed, and the arrangement is written into this machine's store so the next cold
  // launch puts it back.
  //
  // **Not while the restore is still running.** The store is where the arrangement comes
  // FROM, so a window that reported "I hold nothing" on its first render would wipe the very
  // record it is about to read.
  useEffect(() => {
    // A tab window holds no project of its own: its project window does (#4768).
    if (restoring || tabWindow !== null) return;
    const at = inFront === undefined ? -1 : planes.indexOf(inFront);
    void commands.windowHoldsPlanes({ planes, active: at < 0 ? null : at }).catch(() => undefined);
  }, [inFront, planes, restoring, tabWindow]);

  // A second launch handed its directory over (ADR 0033). It goes through the same opener
  // every other path uses, so the trust ask is the same ask — and it opens as another project
  // tab rather than being said on screen, which is what tabs were the missing half of.
  useEffect(() => {
    const listening = listen<string>("open-plane", (event) => {
      // Not the person's own open from the welcome: Run chats on another machine waits on.
      setRunElsewhereNext(false);
      void restoreOver.done.then(() => openInto(event.payload, true));
    }).catch(() => undefined);
    return () => void listening.then((stop) => stop?.()).catch(() => undefined);
  }, [openInto, restoreOver]);

  // Projects moved into this window from another, or handed back by a split window that was
  // closed (charter#126). They are already open in the core; this window only draws them.
  useEffect(() => {
    const listening = listen<{ planes: PlaneId[]; front: PlaneId | null }>(
      "projects-arrived",
      (event) => {
        const { planes: arrived, front } = event.payload;
        setRunElsewhereNext(false);
        setPlanes((was) => [...was, ...arrived.filter((plane) => !was.includes(plane))]);
        if (front !== null) setShowing({ at: "plane", plane: front });
      },
    ).catch(() => undefined);
    return () => void listening.then((stop) => stop?.()).catch(() => undefined);
  }, []);

  // How each project's opening came out, as the core finishes it (#5322): its row's loading mark
  // clears, or says how many of its chats came back (#5323).
  useEffect(() => {
    const listening = listen<ProjectReady>(PROJECT_READY, (event) => {
      const { plane, outcome } = event.payload;
      setLoads((was) => ({ ...was, [plane]: loadOf(outcome) }));
    }).catch(() => undefined);
    return () => void listening.then((stop) => stop?.()).catch(() => undefined);
  }, []);

  // A row loading 15 s with no answer says it is still loading (#5323): the words move on at the
  // first such moment ahead, and only then.
  useEffect(() => {
    const ahead = Object.values(loads)
      .filter((load) => load.kind === "loading")
      .map((load) => load.since + STILL_LOADING_AFTER)
      .filter((at) => at > loadsAt);
    if (ahead.length === 0) return;
    const timer = setTimeout(() => setLoadsAt(Date.now()), Math.min(...ahead) - Date.now());
    return () => clearTimeout(timer);
  }, [loads, loadsAt]);

  // The core let go of a project (#1242): by this window's own `×`, which has already taken
  // it out, or behind this window's back — the UI RPC, another window. Either way it is not
  // drawn a moment longer: its tab, its chats and its views go, and what comes next comes to
  // the front, as a close from here would.
  useEffect(() => {
    const listening = listen<{ plane: PlaneId }>("plane-closed", (event) =>
      takeOut(event.payload.plane),
    ).catch(() => undefined);
    return () => void listening.then((stop) => stop?.()).catch(() => undefined);
  }, [takeOut]);

  // Cold start ends when a person can see the window, which is the frame after the one this
  // paints in. The core answers with why that took as long as it did, when it took longer
  // than the limit, and with nothing at all otherwise — so on an ordinary launch this is one
  // IPC call that changes nothing. Nothing about the window depends on the marker arriving:
  // a window that cannot send it is still a window.
  useEffect(() => {
    let gone = false;
    const frame = requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        if (gone) return;
        void commands
          .firstFrame()
          .then((why) => {
            if (!gone && why) setSlowStart(why);
          })
          .catch(() => undefined);
        // The first frame is on screen: the theme's faces are asked for now (#3034).
        facesAfterTheFirstFrame();
      }),
    );
    return () => {
      gone = true;
      cancelAnimationFrame(frame);
    };
  }, []);

  // What a quit would end, across every project this window holds. A warning that counted
  // only the project on screen would understate what it is about to end by however many
  // projects the operator had merged into the window.
  const ending = useMemo<Ending[]>(
    () => planes.flatMap((plane) => reports[plane]?.ending ?? []),
    [planes, reports],
  );
  /** Whether the core has answered, for every project, what it already had open. Before that
   *  "no tabs" is "not yet", and quitting on it would end chats the window had not drawn. */
  const settled =
    launch !== undefined && !restoring && planes.every((plane) => reports[plane]?.settled);

  // Read at the moment the event arrives rather than closed over, so the one listener below
  // is registered once and never torn down and rebuilt mid-quit. Every window's, not only this
  // one's (charter#126): it is set below, once the other windows' share is known.
  const atQuit = useRef({ settled, ending });

  // Something asked the app to quit: the menu, the tray, or Cmd-Q. The answer is the
  // operator's, and it is given here because this is where what would be ended is known.
  useEffect(() => {
    // The catch is attached here and not in the cleanup: a window that cannot listen is
    // still a window, and a rejection nothing is holding yet is an unhandled one.
    const askToQuit = () => {
      // Nothing to end is nothing to warn about — but only once every project has said what
      // it has open. Before that, no tabs means "not yet", and quitting on it would end every
      // chat the window had not drawn.
      if (atQuit.current.settled && atQuit.current.ending.length === 0)
        void commands.quit().catch(() => undefined);
      else setAsking(true);
    };
    const listening = listen("quit-asked", () => {
      // **The unsaved work of every window's views is asked about first** (#3929, #4028): this
      // window's, then each split window's, there. Keep editing is a quit not taken, which the
      // core is told as the warning's Not now tells it.
      askAtQuit(askToQuit, () => void commands.quitCancelled().catch(() => undefined));
    }).catch(() => undefined);
    // Unlistening can fail too — the window may be going away under it — and a cleanup
    // that throws into nothing is an unhandled rejection, not a diagnosis.
    return () => void listening.then((stop) => stop?.()).catch(() => undefined);
  }, [askAtQuit]);

  // The app menu's Settings… (`⌘,`), which is the core's (`lifecycle.rs`) and says so with an
  // event, as its Quit does. The same verb the palette row runs, but it **toggles**: a second
  // ⌘, leaves Settings (#10011). **Ignored under a dialog** (spec #9987 § The kept-view rule at
  // entry): the person is answering it. The title bar's popover is no such dialog, and the way
  // in closes it.
  useEffect(() => {
    const listening = listen("settings-asked", () => {
      if (settingsNow.current.shows) {
        // A dialog over Settings keeps it, as a dialog over the work keeps Settings out (spec
        // #9987: ⌘, is ignored while a dialog is up); the title bar's popover is closed with it.
        const switched = closeTheSwitch();
        if (!switched && openOverSettings(document.querySelector(`[${SETTINGS_COVER}]`))) return;
        return leaveSettings();
      }
      const slot = projectSlotNow.current;
      if (!closeTheSwitch() && slot !== null && drawnOverTheWindow(slot)) return;
      windowDoes.showSettingsAtFocus();
    }).catch(() => undefined);
    return () => void listening.then((stop) => stop?.()).catch(() => undefined);
  }, [windowDoes, leaveSettings]);

  const quit = useCallback(() => {
    setAsking(false);
    void commands.quit().catch(() => undefined);
  }, []);

  /** Not now: the core is told, so the next ask warns again instead of quitting outright. */
  const dontQuit = useCallback(() => {
    setAsking(false);
    void commands.quitCancelled().catch(() => undefined);
  }, []);

  /**
   * What the window itself can do, for the surfaces that are drawn with no project in front.
   *
   * **The refusals are the point** (charter-app#111): outside a project the app stays useful
   * and refuses to start a chat, in charter's own words, rather than opening one somewhere it
   * guessed. Every other verb here belongs to a row the catalogue already marks unavailable
   * with no tabs and no plane, so it can only be reached by a surface that ignored
   * `available` — which `perform` checks again anyway.
   */
  const nowhere = (): Ran => ({
    ok: false,
    refused: "purlis has no plane open, so there is nowhere to start a chat.",
  });
  const windowDoing = useMemo<Doing>(
    () => ({
      // A refusal, not a silence: `perform` hands it back, `run` keeps it, and the palette
      // draws it beside the row that was pressed. Nothing is written to a second piece of
      // state that would then have to be cleared when a project arrives.
      newChat: () => undefined,
      newTab: () => undefined,
      newShell: () => undefined,
      newBrowser: () => undefined,
      split: () => undefined,
      splitTab: () => undefined,
      closePane: () => undefined,
      closeTab: () => undefined,
      closeOtherTabs: () => undefined,
      selectTab: () => undefined,
      renameChat: () => undefined,
      renameTab: () => undefined,
      linkWorkItem: () => undefined,
      startFresh: () => undefined,
      restartChat: () => undefined,
      restartWithoutSandbox: () => undefined,
      restartInSandbox: () => undefined,
      moveChat: () => undefined,
      endChat: async () => nowhere(),
      askPersona: () => undefined,
      useSkill: () => undefined,
      listLinks: () => undefined,
      showChatSkills: () => undefined,
      openStudioChat: () => undefined,
      unlinkWorkItem: async () => nowhere(),
      focusWorkspace: () => undefined,
      pickClone: () => undefined,
      focusBranch: () => undefined,
      focusRepo: () => undefined,
      newBranch: () => undefined,
      cloneMissing: async () => nowhere(),
      askDropMembership: () => undefined,
      forgetFailedClone: () => undefined,
      newChatIn: () => undefined,
      startChatOnItem: () => undefined,
      // Both are rows the catalogue marks unavailable with no plane — there is nowhere to make
      // a workspace and no workspace to delete — so `perform` refuses them before either of
      // these is reached. They exist because `Doing` is one shape for every surface.
      createWorkspace: () => undefined,
      removeWorkspace: () => undefined,
      showChat: () => undefined,
      focusChat: () => undefined,
      reopenTask: async () => nowhere(),
      reopenClosedChat: async () => nowhere(),
      paneBack: () => undefined,
      showChatTasks: () => undefined,
      ownTab: () => undefined,
      beside: () => undefined,
      sendBack: () => undefined,
      showBrief: () => undefined,
      answerQuestion: () => undefined,
      // The queue is a project's, and there is no project here to have one.
      ignoreNeedsYou: async () => nowhere(),
      cancelSmartClose: async () => nowhere(),
      dismissStopped: () => undefined,
      stopChat: () => undefined,
      stopAllTasks: () => undefined,
      endTask: () => undefined,
      // A view is shown in a project's tab, and there is no project here. The rows that open one
      // do not exist without a plane, for the same reason the workspace rows above do not.
      openView: () => undefined,
      openViewBeside: () => undefined,
      // A session record is resumed into a project, and there is no project here: its rows are
      // a project's catalogue's, and this one lists none.
      resumeSession: async () => nowhere(),
      // A memory is a project's, and its tab is shown in one: there is no project here, and no
      // memory rows in this catalogue.
      openMemory: () => undefined,
      editMemory: () => undefined,
      archiveMemory: async () => nowhere(),
      moveMemory: async () => nowhere(),
      newMemory: () => undefined,
      keepTab: () => undefined,
      // An extension's action runs in a project, and there is no project here: its rows are
      // a project's catalogue's, and this one lists none.
      runAction: async () => nowhere(),
      // No plane, no vaults: both rows are unavailable without one.
      pickVault: () => undefined,
      createVault: () => undefined,
      removeVault: () => undefined,
      // No plane, no personas and no workspace: every row these answer is unavailable.
      createPersona: () => undefined,
      removePersona: () => undefined,
      setPersonaProfile: () => undefined,
      editPersona: async () => nowhere(),
      closeTodo: async () => nowhere(),
      forgetTodo: async () => nowhere(),
      reopenTodo: async () => nowhere(),
      forgetDoneTodo: async () => nowhere(),
      // No plane, no browsers of its chats (#2022).
      pinBrowser: async () => nowhere(),
      handBrowser: async () => nowhere(),
      stopBrowser: async () => nowhere(),
      openBrowserTimeline: () => undefined,
      pinTab: async () => nowhere(),
      moveToWindow: async () => nowhere(),
      tileAll: () => undefined,
      moveTo: () => undefined,
      zoomPane: () => undefined,
      undoLayout: () => undefined,
      pinWorkspace: async () => nowhere(),
      moveWorkspacePin: async () => nowhere(),
      pinProject: windowDoes.pinProject,
      removeWorktree: async () => nowhere(),
      mergeWorktree: async () => nowhere(),
      declareWorktreeDone: async () => nowhere(),
      sendKey: async () => nowhere(),
      openProject: windowDoes.openProject,
      createProject: windowDoes.createProject,
      showExtensions: windowDoes.showExtensions,
      // A side's views are a project's: with none open there is no side to show (#1673).
      showSideView: () => undefined,
      toggleRegion: () => undefined,
      installCli: windowDoes.installCli,
      selectProject: windowDoes.selectProject,
      switchProject: windowDoes.switchProject,
      closeProject: windowDoes.closeProject,
      moveProject: windowDoes.moveProject,
      openSettings: windowDoes.openSettings,
      openSaving: windowDoes.openSaving,
      openPoolSetup: windowDoes.openPoolSetup,
      // A workspace is a project's: the one Settings covers, from the palette under it.
      openWorkspaceSettings: (workspace: string) => {
        const plane = inFrontNow.current;
        if (plane !== undefined) showSettings({ level: "workspace", plane, workspace });
      },
      switchLive: () => undefined,
      renameWorkspace: () => undefined,
      showSettingsAtFocus: windowDoes.showSettingsAtFocus,
      openYourSettings: windowDoes.openYourSettings,
      // No workspace is focused with no project, so there is nothing to read again.
      readAgain: () => undefined,
      // Nor a finished task, which is a project's.
      taskBranch: () => undefined,
      // A curation chat is opened in a project, and there is no project here.
      curate: async () => nowhere(),
      quit: windowDoes.quit,
      // A file row is a project's: there is no branch here to have one.
      copyPath: async () => nowhere(),
      revealPath: async () => nowhere(),
      saveWithTheProject: async () => nowhere(),
      pinToWorkspace: async () => nowhere(),
      openInEditor: async () => nowhere(),
      shellInFolder: () => undefined,
      startChatHere: async () => nowhere(),
      addToChat: () => undefined,
    }),
    [windowDoes],
  );

  /**
   * The projects in the order the strip draws them: **pinned first** (ADR 0039).
   *
   * The same rule the chat strip follows (`tabs.tabsIn`) and for the same reason: nothing
   * moves that the operator did not move, and within each group the order is untouched.
   */
  const drawn = useMemo(
    () => [
      ...projects.filter((one) => pinnedProjects.includes(one.plane)),
      ...projects.filter((one) => !pinnedProjects.includes(one.plane)),
    ],
    [pinnedProjects, projects],
  );

  /**
   * The projects in the order the operator was last in them, the one in front first (FR-27).
   *
   * **The switcher's order, and nothing else's.** The strip's order never moves under the
   * operator's hand (ADR 0039); a switcher is a list read once, aimed at the last project, so
   * that the key and Enter is a switch back. Held for this window and never written down: it
   * is what this sitting did, and a cold launch starts it again from the project in front.
   */
  const [recent, setRecent] = useState<PlaneId[]>([]);
  // **Held still while Settings covers the window** (spec #9987 § Shape): the rail changes what
  // Settings shows there, and a visit through Settings is no visit, so it neither reorders the
  // switcher nor pushes a kept view out. Leaving Settings is the visit.
  useEffect(() => {
    if (inFront === undefined || covered) return;
    setRecent((was) => (was[0] === inFront ? was : [inFront, ...was.filter((p) => p !== inFront)]));
  }, [inFront, covered]);
  /**
   * **The projects that stay drawn while another is in front** (`projectShown.ts`): the ones the
   * person was in last, so going back to one puts its view in the window as it was left and
   * builds nothing. Bounded, so a window holding many projects keeps the views of a few.
   */
  const keptDrawn = useMemo(() => keptOf(recent, planes), [recent, planes]);
  /** Where the project in front's view is put: an element of the window's, between its notices
   *  and whatever is drawn after the projects. */
  const [projectSlot, setProjectSlot] = useState<HTMLElement | null>(null);
  const projectSlotNow = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    projectSlotNow.current = projectSlot;
  }, [projectSlot]);
  /**
   * **Where the keyboard was in the work**, the last element in the project slot that had it:
   * where it goes back to as Settings is left (story 20), the work's element being out of the
   * document while Settings covers it.
   */
  const lastInTheWork = useRef<Element | null>(null);
  useEffect(() => {
    const heard = (event: FocusEvent) => {
      if (event.target instanceof Element && projectSlot?.contains(event.target))
        lastInTheWork.current = event.target;
    };
    window.addEventListener("focusin", heard);
    return () => window.removeEventListener("focusin", heard);
  }, [projectSlot]);
  /**
   * **Where the keyboard goes as Settings is left** (#10000, spec #9987 § Keys and focus, story
   * 45): back to the control that opened it, the last in the work to have the keyboard, if it is
   * still in the project in front; else to that project's usual focus, its focused pane's chat or
   * first control; else to a chat's input.
   */
  const wasCovered = useRef(covered);
  useEffect(() => {
    const before = wasCovered.current;
    wasCovered.current = covered;
    if (!before || covered) return;
    const back = lastInTheWork.current;
    const slot = projectSlotNow.current;
    if (back instanceof HTMLElement && slot?.contains(back) === true) {
      if (document.activeElement !== back) back.focus({ preventScroll: true });
      if (document.activeElement === back) return;
    }
    const pane = slot?.querySelector(".pane-frame[data-focused], .pane.focused");
    const usual =
      pane?.querySelector<HTMLElement>(`[${CHAT_KEYBOARD}] textarea`) ??
      pane?.querySelector<HTMLElement>('[data-scope="view-frame"][data-part="root"]') ??
      // Only what Tab reaches: an element of tabindex -1 is for a script to focus, never a
      // place the keyboard is left on.
      pane?.querySelector<HTMLElement>('button, [tabindex]:not([tabindex="-1"])') ??
      slot?.querySelector<HTMLElement>(`[${CHAT_KEYBOARD}] textarea`);
    usual?.focus({ preventScroll: true });
  }, [covered]);

  /** The rows the project strip draws. The same rows `catalogue` splices into the palette —
   *  one place the words and the availability are written down (`actions.projectRows`). */
  /**
   * **The rail's rows while a launch puts projects back** (#5323): the projects drawn, and among
   * them, at their remembered places, the ones still waiting for their open. The open ones keep
   * `drawn`'s order exactly, so each is still at its own place in the rows below.
   */
  const railProjects = useMemo<Project[]>(() => {
    if (coming.length === 0) return drawn;
    const pinned = drawn.filter((one) => pinnedProjects.includes(one.plane));
    const slots = [
      ...pinned.map((one) => one.plane),
      ...railOrder(
        remembered.filter((one) => !pinnedProjects.includes(one)),
        drawn.filter((one) => !pinnedProjects.includes(one.plane)).map((one) => one.plane),
        coming,
      ),
    ];
    let next = 0;
    return slots.map((plane) =>
      coming.includes(plane) ? { plane, name: calledOn(plane) } : drawn[next++],
    );
  }, [coming, drawn, pinnedProjects, remembered]);
  /** How a project's load is going, as its row on the rail says it. */
  const loadOfRow = useCallback(
    (project: Project) => {
      const load = loads[project.plane];
      const says = loadSaid(load, loadsAt);
      if (!isLoading(load) && says === undefined) return undefined;
      return {
        loading: isLoading(load),
        failed: isFailed(load),
        says,
        retry: offersRetry(load, loadsAt),
      };
    },
    [loads, loadsAt],
  );
  /** A project still waiting its turn, chosen on the rail: it is opened next, and in front. */
  const chooseComing = useCallback((path: string) => {
    chosen.current = path;
    turn.current?.toFront(path);
  }, []);

  const strip = useMemo(
    () => projectRows(drawn, inFront, pinnedProjects, split),
    [drawn, inFront, pinnedProjects, split],
  );

  /**
   * **The switcher's rows** (FR-27): the strip's own `Switch to project …` rows — so the words,
   * the reason the one in front cannot run and what a row does are written once — in the order
   * the operator was last in each, with the path as the note, because two projects can share a
   * directory name and the name is all the row shows.
   */
  /**
   * ⌘P's files (FM-7): the scope ladder from the window's focus — the branch the project in
   * front has picked, that project, every open project — and a found file opened in its own
   * project, brought to the front. None while no project is open.
   */
  const branchInFront = saying?.branch;
  const files = useMemo(
    () =>
      planes.length === 0
        ? undefined
        : {
            ladder: scopeLadder(inFront, branchInFront, planes.length),
            nameOf: calledOn,
            onOpen: (file: FoundFile) => {
              setShowing({ at: "plane", plane: file.plane });
              setFileAsk((was) => ({
                plane: file.plane,
                place: placeOf(file),
                path: file.path,
                at: (was?.at ?? 0) + 1,
              }));
            },
          },
    [branchInFront, inFront, planes.length],
  );

  /** The chats the palette looks a number up in (#6214): the project in front's. */
  const paletteChats = useMemo(() => ({ plane: inFront }), [inFront]);

  /** The pinned artifacts the palette finds (#5968): the project in front's. */
  const paletteArtifacts = useMemo(
    () => ({
      plane: inFront,
      onOpen: (found: ArtifactFound) => {
        if (inFront === undefined) return;
        const plane = inFront;
        setShowing({ at: "plane", plane });
        setArtifactAsk((was) => ({ plane, found, at: (was?.at ?? 0) + 1 }));
      },
    }),
    [inFront],
  );

  const switcherRows = useMemo(() => {
    const held = drawn.map((project) => project.plane);
    const order = [
      ...recent.filter((plane) => held.includes(plane)),
      ...held.filter((plane) => !recent.includes(plane)),
    ];
    return order.map((plane) => ({ ...strip.switchTo[held.indexOf(plane)], note: plane }));
  }, [drawn, recent, strip]);

  /**
   * The project strip's rows as one list, for the context menu on a project tab.
   *
   * **The strip's own rows and not a second reading of anything.** `strip` is
   * `actions.projectRows`, which is what the tabs, the `×` and the palette all draw; the menu
   * is `menuRows` filtering this same list to the project it was opened on. So a project in
   * front has "It is already in front." on its greyed row here for the same reason its tab
   * does not react, and neither fact is written twice.
   */
  const stripOffers = useMemo(
    () => [
      strip.open,
      strip.create,
      ...strip.switchTo,
      ...strip.pin,
      ...strip.settings,
      ...strip.saving,
      ...strip.window,
      ...strip.back,
      ...strip.close,
    ],
    [strip],
  );

  /** The same rows by id, which is what a project tab's menu looks one up in. Built once for
   *  the strip rather than scanned per tab per render — `actions.catalogued` has the numbers,
   *  measured on the chat strip where fifty of them are drawn at ADR 0026's limits. */
  const stripFound = useMemo(() => catalogued(stripOffers), [stripOffers]);

  /**
   * A project tab dragged onto another (SI-6): the window's projects put in the new order, and
   * the project pinned or unpinned when it was carried across the boundary (`reorder.ts`).
   *
   * **The order is `planes`, and nothing new holds it.** The strip draws the window's projects
   * pinned first and otherwise in the order the window holds them, and that order is already
   * this machine's record of the window (`window_holds_planes`, ADR 0033) — so a dragged strip
   * is put back at the next cold launch by the record that already puts it back. A split
   * window's strip is its own window's, and is remembered as its own.
   */
  const dragProject = useCallback(
    (moved: string, onto: string) => {
      const made = afterDrop({
        whole: drawn.map((one) => one.plane),
        drawn: drawn.map((one) => one.plane),
        moved,
        onto,
        isPinned: (plane) => pinnedProjects.includes(plane),
      });
      if (made === undefined) return;
      setPlanes(made.order as PlaneId[]);
      if (made.pinned === undefined) return;
      void pinProject(moved, made.pinned, { early: true }).then((ran) => {
        if (!ran.ok) setReport({ from: "project.drag", refused: true, words: ran.refused });
      });
    },
    [drawn, pinProject, pinnedProjects],
  );
  /** How many chats in `project` need you: its tab's count, and its share of the count on the
   *  show-more button when the strip is not drawing it (ADR 0054). Its own report's queue for
   *  both, so the button goes down exactly when the tab would. */
  const askingIn = (project: Project) => reports[project.plane]?.asking.length ?? 0;

  /** The rail always shown or hiding itself (#2915, R82, R83), as the window was left. */
  const [railMode, setRailMode] = useRailMode();
  /** Below the title bar: the rail and the work, whose left edge peeks a hidden rail (R86). */
  const below = useRef<HTMLDivElement>(null);
  /** The title bar's show (R91): the rail slides back, and the keyboard goes to its project in
   *  front, the button that was pressed having gone. */
  const showRail = useCallback(() => {
    setRailMode("shown");
    requestAnimationFrame(() =>
      below.current
        ?.querySelector<HTMLElement>('[data-scope="rail"] [aria-selected="true"]')
        ?.focus({ preventScroll: true }),
    );
  }, [setRailMode]);

  /** Every action a window with no project in front can do. The project's own catalogue is
   *  `PlaneView`'s; this is the one for the opener, and its refusals are #111's. */
  const screenReader = useScreenReaderMode();
  /** What the window knows with no project's view to ask: the opener's catalogue, and the
   *  palette's under Settings. */
  const windowNow = useMemo(
    () => ({
      tabs: noTabs(),
      workspaces: [],
      projects: drawn,
      needsYou: [],
      pinned: { workspaces: [], projects: pinnedProjects },
      nameOf: String,
      split,
      screenReader,
    }),
    [drawn, pinnedProjects, split, screenReader],
  );
  const openerOffers = useMemo(() => catalogue(windowNow), [windowNow]);

  const run = useCallback(
    async (offer: Offer): Promise<Ran> => {
      const answer = await perform(offer, windowDoing);
      setReport(saidOf(offer.id, answer));
      return answer;
    },
    [windowDoing],
  );

  const press = useCallback(
    (offer: Offer) => {
      void run(offer);
    },
    [run],
  );

  /**
   * **The palette under Settings** (#10001, spec #9987 § What stays live): the covered project
   * builds no catalogue, so the window lists its own rows and the settings rows of what Settings
   * shows (the target's groups, its workspace's, each setting once typed, each profile's page),
   * with the covered project's queue rows, which it still reports.
   */
  const studioOn = useSkillStudioSaid() === true;
  const profilesInFront = inFront === undefined ? undefined : profileNames.of[inFront];
  const coverOffers = useMemo(
    () =>
      !covered
        ? undefined
        : [
            ...catalogue({
              ...windowNow,
              focused: settingsWorkspace,
              plane: inFront,
              profiles: profilesInFront,
              skillStudio: studioOn,
            }),
            ...(paletteOffers ?? []),
          ],
    [covered, windowNow, settingsWorkspace, inFront, profilesInFront, studioOn, paletteOffers],
  );
  /**
   * **A row run from the palette under Settings**: a settings row or a project's row changes
   * what Settings shows, which stays, and project close and move act in place
   * (`runsUnderSettings`); any other closes Settings first, then runs as the covered project
   * offers it once it is back in front (`settings/leaving.ts`). That row's own answer is the
   * project's to say; one it no longer offers is let go, as every leaving ask is.
   */
  const runUnderSettings = useCallback(
    (offer: Offer): Ran | Promise<Ran> => {
      const plane = inFrontNow.current;
      if (plane === undefined || runsUnderSettings(offer.does)) return run(offer);
      leaveSettingsFor({
        plane,
        row: offer.id,
        go: () => {
          const report = reportsNow.current[plane];
          const now = report?.offers.find((one) => one.id === offer.id);
          if (report !== undefined && now?.available === true) void report.run(now);
        },
      });
      return { ok: true };
    },
    [run],
  );

  /**
   * The updater, **once for the whole window** (`Updates.tsx`, `TitleBar.tsx`).
   *
   * It used to be called inside every `PlaneView`, which made a window holding eight projects
   * hold eight updater clients for one app-wide fact — eight `update_channel` calls at open
   * and eight listeners for each `update://checked`. An offer is about the app, so it is asked
   * once, here, where the things that belong to the WINDOW live.
   */
  const updates = useUpdates();
  const titleBarRoom = useTitleBarRoom();

  /**
   * **Every project's chats asking, for the title bar's list** (charter-app#249), in the order
   * the project strip draws the projects and each project's queue in its own order.
   *
   * Out of the reports the window already holds, so the list costs no command of its own —
   * and a project behind the one on screen, which draws nothing, still reports its queue.
   */
  // A chat whose every ask is snoozed is left out (#5999): the other windows' ✋ counts these.
  const needing = useMemo<Needing[]>(
    () =>
      notSnoozed(
        planes.flatMap((plane) =>
          (reports[plane]?.asking ?? []).map((one) => ({
            ...one,
            plane,
            project: calledOn(plane),
          })),
        ),
        registry.questions,
      ),
    [planes, reports, registry.questions],
  );

  /**
   * **The ✋ opens the Asks of the project in front** (#1692, #6341), and only that: it counts
   * that project alone (ADR 0121 amended 2026-11-12, decision 1), so a press brings no other
   * project forward, whatever waits elsewhere. Another project's asks are reached from its own
   * tab or its notification. Asks keeps no scope of its own (#6340, decision 4), so nothing kept
   * under `inbox.scope` is read here.
   */
  const openInbox = useCallback(() => {
    const plane = inFrontNow.current;
    if (plane === undefined) return;
    // Under Settings, it closes Settings first (spec #9987 story 43; `settings/leaving.ts`).
    leaveSettingsToOpen(plane, () => setInboxAsk((was) => ({ plane, at: (was?.at ?? 0) + 1 })));
  }, [leaveSettingsToOpen]);
  // **⇧⌘I under Settings** (spec #9987 story 43): the project view that hears it is covered, so
  // the window hears it, and it closes Settings and opens the Asks as the hand does.
  const coversAProject = settings.shows && inFront !== undefined;
  useEffect(() => {
    if (!coversAProject) return;
    const key = (e: KeyboardEvent) => {
      if (!isKey(e, "view.asks") || inADialog()) return;
      e.preventDefault();
      e.stopPropagation();
      if (!e.repeat) openInbox();
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, [coversAProject, openInbox]);
  /**
   * **A clicked notification lands on the Inbox at its chat's group** (#1694, I-7): its project
   * brought to the front, at the first chat it counted that still has something waiting there
   * (#1989). One whose chats were all answered elsewhere since moves nothing.
   */
  const landOnNotified = useCallback(
    (to: Landing) => {
      const { plane } = to;
      if (!planesNow.current.includes(plane)) return;
      // One about a task that ended opens its line in Updates (#6005), whatever waits.
      if (to.update !== undefined) {
        const { update } = to;
        // Under Settings, it closes Settings first (#10012, `settings/leaving.ts`).
        leaveSettingsToOpen(plane, () =>
          setInboxAsk((was) => ({ plane, at: (was?.at ?? 0) + 1, update })),
        );
        return;
      }
      const asks = registry.held[plane] ?? [];
      const session = landsOn(to, (chat) => asks.some((ask) => ask.session === chat));
      if (session === undefined) return;
      leaveSettingsToOpen(plane, () =>
        setInboxAsk((was) => ({ plane, at: (was?.at ?? 0) + 1, session })),
      );
    },
    [registry.held, leaveSettingsToOpen],
  );
  useNotificationLanding(landOnNotified);
  /** The projects whose view has a close or a "Who draws it?" question up (#2761). */
  const closeQuestionsIn = useRef(new Set<PlaneId>());
  const onAsking = useCallback((plane: PlaneId, up: boolean) => {
    if (up) closeQuestionsIn.current.add(plane);
    else closeQuestionsIn.current.delete(plane);
  }, []);
  /** A link's close of chats with theme drafts (#2761): asked in that project, brought to the
   *  front, unless a question is up anywhere in this window. */
  const closeAsk = useCloseHanded(
    (plane) => planesNow.current.includes(plane),
    () => aQuestionIsUp(closeQuestionsIn.current),
    (plane) => setShowing({ at: "plane", plane }),
  );

  /**
   * **Every project's dispatches refused while nobody was there** (#1507): updates in each
   * project's Inbox (#1693), attached to no chat. Allow from now on grants the one pair for the
   * person on this machine, Never for this pair is their never, and the core's sentence is said
   * for each; Dismiss says nothing.
   */
  const awayRefusals = useAwayRefusals(planes);
  const { allow: allowAway, dismiss: dismissAway, never: neverAway } = awayRefusals;
  /** One answer for every project's view, so none is drawn again for a new one. */
  const answerAway = useCallback(
    (plane: PlaneId, item: AwayRefusal, how: "allow" | "dismiss" | "never") => {
      const answering = { allow: allowAway, dismiss: dismissAway, never: neverAway }[how];
      void answering(plane, item).then((answer) => {
        if (answer !== undefined) setReport({ from: `needs.away.${how}`, ...answer });
      });
    },
    [allowAway, dismissAway, neverAway],
  );

  /** And the chats that can be waiting without saying so, for the faint hand (charter-app#52). */
  const quiet = useMemo<Quiet[]>(
    () =>
      planes.flatMap((plane) =>
        (reports[plane]?.quiet ?? []).map(({ session, name }) => ({
          name,
          project: calledOn(plane),
          plane,
          session,
        })),
      ),
    [planes, reports],
  );

  /**
   * **What the other windows have asking and open** (charter#126). The ✋ list is every chat,
   * in every project, asking for the operator (ADR 0054) — and a project split into a window of
   * its own reports to that window, not to this one. So each window tells the others its share,
   * and draws theirs beside its own. A row a window has not caught up on — a project that has
   * just moved in here — is drawn once, from this window's own report.
   */
  // **A tab window says nothing of its own** (#4768): its project's asks and what a quit would
  // end are its project window's to say, once.
  /** **Every chat of this window's projects, as All chats lists them** (#6013), out of the
   *  reports the window already holds: no command of its own. */
  const fleet = useMemo(
    () => planes.flatMap((plane) => [...(reports[plane]?.fleet ?? [])]),
    [planes, reports],
  );
  /**
   * **Each of this window's projects, ask by ask** (#1921): what its registry derived, and where
   * each of its chats is filed, for every project's Asks to list and answer in place.
   */
  const askedHere = useMemo<WaitingHere[]>(
    () =>
      planes.map((plane) => {
        const asks = registry.held[plane];
        return {
          plane,
          project: calledOn(plane),
          count: asks?.length ?? 0,
          ...(asks === undefined ? {} : { asks: [...asks] }),
          where: Object.fromEntries(
            needing
              .filter((one) => one.plane === plane)
              .map((one) => [
                String(one.session),
                [one.workspace, one.persona ?? ""].filter((part) => part !== "").join(" · "),
              ]),
          ),
        };
      }),
    [planes, registry.held, needing],
  );
  const others = useOtherWindows(
    tabWindow === null
      ? { needing, quiet, ending, fleet, asks: askedHere, settled }
      : {
          needing: NOTHING_NEEDING,
          quiet: NOTHING_QUIET,
          ending: NOTHING_ENDING,
          fleet: NOTHING_IN_THE_FLEET,
          asks: [],
          settled: true,
        },
  );
  /** The other windows' projects whose asks they told, ask by ask (#1921). */
  const askedThere = useMemo(
    () => others.asks.filter((one) => !planes.includes(one.plane) && one.asks !== undefined),
    [others.asks, planes],
  );
  const everyNeeding = useMemo(
    () => [...needing, ...others.needing.filter((one) => !planes.includes(one.plane))],
    [needing, others.needing, planes],
  );
  const everyQuiet = useMemo(() => [...quiet, ...others.quiet], [quiet, others.quiet]);
  /**
   * **How many asks wait in each open project of every window** (#1690, #6341): one per thing
   * that waits, as its registry or its window says them (`askedIn`). Undefined until this
   * window's registry has said any project's asks.
   */
  const asked = useMemo(
    () =>
      planes.some((plane) => plane in registry.held)
        ? askedIn({
            planes,
            held: registry.held,
            needing,
            there: askedThere,
            asking: others.needing.filter((one) => !planes.includes(one.plane)),
          })
        : undefined,
    [planes, registry.held, needing, others.needing, askedThere],
  );
  /** **The hand's number: the project in front's asks alone** (ADR 0121 amended 2026-11-12,
   *  decision 1). Each project tab counts its own, and the Dock badge every one. */
  const askedCount = asked === undefined ? undefined : handOf(asked, inFront);
  /** What the needs-you hand counts: the asks, or the chats in the queue before they are read. */
  const handCount = askedCount ?? needing.filter((one) => one.plane === inFront).length;
  const hand = useMemo<Hand>(
    () => ({ count: handCount, chats: askedCount === undefined }),
    [handCount, askedCount],
  );
  // The Dock badge is the total (#5999). A tab window says nothing of its own (#4768).
  useDockBadge(tabWindow === null ? asked : undefined);
  /** What a quit would end in every window: the main window is the one asked (`lifecycle.rs`),
   *  and a warning that left out a split window's chats would end them unannounced. */
  const everyEnding = useMemo(() => [...ending, ...others.ending], [ending, others.ending]);
  // In the same flush as the report that changed it, for the reason `PlaneView` reports in
  // one: a quit is not something the window gets to be a frame behind on. Settled only once
  // every other window has said it is: one that has said nothing yet is "not yet".
  useLayoutEffect(() => {
    atQuit.current = { settled: settled && others.settled, ending: everyEnding };
  });

  /**
   * A row off that list, carried out by the project it is about — through that project's own
   * `run`, so a Go and an Ignore are exactly the palette's rows.
   *
   * **A row that shows a chat shows its project first.** Go is "that chat, in front", and the
   * chat is only in front when its project is: the project's own `showChat` brings the tab and
   * its workspace forward, and this brings the project.
   */
  /**
   * **The project in front's save standing, for the title bar** (charter-app#294). The bar's
   * save button saves with the generated message; a refusal opens the project's Saving tab,
   * whose journal holds the refusal's own words.
   */
  // Read by the project itself and reported (charter-app#302), so the strip and the bar are
  // one reading of each project, not two.
  const saving = inFront === undefined ? undefined : reports[inFront]?.saving;
  /** The workspace in front's repos, which the indicator counts in (charter-app#299). Its save
   *  never saves them: a repo is a developer's, and pushing one is the Saving tab's Save all,
   *  asked first (ADR 0051, amended 2026-09-25). */
  const repoWorkspace = saying?.workspace;
  const repos = useRepoSaving(inFront, repoWorkspace);
  /** The project a save from the bar is running in: busy is that project's, not the window's. */
  const [savingIn, setSavingIn] = useState<PlaneId>();
  /** The project an update from the bar is running in, until the update answers. */
  const [updatingIn, setUpdatingIn] = useState<PlaneId>();
  const saveInFront = useCallback(() => {
    const plane = inFrontNow.current;
    if (plane === undefined) return;
    setSavingIn(plane);
    void commands
      .savePlane(plane, null)
      .then((answer) => {
        if (answer.status === "error") windowDoes.openSaving(plane);
      })
      .finally(() => {
        setSavingIn(undefined);
        tellSaved();
      });
  }, [windowDoes]);

  /** Asked as Saving opens and not before, so an Update that never left Settings (Keep editing,
   *  another ask in its place) is not waiting there for the next time Saving opens. */
  const updateFromBar = useCallback(
    (plane: PlaneId) =>
      leaveSettingsToOpen(plane, () => {
        askUpdate(plane, (update) => {
          setUpdatingIn(plane);
          void update.finally(() => setUpdatingIn((now) => (now === plane ? undefined : now)));
        });
        showSaving(plane);
      }),
    [leaveSettingsToOpen, showSaving],
  );

  const pressHere = useCallback((plane: string, offer: Offer) => {
    if (offer.does.verb === "showChat" || offer.does.verb === "focusChat")
      setShowing({ at: "plane", plane });
    void reportsNow.current[plane]?.run(offer);
  }, []);
  /** A row for a chat in ANOTHER window is carried out there, and that window comes to the
   *  front (charter#126): the chat is in front only in the window holding its project. */
  const pressNeeding = useCallback(
    (plane: string, offer: Offer) => {
      if (planesNow.current.includes(plane)) pressHere(plane, offer);
      else void runElsewhere(plane, offer);
    },
    [pressHere],
  );
  useRunHere(pressHere);
  /**
   * **A press of the hand** (#1692, #6341): the Asks of the project in front, and nothing more.
   * It counts that project alone, so it brings no other project forward: another project's asks
   * are reached from its own tab, or its notification.
   */
  const pressHand = openInbox;
  /**
   * **What each Inbox lists that its registry cannot see** (#1695): the chats waiting in other
   * windows' projects and every chat that cannot say it waits, as the ✋'s list named them.
   */
  // **By value** (#1034's reason): every project's view is handed it, and a fresh object for
  // each report the window hears would draw every view again for a chat that only moved.
  // This window's projects too, each with how many asks wait there (#1700 item 5): each Inbox
  // names the others that wait, since the ✋ opens only one of them.
  const elsewhereSaid = JSON.stringify({
    asking: everyNeeding.filter((one) => !planes.includes(one.plane)),
    quiet: everyQuiet,
    // Ask by ask (qw359, #1921): the Inbox's All projects lists and answers them in place. Not
    // where each chat is filed: that moves with every chat's queue, and every view is handed this
    // (#1034); the other windows are told it (`askedHere`), whose queues this window does not hold.
    waitingHere: askedHere.map(({ plane, project, count, asks }) => ({
      plane,
      project,
      count,
      ...(asks === undefined ? {} : { asks }),
    })),
    there: askedThere,
  });
  const elsewhere = useMemo<Elsewhere>(
    () => ({
      ...(JSON.parse(elsewhereSaid) as Pick<
        Elsewhere,
        "asking" | "quiet" | "waitingHere" | "there"
      >),
      onPress: pressNeeding,
    }),
    [elsewhereSaid, pressNeeding],
  );

  /**
   * **All chats** (#6013): every chat of this window's projects and of the other windows', and
   * what a row of it does, for each project's Chats sidebar. A row for a chat in another window
   * is carried out there (`pressNeeding`), as the ✋'s rows are.
   */
  // **By value**, as `elsewhereSaid` is: a chat that only moved tells nothing new.
  const everyFleetSaid = JSON.stringify([
    ...fleet,
    ...others.fleet.filter((one) => !planes.includes(one.plane)),
  ]);
  const fleetDoes = useMemo<FleetDoes>(() => {
    return {
      go: (chat) => pressNeeding(chat.plane, showOffer(chat.session, chat.name)),
      answer: (chat) => {
        // Asks, at the chat's own asks, where this window holds it; else that chat in front in
        // the window that does, whose Asks lists it.
        if (!planesNow.current.includes(chat.plane))
          return void runElsewhere(chat.plane, showOffer(chat.session, chat.name));
        setShowing({ at: "plane", plane: chat.plane });
        setInboxAsk((was) => ({
          plane: chat.plane,
          at: (was?.at ?? 0) + 1,
          session: chat.session,
        }));
      },
      snooze: async (chats, until) => {
        const byPlane = new Map<string, { session: number; asks: string[] }[]>();
        for (const chat of chats)
          byPlane.set(chat.plane, [
            ...(byPlane.get(chat.plane) ?? []),
            { session: chat.session, asks: [...chat.asks] },
          ]);
        const failed: string[] = [];
        for (const [plane, held] of byPlane) {
          const said = await commands
            .snoozeInboxAsks(plane, held, until)
            .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
          if (said.status === "error") failed.push(said.error);
          asksMoved(plane);
        }
        return failed.length === 0 ? undefined : failed.join(" ");
      },
      // Asked once already, in All chats: each chat's own stop, by the core, in its project. A
      // task's lets it write what it did first, as its row's Stop does.
      stop: async (chats) => {
        const failed: string[] = [];
        for (const chat of chats) {
          const said = await (
            chat.task
              ? commands.endTask(chat.plane, chat.session, "report", false)
              : commands.stopChat(chat.plane, chat.session, false)
          ).catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
          if (said.status === "error") failed.push(`${chat.name}: ${said.error}`);
        }
        return failed.length === 0 ? undefined : failed.join(" ");
      },
    };
  }, [pressNeeding]);
  const [fleetHeld] = useState(fleetStore);
  // In the same flush as the reports it is read from, so All chats is never a frame behind.
  useLayoutEffect(() => {
    fleetHeld.set(JSON.parse(everyFleetSaid) as FleetChat[]);
  }, [everyFleetSaid, fleetHeld]);
  const everyChat = useMemo<EveryChat>(
    () => ({
      store: fleetHeld,
      does: fleetDoes,
      lentOf: (plane) => reportsNow.current[plane]?.lent,
    }),
    [fleetHeld, fleetDoes],
  );

  /** The projects with a Settings draft not saved (#10005): marked on the rail and the
   *  switcher, as uncommitted files are. */
  const draftsNow = useUnsavedDrafts();
  const drafted = useMemo(() => new Set(draftsNow.map((one) => one.plane)), [draftsNow]);
  /** Every project as the title bar's switchers list it (#2916): its name, what waits in it
   *  and its workspaces, as its view reports them. */
  const switchProjects = useMemo<SwitchProject[]>(
    () =>
      drawn.map((project) => ({
        plane: project.plane,
        name: calledOn(project.plane),
        // One count per project, the rail's (#6341): `asked`, then the registry, then its view.
        waiting:
          asked?.get(project.plane) ?? registry.held[project.plane]?.length ?? askingIn(project),
        workspaces: reports[project.plane]?.workspaces,
        unsaved: unsavedMark(unsavedOf(reports[project.plane]?.saving), drafted.has(project.plane)),
        cannotCreate: (() => {
          const create = reports[project.plane]?.offers.find(
            (one) => one.id === "workspace.create",
          );
          return create === undefined || create.available ? undefined : create.reason;
        })(),
      })),
    // `calledOn` and `askingIn` read `drawn`, `reports` and the registry, named here.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [asked, drawn, registry.held, reports, drafted],
  );
  /** What the title bar's switchers do (#2916): each is a row of the project's own catalogue,
   *  run by the project, so the words, the refusals and the pins are the catalogue's. */
  const switchDoes = useMemo<SwitchDoes>(() => {
    const runOf = (
      plane: string,
      id: string,
      fits?: (offer: Offer) => boolean,
      first?: () => void,
    ) => {
      // Read when it runs: under Settings, a row runs once Settings has closed (`leaving`).
      const report = reportsNow.current[plane];
      const offer = report?.offers.find((one) => one.id === id);
      if (report === undefined || offer === undefined || !offer.available) return;
      if (fits !== undefined && !fits(offer)) return;
      // What goes with the row, only once it is sure to run (a step's slide).
      first?.();
      void report.run(offer);
    };
    return {
      go: (plane, workspace, step) => {
        if (plane === inFront)
          return runOf(plane, `workspace.focus:${workspace}`, undefined, () => {
            if (step !== undefined) slideTowards(step);
          });
        // Another project: brought to the front first, and its workspace focused once it is
        // there and has put back what it had open, which would otherwise take the front back.
        windowDoes.selectProject(plane);
        setGoingTo({ plane, workspace, from: inFront });
      },
      choose: (plane) => windowDoes.selectProject(plane),
      pin: (plane, workspace, pinned) => {
        // Under Settings, a pin closes it first (spec #9987 T1's stopgap), then pins.
        if (plane === inFront)
          return leaveSettingsFor({
            plane,
            row: `workspace.pin:${workspace}`,
            go: () =>
              runOf(
                plane,
                `workspace.pin:${workspace}`,
                (offer) => offer.does.verb === "pinWorkspace" && offer.does.pinned === pinned,
              ),
          });
        // A project behind the one in front builds no catalogue: its pin is written to the
        // store, and its view reads its pins again (`workspacePins.ts`). Once Settings is left:
        // Keep editing on its question pins nothing.
        leaveSettings(
          () =>
            void commands
              .pinWorkspace(plane, workspace, pinned)
              .catch((err: unknown) => ({ status: "error" as const, error: String(err) }))
              .then((said) => {
                if (said.status === "error")
                  setReport({ from: "workspace.pin", refused: true, words: said.error });
                pinsChanged(plane);
                machineChanged();
              }),
        );
      },
      // Under Settings, New workspace… closes it first, and asks once the project offers it.
      create: (plane) =>
        leaveSettingsFor({
          plane,
          row: "workspace.create",
          go: () => {
            if (plane !== inFrontNow.current) windowDoes.selectProject(plane);
            runOf(plane, "workspace.create");
          },
        }),
    };
  }, [inFront, leaveSettings, windowDoes]);
  /**
   * **The workspace switch's Settings variant** (spec #9987 § Targeting): the same title bar with
   * other actions while Settings shows. A chip, a popover row or a switcher's workspace row sets
   * the Workspace select (bringing its project to the front first, as the rail does), and never
   * the level; the plane root, which is no workspace, sets nothing. The work under Settings stays
   * on its own workspace. A project's row retargets like the rail, and pins and New workspace…
   * close Settings first, as before.
   */
  const settingsSwitchDoes = useMemo<SwitchDoes>(
    () => ({
      ...switchDoes,
      go: (plane, workspace) => {
        if (workspace === OUTSIDE) return;
        if (plane !== inFrontNow.current) windowDoes.selectProject(plane);
        pickSettingsWorkspace(plane, workspace);
      },
    }),
    [switchDoes, windowDoes, pickSettingsWorkspace],
  );
  /** **The projects as the title bar draws them**: while Settings shows at the Workspace level,
   *  the lit chip of the project in front follows the Workspace select, so the title bar never
   *  contradicts the header. So at Workspace the lit chip's context menu acts on the select's
   *  workspace, not on the work under Settings: on purpose, as the chips name the target there.
   *  At You and Project the chips are dimmed and name the work under Settings, as they do
   *  outside it. */
  const switchProjectsShown = useMemo<SwitchProject[]>(
    () =>
      !settings.shows || settingsLevel !== "workspace" || settingsWorkspace === undefined
        ? switchProjects
        : switchProjects.map((one) =>
            one.plane !== inFront || one.workspaces === undefined
              ? one
              : { ...one, workspaces: { ...one.workspaces, focused: settingsWorkspace } },
          ),
    [switchProjects, settings.shows, settingsLevel, settingsWorkspace, inFront],
  );
  /** A workspace of another project the switcher went to, focused once that project is in
   *  front and settled (`switchDoes.go`). */
  const [goingTo, setGoingTo] = useState<{
    plane: string;
    workspace: string;
    /** The project in front when it was asked: the one the window is leaving. */
    from: string | undefined;
  }>();
  // Forgotten once the person goes somewhere else before it is reached.
  if (goingTo !== undefined && inFront !== goingTo.plane && inFront !== goingTo.from)
    setGoingTo(undefined);
  useEffect(() => {
    if (goingTo === undefined || goingTo.plane !== inFront) return;
    const report = reports[goingTo.plane];
    // Its catalogue is built once it is in front: until its focus row is there, it waits.
    const offer = report?.offers.find((one) => one.id === `workspace.focus:${goingTo.workspace}`);
    if (report?.settled !== true || offer === undefined) return;
    setGoingTo(undefined);
    if (offer.available) void report.run(offer);
  }, [goingTo, inFront, reports]);
  /** The project in front's rows by id, for a chip's context menu: the workspace's own rows. */
  const inFrontFound = useMemo(
    () => catalogued(inFront === undefined ? [] : (reports[inFront]?.offers ?? [])),
    [inFront, reports],
  );
  const workspaceMenu = useCallback(
    (workspace: string, chip: ReactNode) =>
      inFront === undefined ? (
        chip
      ) : (
        <Menued
          // The plane root's chip takes the root's menu (#3654), which has no pin to let go.
          on={workspace === OUTSIDE ? { on: "root" } : { on: "workspace", workspace }}
          offers={inFrontFound}
          onPress={(offer) => void reports[inFront]?.run(offer)}
        >
          {chip}
        </Menued>
      ),
    [inFront, inFrontFound, reports],
  );

  return (
    <div
      className="window"
      {...{
        // A tab window is the work alone, as focus mode draws it, for good (#4768).
        // Suspended while Settings covers the window (spec #9987 story 71): its rail is live.
        [FOCUS_MODE]: (focusMode.on && !covered) || tabWindow !== null ? "" : undefined,
        [FOCUS_BACK]: focusMode.back ? "" : undefined,
        [TAB_WINDOW]: tabWindow === null ? undefined : String(tabWindow.number),
      }}
    >
      {/* What is New (#6004): the chips' cards and the Results this window lists for the project
      in front read its seen record, so a line seen there is seen everywhere. */}
      <SeenRowsOf.Provider value={seenInFront ?? null}>
        {/* The sign-in strip offers the update dialog where a runner is newer (#8711). */}
        <UpdatesHere.Provider value={updates}>
          {/* The window's own title bar (ADR 0054): on macOS it IS the title bar — the system's
          traffic lights float over it — and on every other platform it is the window's first
          row under the system's own bar. `TitleBar.tsx` argues the shape and the drag region.
          The projects are the rail at the window's left now (#2915); while the rail hides
          itself, the bar's first control shows it again (R91). */}
          <TitleBar
            leading={
              planes.length > 0 && tabWindow === null ? (
                <>
                  {railMode === "auto" && (
                    <IconButton
                      variant="ghost"
                      size="md"
                      aria-label="Show the projects sidebar"
                      icon={<SidebarIcon />}
                      data-rail-show=""
                      onPress={showRail}
                    />
                  )}
                  {/* The project in front and its workspaces (#2916): its name, a slash and its pins
                  as chips; with the rail hidden, the name is the switcher of every project. */}
                  {inFront !== undefined && (
                    <TitleBarSwitch
                      projects={switchProjectsShown}
                      inFront={inFront}
                      railShown={railMode !== "auto"}
                      held={paletteOpen}
                      does={settings.shows ? settingsSwitchDoes : switchDoes}
                      menuOf={workspaceMenu}
                      notices={chipNoticesNow}
                      // Dimmed while Settings shows at You or Project, whose settings no chip
                      // names (spec #9987 § Targeting).
                      dimmed={settings.shows && settingsLevel !== "workspace"}
                    />
                  )}
                </>
              ) : undefined
            }
            updates={updates}
            room={titleBarRoom}
            // The level of the chat in front of the project in front (#2071).
            sandbox={inFront !== undefined ? reports[inFront]?.sandbox : undefined}
            chats={ending}
            needing={{
              ...hand,
              quiet: everyQuiet,
              onInbox: pressHand,
            }}
            saveReading={
              inFront !== undefined && saving === undefined && reports[inFront]?.savingRead !== true
                ? { onOpen: () => windowDoes.openSaving(inFront) }
                : undefined
            }
            save={
              inFront !== undefined && saving !== undefined
                ? {
                    saving,
                    repos,
                    busy: savingIn === inFront,
                    updating: updatingIn === inFront,
                    onOpen: () => windowDoes.openSaving(inFront),
                    // Under Settings it stays, and opens Saving (spec #9987 story 25).
                    onSave: settings.shows ? () => windowDoes.openSaving(inFront) : saveInFront,
                    // The incoming count's press: the Saving tab opens and runs it (qw348).
                    onUpdate: () => updateFromBar(inFront),
                    // A read-only project's save is refused by the core: off, with why (#826).
                    off: reports[inFront]?.readOnly,
                  }
                : undefined
            }
          />
          {/* **Below the title bar**: the project rail at the far left (#2915, R76), and the work
          beside it, which glides as the rail hides and shows (R84). Its left edge is where the
          pointer peeks a hidden rail (R86). */}
          <div className="window-below" ref={below}>
            {/* A tab window has no project rail: its one project is its project window's (#4768). */}
            {(planes.length > 0 || coming.length > 0) && tabWindow === null && (
              <ProjectRail
                projects={railProjects}
                coming={coming}
                loadOf={loadOfRow}
                onChoose={chooseComing}
                onRetry={retryProject}
                onDismiss={putAwayFailed}
                inFront={inFront}
                rows={strip}
                offers={stripFound}
                onPress={press}
                waitingIn={(project) =>
                  asked?.get(project.plane) ??
                  registry.held[project.plane]?.length ??
                  askingIn(project)
                }
                unsavedIn={(project) =>
                  unsavedMark(unsavedOf(reports[project.plane]?.saving), drafted.has(project.plane))
                }
                onDrop={dragProject}
                lettingGo={lettingGo}
                mode={railMode}
                onMode={setRailMode}
                edge={below}
                nameOf={calledOn}
              />
            )}
            <main className="window-work">
              {/* **No result is in the page's flow while a project is in front** (#3648, #3653): one
          about a workspace hangs from its chip, and a project's or the app's pops from the status
          bar's Notices item; each is listed in the Notices centre too. With no project in front
          the window has no status bar and no Notices centre, so its result stands here, at the
          top of the opener's page, as the window's own lines do (D-LB-1). */}
              {said && said !== closedSaid && !paletteOpen && inFront === undefined && (
                <ActionResultNotice
                  cause={`result:${said.from}`}
                  said={said}
                  onClose={() => {
                    setClosedSaid(said);
                    // Closed here, it does not pop on the status bar of the project that comes next
                    // (#3653's review).
                    hideNotices();
                  }}
                  onSettings={followSaid}
                />
              )}
              {/* Said aloud while a project is in front, whose card no longer comes (#6004): with
          none, the notice at the top of the page says it. */}
              {inFront !== undefined && <SaidAloud said={saidStanding} />}
              {resultsAt !== null && inFront !== undefined && (
                <ResultsGroup
                  kept={resultsInFront}
                  into={resultsAt}
                  onDrop={dropResult}
                  onSettings={followSaid}
                  // **No chip, so listed here alone, with a way there** (#3651, D-3648-16): a
                  // result about a workspace the title bar draws no chip for offers "Open X",
                  // while the project has that workspace.
                  openOf={(one) => {
                    const place = placeOfSaid(one, chipsInFront);
                    if (place.at !== "centre" || !("open" in place)) return undefined;
                    // Only to a workspace the project still has: one removed or renamed since has
                    // no way there, and a way that does nothing is no way (#3651's review).
                    if (workspacesInFront?.names.includes(place.open) !== true) return undefined;
                    return {
                      label: `Open ${place.open}`,
                      onPress: () => switchDoes.go(inFront, place.open),
                    };
                  }}
                />
              )}

              {/* **The window's own lines, one list** (D-LB-1): what the window says about itself
          rather than about a project (a slow start, the session bus, vaults left waiting, a
          project gone, an entry the store would not take back). With no project in front they
          are listed at the top of the opener's page, with the opener's own lines, the most
          important first; a window with no project has no Inbox to list them. While a project
          is in front they are listed at the top of that project's Inbox's Notices, and counted
          in its status line (#1695); only until its Inbox is first drawn do they stand under
          the title bar. Written once here, wherever they are drawn, so a
          dismissal or the session bus's answer is never lost when a project comes or goes. */}
              <NoticeList
                into={
                  openerUp && !settings.shows
                    ? windowLinesAt
                    : inFront !== undefined
                      ? (inboxLinesAt ?? undefined)
                      : undefined
                }
                onCount={onWindowLines}
                at={
                  openerUp && !settings.shows
                    ? "page"
                    : inFront !== undefined && inboxLinesAt != null
                      ? "lines"
                      : "band"
                }
              >
                {/* A launch nobody could see. The core only answers here when the start passed the
            spec's limit, so on an ordinary launch there is nothing to draw and nothing to
            dismiss. It is the one place an operator who clicked an icon can be told — the
            line purlis writes while it waits goes to standard error, which they do not have.
            Dismissible, because the launch is over and the news does not improve. Where the
            core knows the relaunch that avoids the wait, it is offered as Copy command (NO-4):
            the window has no fix for a launch already made, so this is V91q's last resort and
            `Notice.guard.test.ts` lists it as debt. */}
                {slowStart && (
                  <Notice
                    cause="slow-start"
                    tone="trouble"
                    copy={slowStart.relaunch ?? undefined}
                    onDismiss={() => setSlowStart(undefined)}
                  >
                    {slowStart.said}
                  </Notice>
                )}

                {/* A launch without the session bus, and what that run has not got (charter#746). */}
                <SessionBusNotice chats={ending} />
                {/* Browsers that cannot start for the engine's sandbox, and the ways out (#2835). */}
                <EngineDownloadNotice />
                <EngineSandboxNotice />
                {/* A cluster pool that began minting without asking: told once, blocking nothing (#4442). */}
                <PoolMintingNotice onOpenPools={() => openSettingsAt("you.machine.pools")} />
                {/* A runner made in another's place, and the profiles to sign in again there (#10174). */}
                <PoolSignInAgainNotice onOpenPools={() => openSettingsAt("you.machine.pools")} />
                {/* A phone's new key that waits for a press in the list of phones (ADR 0136). */}
                <PhoneNewKeyNotice onOpenPhones={() => openSettingsAt("you.machine.phones")} />
                {/* A pool on another machine whose pin no longer holds: Check and trust again is in
            the pool's own Settings (#6270, #10265). */}
                <PoolPinChangedNotice onCheckAndTrust={(pool) => showPool(pool, "settings")} />

                {/* A pool whose runner had no room for a send of code or a chat's start (#10752). */}
                <PoolNoRoomNotice onOpenPool={(pool) => showPool(pool)} />

                {/* A pool's disk that is low, before a send or a start fails there (#10756). */}
                <PoolDiskNotice onOpenPool={(pool, tab) => showPool(pool, tab)} />

                {/* The session host stopped unexpectedly three times in five minutes, and the window's
            supervisor stopped starting it again: Try again (#2007). */}
                <HostFailingNotice />

                {/* Something keeps purlis running, but the system would not start it at login, so
            the window runs its session host as before (FD-17). */}
                <NotInTheBackgroundNotice />

                {/* The session host is of another build, and chats still run in it (#10478). */}
                <AnotherBuildNotice />

                {/* Vaults the launch left under the old name because macOS would have asked (#1306). */}
                <VaultsWaitingNotice />

                {/* A project the last quit had open that has moved or gone, with Locate… and Forget
            (NO-5). A line, never an error dialog: the record is a convenience and the project
            is the truth (ADR 0033). Said up here, because the window may well have come back on
            another project; when the opener is drawn and lists the same project, the opener's
            line is the one, and settling it there settles it here. */}
                {goneAtLaunch
                  .filter((gone) => !goneDismissed.has(gone.path))
                  .filter(
                    (gone) =>
                      !(openerUp && !settings.shows) ||
                      (openerGone !== "unread" && !openerGone.includes(gone.path)),
                  )
                  .map((gone) => (
                    <GoneProjectNotice
                      key={gone.path}
                      gone={gone}
                      cause={goneCause(gone.path)}
                      onLocated={(found) => {
                        goneSettled(gone.path);
                        letGoneGo(gone.path);
                        setGoneChanged((n) => n + 1);
                        void openInto(found, true);
                      }}
                      onForgotten={() => {
                        goneSettled(gone.path);
                        letGoneGo(gone.path);
                        setGoneChanged((n) => n + 1);
                      }}
                      onDismiss={() => {
                        dismissGone(gone.path);
                        keepGoneDismissed(gone.path);
                        goneSettled(gone.path);
                      }}
                    />
                  ))}
                {/* A browser sign-in a forge ended, with Sign in again (#729). */}
                <ForgeSignInEnded />
                {/* What purlis may send, asked once on this machine (#5688, #10707), once the
                launch has settled and while no other question has the window. Where it cannot be
                drawn, Close answers nothing for the person (#11035). */}
                <DialogEdges>
                  {launch !== undefined && !restoring && !settings.shows && (
                    <AskWhatPurlisMaySend quiet={approving.length > 0 || asking} />
                  )}
                </DialogEdges>
                {/* Usage data, asked once of someone who already answered about reports (#10707). */}
                <UsageDataNotice />
                {/* Asked again once, after the next crash, for someone who chose Not now (#5700). */}
                <ReportCrashNotice
                  onOpenSettingsAt={(group, setting) => openSettingsAt(group, undefined, setting)}
                />
                {/* Add a pool… (#2679): its setup in Settings › Pools, for the project in front
                (#10265), else a dialog, opened from the palette or the Pools group. */}
                <DialogEdge
                  onClose={() => {
                    stopAddingAPool();
                    doneWithTheAddedPool();
                  }}
                >
                  <AddDockerPoolHost plane={inFront} />
                </DialogEdge>
                {/* An entry the store itself would not take back, said the same way. */}
                {notRestored.map((line) => (
                  <Notice
                    key={line}
                    cause={`not-restored:${line}`}
                    onDismiss={() => setNotRestored((was) => was.filter((one) => one !== line))}
                  >
                    {line}
                  </Notice>
                ))}

                {/* No project in front: the welcome, and nothing else (#1812). "No sessions" would be
            true and useless — there is nowhere to open one, and the thing the operator needs is
            the way to give the window a project.
            **Not before the core has answered, and not while the restore is still opening
            projects.** Both are about to decide whether this window has one, and a welcome that
            flashed up in between would be purlis telling a newcomer there is nothing here half
            a second before eight projects arrive.
            Inside the window's list, so the welcome's own lines are listed with the window's. */}
                {openerUp && !settings.shows && (
                  <div className="body">
                    <div className="panes">
                      <WindowLinesAt.Provider value={setWindowLinesAt}>
                        <Onboarding
                          steps={steps}
                          gate={gitGate}
                          holdsMade={steps.holding !== undefined && planes.includes(steps.holding)}
                          reopen={(path) => void openInto(path, true)}
                          here={!heldSomething && (launch?.here ?? false)}
                          reason={launch?.reason ?? ""}
                          adding={planes.length > 0}
                          onOpen={(path) => void openInto(path, true)}
                          onGoneListed={setOpenerGone}
                          onGoneSettled={goneSettled}
                          goneChanged={goneChanged}
                          trouble={openTrouble}
                          // Create a project's act, on every window: a repo into this machine's project
                          // (FR-4), laid out from the template picked beside it (FR-17).
                          onOpenRepo={firstRunRepo}
                          onMakeProject={(folder, template, protection) =>
                            firstRunMake(folder, template, protection, "github")
                          }
                          onSignInToForge={(row) => {
                            setRepoTrouble(undefined);
                            void signInToForge(row).then(setRepoTrouble);
                          }}
                          openingRepo={openingRepo}
                          repoTrouble={repoTrouble}
                          repoForgeAsk={repoForgeAsk}
                          onRunElsewhere={() => setRunElsewhereNext(true)}
                          runElsewhereAsked={runElsewhereNext}
                        />
                      </WindowLinesAt.Provider>
                    </div>
                  </div>
                )}
              </NoticeList>

              {/* Every project this window holds. Only the one in front is in the window; the ones the
          person was in last stay drawn off it (`projectShown.ts`), and the rest keep their tabs,
          their splits and their chat states and draw nothing at all. */}
              <div className="project-views" ref={setProjectSlot} />
              {planes.map((plane) => (
                // What each project costs to draw, for a stall to name (`slowLog.ts`, H9): the
                // one in front apart from the ones behind it.
                <Measured key={plane} id={plane === inFront ? "PlaneView" : "PlaneView (behind)"}>
                  {/* **A project has a boundary of its own** (#10944): the title bar, the rail and
                      every other project stay. One behind the front says nothing until it is. */}
                  <DrawingBoundary
                    of={plane}
                    instead={(again, at) =>
                      plane === inFront && !covered ? (
                        <div className="body">
                          <div className="panes">
                            <DrawingBroke what="project" onAgain={again} at={at} />
                          </div>
                        </div>
                      ) : null
                    }
                  >
                    <PlaneView
                      plane={plane}
                      // Covered by Settings, no view is in front (the kept-behind path).
                      inFront={plane === inFront && !covered}
                      kept={keptDrawn.has(plane)}
                      slot={projectSlot}
                      projects={drawn}
                      pinnedProjects={pinnedProjects}
                      window={windowDoes}
                      onReport={onReport}
                      onSessionRows={onSessionRows}
                      alerts={alertsOfEach.get(plane) ?? alerts}
                      statusNotices={plane === inFront ? statusNotices : undefined}
                      contributed={contributedPanels}
                      views={extensionViews}
                      commands={extensionCommands}
                      savingAsked={savingAsk?.plane === plane ? savingAsk.at : undefined}
                      licencesAsked={licencesAsk?.plane === plane ? licencesAsk.at : undefined}
                      focusMode={focusMode.on && !covered}
                      tabWindow={tabWindow?.number}
                      firstChatAsked={firstChat?.plane === plane ? firstChat : undefined}
                      shellAsked={shellAsk?.plane === plane ? shellAsk : undefined}
                      fileAsked={fileAsk?.plane === plane ? fileAsk : undefined}
                      artifactAsked={artifactAsk?.plane === plane ? artifactAsk : undefined}
                      closeAsked={closeAsk?.plane === plane ? closeAsk : undefined}
                      onAsking={onAsking}
                      awayRefused={awayRefusals.held[plane]}
                      onAway={answerAway}
                      waiting={registry.held[plane]}
                      questions={registry.questions[plane]}
                      inboxAsked={inboxAsk?.plane === plane ? inboxAsk.at : undefined}
                      inboxGroup={inboxAsk?.plane === plane ? inboxAsk.session : undefined}
                      inboxUpdate={inboxAsk?.plane === plane ? inboxAsk.update : undefined}
                      elsewhere={elsewhere}
                      everyChat={everyChat}
                      windowLines={plane === inFront ? windowLines : undefined}
                      profileNames={profileNames.of[plane]}
                      onSeen={plane === inFront ? onSeen : undefined}
                    />
                  </DrawingBoundary>
                </Measured>
              ))}

              {/* Settings over the window (#10011), or the Welcome's with no project open. */}
              {settings.shows && (inFront !== undefined || openerUp) && (
                <SettingsCover
                  plane={inFront}
                  projectName={inFront === undefined ? undefined : calledOn(inFront)}
                  workspace={settingsWorkspace}
                  workspaces={workspacesInFront?.names}
                  onWorkspaceChange={(to) => {
                    if (inFront !== undefined) pickSettingsWorkspace(inFront, to);
                  }}
                  level={settingsLevel}
                  onLevelChange={(level) => {
                    forgetSettingsNote();
                    setSettings((was) => ({
                      ...was,
                      level,
                      plane: inFront,
                      workspace: level === "workspace" ? settingsWorkspace : was.workspace,
                      link: undefined,
                    }));
                    // Another level asked from elsewhere is a way in: the keyboard goes to the
                    // heading (#10000). Picked on the switcher, by click or key, the switcher
                    // takes it back as it is drawn, and the ask is satisfied there (R3).
                    enterSettings(
                      settingsPlace(
                        level,
                        inFront,
                        level === "workspace" ? settingsWorkspace : undefined,
                      ),
                    );
                  }}
                  onDone={() => leaveSettings()}
                  back={backOffered}
                  hand={inFront === undefined ? undefined : hand}
                  note={
                    settingsNoteShown !== undefined && (
                      <Notice
                        cause={settingsNoteShown.cause}
                        onDismiss={() => setNoteDismissed(settingsNoteShown.cause)}
                      >
                        {settingsNoteShown.words}
                      </Notice>
                    )
                  }
                  said={
                    saidInSettings && (
                      <ActionResultNotice
                        cause={`result:${saidInSettings.from}`}
                        said={saidInSettings}
                        onClose={() => setClosedSaid(saidInSettings)}
                        onSettings={followSaid}
                        // Said aloud already, while a project is under Settings (`SaidAloud`).
                        quiet={inFront !== undefined}
                      />
                    )
                  }
                />
              )}
            </main>
          </div>

          <OpensOnceClosed waiting={waitSaid} />

          {/* What opening a project puts in force, and the question about it (ADR 0035).
          Nothing has been attached and nothing has been started while this is up: cancelling
          leaves the window exactly as it was. One at a time, oldest first. */}
          <DialogEdges>
            {approving[0] && (
              <ApprovePlane
                // Each project's question is a new dialog, with a boundary of its own (#11011).
                key={approving[0].path}
                ask={approving[0]}
                onApprove={(ask) => void approveProject(ask)}
                onCancel={() =>
                  setApproving((queue) => queue.filter((q) => q.path !== approving[0].path))
                }
              />
            )}

            {/* Making a project: a plane charter scaffolds, opened through the gate like any other
          (ADR 0035, spec decision 27). The window's, like the opener — what it ends in
          is a project this window holds — and mounted only while it is up. */}
            {creating && (
              <NewProject
                trouble={createTrouble}
                forgeAsk={createForgeAsk}
                onEdit={() => setCreateForgeAsk(undefined)}
                making={makingProject}
                onCreate={(path, planeIsThisRepo, adopt, protection) =>
                  void makeProject(path, planeIsThisRepo, adopt, protection)
                }
                onOpenRepo={(path, protection) => dialogRepo(path, protection)}
                opening={openingRepo}
                onCancel={() => {
                  setCreating(false);
                  setCreateTrouble(undefined);
                  setCreateForgeAsk(undefined);
                }}
              />
            )}

            {/* The primary input (spec decision 1), and there is exactly one of it.
          **Always mounted**, because what opens it is a keystroke it listens for itself, on
          the window, capture-phase — a palette the window had to decide to render would be
          one the operator could not reach from inside a pane's terminal, and one that waited
          for the core to answer would swallow the first `F2` of every launch.
          **Once**, because that listener claims `F2` from the whole window: a second palette
          mounted behind a project tab would open two on one keypress.
          What it lists is the project in front's own catalogue, which travels up with the
          rest of that project's report, and the window's own when there is none — whose
          refusals are #111's. Under Settings it is the window's rows with Settings' own, and
          a row that is not Settings' closes Settings first (`runUnderSettings`). */}
            <Palette
              offers={coverOffers ?? paletteOffers ?? openerOffers}
              projects={{ rows: switcherRows, asked: switcherAsk }}
              files={files}
              artifacts={paletteArtifacts}
              chats={paletteChats}
              said={said}
              onSettings={followSaid}
              onRun={covered ? runUnderSettings : (saying?.run ?? run)}
              onOpened={setPaletteOpen}
            />

            {/* What has contributed what to this window (ADR 0041 item 5). Mounted only
          while it is asked for: it reads every installed extension's files to re-take its
          fingerprint, and a launch does not pay for that unless somebody looked. */}
            {extensions && <Extensions onClose={() => setExtensions(false)} plane={inFront} />}

            {asking && <QuitWarning chats={everyEnding} onQuit={quit} onCancel={dontQuit} />}

            {/* The one question a close asks about a view's unsaved work (#3929): a project's, a
          quit's. */}
            {unsavedAsk && (
              <DialogEdge
                onClose={() => {
                  unsavedAnswered();
                  keepEditing(unsavedAsk.work, unsavedAsk.kept);
                }}
              >
                <UnsavedWorkQuestion asked={unsavedAsk} onAnswered={unsavedAnswered} />
              </DialogEdge>
            )}

            {closing !== undefined && (
              <ClosingProject
                name={calledOn(closing)}
                chats={reports[closing]?.ending ?? []}
                waiting={reports[closing]?.waitingOnRequests}
                heard={reports[closing]?.settled ?? false}
                onClose={() => {
                  const plane = closing;
                  setClosing(undefined);
                  void letGoOf(plane).then((answer) =>
                    setReport(
                      answer.ok
                        ? answer.said
                          ? { from: `project.close:${plane}`, refused: false, words: answer.said }
                          : undefined
                        : { from: `project.close:${plane}`, refused: true, words: answer.refused },
                    ),
                  );
                }}
                onCancel={() => setClosing(undefined)}
              />
            )}

            {relaunchAsking && (
              // The safe answer, as Escape is.
              <DialogEdge
                closeSays="Close reopens all sessions."
                onClose={() => relaunchAsking.answer("ReopenAll")}
              >
                <RelaunchAsk
                  question={relaunchAsking.question}
                  nameOf={calledOn}
                  onAnswer={relaunchAsking.answer}
                />
              </DialogEdge>
            )}
          </DialogEdges>
        </UpdatesHere.Provider>
      </SeenRowsOf.Provider>
    </div>
  );
}

/**
 * What a project is called on its tab: the directory's own name.
 *
 * Two projects can share one, so the tab carries the whole path as its tooltip and the strip is
 * never the only way to tell them apart. Both separators, because a `PlaneId` is a root as the
 * operating system spells it and Windows spells it with backslashes.
 */
function calledOn(plane: string): string {
  const parts = plane.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? plane;
}

/** **What a tab window asks the holder** (`ask_settings_in_holder`): a way in, in `plane`. */
function inTheHolder(at: SettingsAt, plane: PlaneId): SettingsInHolder {
  const link = at.link;
  return {
    level: at.level,
    plane,
    workspace: at.workspace ?? null,
    link:
      link === undefined
        ? null
        : {
            group: link.group,
            workspace: link.workspace ?? null,
            setting: link.setting ?? null,
            control:
              link.control === undefined
                ? null
                : { words: link.control.words, about: link.control.about ?? null },
          },
    origin:
      at.origin === undefined
        ? null
        : { plane: at.origin.plane, chat: at.origin.chat, window: at.origin.window ?? null },
  };
}

/** **What the holder hears a tab window ask**, as a way into Settings here. */
function fromTheTabWindow(asked: SettingsInHolder): SettingsAt {
  const link = asked.link;
  const control = link?.control ?? null;
  return {
    level: asked.level,
    plane: asked.plane,
    ...(asked.workspace === null ? {} : { workspace: asked.workspace }),
    ...(link === null
      ? {}
      : {
          link: {
            group: link.group,
            ...(link.workspace === null ? {} : { workspace: link.workspace }),
            ...(link.setting === null ? {} : { setting: link.setting }),
            ...(control === null
              ? {}
              : {
                  control: {
                    words: control.words,
                    ...(control.about === null ? {} : { about: control.about }),
                  },
                }),
          },
        }),
    ...(asked.origin === null
      ? {}
      : {
          origin: {
            plane: asked.origin.plane,
            chat: asked.origin.chat,
            ...(asked.origin.window === null ? {} : { window: asked.origin.window }),
          },
        }),
  };
}

/** The window's one Settings state (#9997): `settings` in `App` says what each part is for. */
type WindowSettings = SettingsAt & {
  /** Whether Settings is drawn over the window (#10011). */
  shows: boolean;
  /** **A change only a chat's next start takes was written** since this way in (#10002): Back's
   *  chat offers Restart chat and try again. */
  startsOnlyChanged?: boolean;
};

export default App;
