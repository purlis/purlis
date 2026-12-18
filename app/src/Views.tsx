// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { ChatScreenTab } from "./ChatScreenTab";
import { CHAT_SCREEN } from "./closedChat";
import {
  Fragment,
  Suspense,
  lazy,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type ComponentProps,
  type ReactNode,
} from "react";
import { useLentMemoryStores } from "./MemoryEdits";
import {
  Activity,
  Archive,
  BadgeCheck,
  Brain,
  Bug,
  ChartColumn,
  ChartLine,
  CircleDashed,
  Cpu,
  Download,
  FileCode,
  GitCompare,
  FileText,
  FolderGit2,
  GitPullRequest,
  Globe,
  History,
  KeyRound,
  LayoutGrid,
  ListChecks,
  ListOrdered,
  ListTodo,
  LoaderCircle,
  MonitorSmartphone,
  ScrollText,
  Puzzle,
  RefreshCw,
  Save,
  Send,
  Sparkles,
  Settings2,
  UserRound,
} from "lucide-react";
import { PersonaMark } from "./PersonaMark";
import { PersonaMarkPicker } from "./PersonaMarkPicker";
import { PersonaProfileMissing } from "./PersonaProfileMissing";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { ARTIFACT_VIEW, artifactOf } from "./artifacts";
import { ArtifactTab } from "./ArtifactTab";
import { AskFirst, runExtensionAction } from "./ExtensionAction";
import { OffWhenReadOnly, useReadOnlySaid } from "./ReadOnlyLine";
import { LandAsk, PushAsk, askLand } from "./ChangeActions";
import { PanelList } from "./PanelList";
import { HarnessSetupTab } from "./HarnessSetupTab";
import { RepoInstructionsTab } from "./RepoInstructionsTab";
import { FirstTaskTab, type FirstTaskDoes } from "./FirstTaskTab";
import { SettingsTab } from "./settings/SettingsTab";
import { DispatchLimitsTable } from "./settings/dispatch";
import {
  commands,
  type ExtensionCommand,
  type ChangeList,
  type ExtensionView,
  type LandQuestion,
  type MemoryView,
  type PanelBlock,
  type PanelPoint,
  type PanelRow,
  type PlaneId,
  type RowAction,
  type ViewAnswer,
} from "./bindings";
import { MemoryTab } from "./MemoryTab";
import { MemoryArchiveTab } from "./MemoryArchiveTab";
import { PoolSetupTab } from "./PoolSetupTab";
import { catalogueMenu } from "./Menus";
import {
  ARCHIVE_VIEW,
  DRAFT,
  MEMORY_VIEW,
  SHARED_MEMORY_VIEW,
  archiveOf,
  archiveTitle,
  archiveView,
  isMemory,
  memoryRefOf,
} from "./memories";
import { HeadingOffer } from "./PanelSection";
import { SavingView } from "./SavingView";
import { LicencesView } from "./LicencesView";
import { ShortcutsView } from "./keys/ShortcutsView";
import { AgentIdentityTab } from "./AgentIdentityTab";
import { GitLabAccessTab } from "./GitLabAccessTab";
import { DevicesView } from "./DevicesView";
import { BrowserView } from "./BrowserView";
import { BrowserTimeline } from "./BrowserTimeline";
import { isBrowserTimeline } from "./browserTimelines";
import { BROWSER_VIEW, isBrowser } from "./browsers";
import { BROWSERS_GRID_VIEW, isBrowsersGrid } from "./browsersGrid";
import { BrowsersGridTab } from "./BrowsersGridTab";
import { INSPECTOR_VIEW, isInspector } from "./inspector";
import { InspectorView } from "./InspectorView";
import { SessionRecordTab } from "./SessionRecordTab";
import { useSessionOffers } from "./sessionOffers";
import { TodoTab } from "./TodoTab";
import { TODO_VIEW, todoRefOf } from "./todos";
import { PLANE_ROOT, outsideFileOf, pieceDiffOf, pieceOf } from "./pieceViews";
import type { PieceFilesTab as FilesTab } from "./editor/PieceFiles";
import { SESSION_VIEW, sessionTitle, sessionView } from "./sessions";
import { ActivityTab } from "./ActivityTab";
import { ChatNetworkTab } from "./ChatNetworkTab";
import { ChatLogTab } from "./ChatLogTab";
import { CHAT_NETWORK_VIEW, chatNetworkSession, isChatNetwork } from "./chatNetwork";
import { CHAT_LOG_VIEW, chatLogName, chatLogSession, isChatLog } from "./chatLog";
import { ACTIVITY_VIEW, activitySession, isActivity } from "./activity";
import { DispatchesTab } from "./DispatchesTab";
import { TaskChangesTab } from "./TaskChangesTab";
import { TASK_CHANGES_VIEW, taskChangesOf, taskChangesTitle, taskChangesView } from "./taskChanges";
import { PROPOSED_CHANGE_VIEW } from "./proposedChangeOpen";
import { ProposedChangeTab } from "./ProposedChangeTab";
import { RUNNER_WRITE_VIEW } from "./runnerWriteOpen";
import { RUNNER_DISPATCH_VIEW } from "./runnerDispatchOpen";
import { RunnerDispatchTab } from "./RunnerDispatchTab";
import { RunnerWriteTab } from "./RunnerWriteTab";
import { DISPATCHES_VIEW, isDispatches } from "./dispatches";
import { SKILL_STUDIO_VIEW, isSkillStudio } from "./skillStudio";
import { SkillStudioTab } from "./SkillStudioTab";
import {
  POOL_SETUP_VIEW,
  SAVING_VIEW,
  LICENCES_VIEW,
  SHORTCUTS_VIEW,
  AGENT_IDENTITY_VIEW,
  GITLAB_ACCESS_VIEW,
  DEVICES_VIEW,
  SETTINGS_TAB_TITLE,
  settingsLevelOf,
  settingsView,
  viewKey,
  WORK_VIEW,
  workOf,
  workspaceSettingsTitle,
  workspaceSettingsView,
  type ViewRef,
} from "./tabs";
import { WorkView } from "./WorkView";
import { VaultTab } from "./VaultTab";
import {
  chatLogId,
  listedMemoryOffers,
  memoryKeyRun,
  toKeep,
  type Catalogued,
  type Offer,
} from "./actions";
import { factsChanged } from "./extensionFacts";
import { onExtensionsChanged } from "./extensionsOn";
import { ViewOpenButton } from "./ViewOpen";
import {
  memoryIn,
  personaIn,
  workIn,
  sessionsAt,
  todosIn,
  useViewChanged,
  type About,
} from "./planeChanged";
import { Button } from "./ui/button/Button";
import { Tooltip } from "./ui/tooltip/Tooltip";
import {
  Table as DataTable,
  TableBody,
  TableCell,
  TableColumn,
  TableHeader,
  TableRow,
} from "./ui/table/Table";

/** What `workspaceSettingsView` names Settings at a workspace's level (SE-20). */
const WORKSPACE_SETTINGS = "workspace-settings";

/** What `repoInstructionsView` names a workspace's repo instructions view (FR-18a). */
const REPO_INSTRUCTIONS = "repo-instructions";

/** What `firstTaskView` names the first task's view (FR-28). */
const FIRST_TASK = "first-task";
/** What `harnessSetupView` names the harness setup view (FR-29). */
const HARNESS_SETUP_VIEW = "harness-setup";

/**
 * **Views: what a tab shows when it does not show a chat** — ADR 0043 as amended
 * 2026-09-23, and ADR 0041 stage 2's window half.
 *
 * A tab is a layout of panes and a pane holds a session or a view (`tabs.ts`). A view is named
 * by data — who draws it, which of theirs, what it is about — and **opening one asks the core
 * one question** (`open_view`), whose answer is the panel vocabulary and nothing else: notes,
 * facts, lists and charts. charter's own persona view and an approved extension's statistics come
 * down that one command and are drawn by the code below; this file cannot tell them apart
 * except by whose they are, which it says. That is the operator's *"100% pluggable"*, as a
 * property of the code rather than a promise: the personas are a plugin like any other, and
 * what charter does for them an extension's view gets too.
 *
 * **Asked once per opening, and never on a timer.** ADR 0041's minimum capability is *one round
 * trip per deliberate human action*; a view that polled would be a program running on nobody's
 * say-so. Bringing the tab forward again is how the operator asks again. A tab a launch put back
 * waits for a press before an extension's program is asked anything (`tabs.Content.waits`).
 */

/**
 * The views approved extensions offer this window, asked once for the window after its first
 * frame — the same shape and the same reasons as `useContributedPanels`: a survey re-hashes
 * every installed extension's directory, and a refusal means nothing is offered rather than
 * that the region fails.
 */
export function useExtensionViews(): ExtensionView[] {
  const [views, setViews] = useState<ExtensionView[]>([]);
  // **Taken again when an extension is approved, removed or turned on or off** (#4769): a
  // removed extension's offers are withdrawn and its open view says it is gone.
  const [asked, setAsked] = useState(0);
  useEffect(() => onExtensionsChanged(() => setAsked((n) => n + 1)), []);
  const last = useRef<readonly ExtensionView[] | undefined>(undefined);
  useEffect(() => {
    let gone = false;
    void commands
      .extensionViews()
      .then((said) => {
        if (gone || said.status === "error") return;
        const now = said.data ?? [];
        // A first survey says only what is here: nothing went before it was taken.
        viewsWent(last.current ?? [], now);
        last.current = now;
        setViews(now);
      })
      .catch(() => {
        // Nothing: no view is offered, and `Extensions.tsx` is where the reason is read.
      });
    return () => {
      gone = true;
    };
  }, [asked]);
  return views;
}

/** **The extensions' views that went while this window was open** (#4769, prototype
 *  `view-open-beside` Q4 A), by `extension/id`: an open one keeps its pane and says it is not
 *  here any more, with Close pane. Only a survey taken again can say one went, so a view a
 *  launch put back for an extension since removed is the core's `gone` answer, as before. */
const wentThisSession = new Set<string>();
const wentListeners = new Set<() => void>();
const wentKey = (extension: string, id: string) => `${extension}/${id}`;

function viewsWent(was: readonly ExtensionView[], now: readonly ExtensionView[]) {
  const still = new Set(now.map((one) => wentKey(one.extension, one.id)));
  let changed = false;
  for (const one of was) {
    const key = wentKey(one.extension, one.id);
    if (!still.has(key) && !wentThisSession.has(key)) {
      wentThisSession.add(key);
      changed = true;
    }
  }
  // One that came back (approved again) is here again.
  for (const key of still) if (wentThisSession.delete(key)) changed = true;
  if (changed) for (const listener of [...wentListeners]) listener();
}

function subscribeWent(listener: () => void) {
  wentListeners.add(listener);
  return () => {
    wentListeners.delete(listener);
  };
}

/** Whether `view` is an extension's view that went while this window was open. */
function useViewWent(view: ViewRef): boolean {
  return useSyncExternalStore(
    subscribeWent,
    () => view.from !== null && wentThisSession.has(wentKey(view.from, view.view)),
  );
}

/**
 * The palette commands approved extensions add to this window (charter-app#341), asked once for
 * the window after its first frame on `useExtensionViews`'s terms: a refusal means none are
 * offered rather than that the palette fails.
 */
export function useExtensionCommands(): ExtensionCommand[] {
  const [offered, setOffered] = useState<ExtensionCommand[]>([]);
  useEffect(() => {
    let gone = false;
    void commands
      .extensionCommands()
      .then((said) => {
        if (!gone && said.status !== "error") setOffered(said.data ?? []);
      })
      .catch(() => {
        // Nothing: no command is offered, and `Extensions.tsx` is where the reason is read.
      });
    return () => {
      gone = true;
    };
  }, []);
  return offered;
}

/**
 * The questions in flight, by plane and view, so one opening asks once.
 *
 * **React's development double effect mounts a view, unmounts it and mounts it again**, and an
 * operator flicking between two tabs does the same thing by hand. Each of those used to be a
 * second question to the same program while the first was still being answered, which the
 * executor refuses as *"still answering"* — a refusal the operator did nothing to earn. A second
 * asker of the same view while the first is out shares the first's answer; the core queues
 * questions to one extension about different views (`views.rs`, the turn it takes).
 */
const inFlight = new Map<string, Promise<ViewAnswerOrRefusal>>();

type ViewAnswerOrRefusal = { answer: ViewAnswer } | { refused: string };

/**
 * **The last reading of each workspace's changes, kept until Refresh is pressed** (charter#470).
 * That view asks a forge, and its tab's pane is drawn again every time the operator switches back
 * to its workspace; asking again then would be a forge call on a switch, which the view promises
 * not to make. So its answer is kept here, by plane and view, and only Refresh replaces it.
 */
const kept = new Map<string, ViewAnswerOrRefusal>();

/** Whether `view` is a workspace's changes, the one built-in view that reads a forge. */
function isChanges(view: ViewRef): boolean {
  return view.from === null && view.view === "changes";
}

function ask(
  plane: PlaneId,
  view: ViewRef,
  workspace: string | undefined,
): Promise<ViewAnswerOrRefusal> {
  const key = `${plane}\u0000${workspace ?? ""}\u0000${viewKey(view)}`;
  const out = inFlight.get(key);
  if (out) return out;
  const asking = commands
    .openView(plane, view.from, view.view, view.key, workspace ?? null)
    .then((said): ViewAnswerOrRefusal => {
      if (said.status === "error") return { refused: said.error };
      // An extension rewrites its facts file whenever it answers (charter-app#340), so its
      // badges and repo cells are read again now.
      if (view.from !== null) factsChanged(plane);
      return { answer: said.data };
    })
    .catch((err: unknown): ViewAnswerOrRefusal => ({ refused: String(err) }))
    .finally(() => inFlight.delete(key));
  inFlight.set(key, asking);
  return asking;
}

/**
 * What a view is about, as `purlis_core::panel::Subject` words it: charter's persona view is
 * about personas, and an extension's view says (`ExtensionView.about`). It decides which other
 * views a view offers beside itself — never the view's contributor.
 */
export function aboutOf(view: ViewRef, offered: readonly ExtensionView[]): string | undefined {
  if (view.from === null) return view.view === "persona" ? "personas" : undefined;
  return offered.find((one) => one.extension === view.from && one.id === view.view)?.about;
}

/** charter's own views' glyphs, by view — and so the list of every view charter has, which
 *  `theme/views.test.tsx` holds its token test to: a view added here is a view it must draw. */
export const OWN_MARKS: Record<string, React.ComponentType<{ className?: string }>> = {
  persona: UserRound,
  vault: KeyRound,
  settings: Settings2,
  saving: Save,
  changes: GitPullRequest,
  [SESSION_VIEW]: History,
  /** The project's dispatches (#1452). */
  [DISPATCHES_VIEW.view]: Send,
  /** Every skill a chat in the project gets, and why (#2765), behind its flag. */
  [SKILL_STUDIO_VIEW.view]: Sparkles,
  /** One skill's tab, with its runs (SK-3). */
  /** One chat's Activity (#1495). */
  [ACTIVITY_VIEW]: Activity,
  /** One chat's Network (#1662). */
  [CHAT_NETWORK_VIEW]: Globe,
  /** One chat's Chat log (R-224, `chatLog.ts`). */
  [CHAT_LOG_VIEW]: ListOrdered,
  [MEMORY_VIEW]: Brain,
  /** One todo (#1214), drawn as the Todos panel marks one. */
  [TODO_VIEW]: CircleDashed,
  [SHARED_MEMORY_VIEW.view]: Brain,
  [ARCHIVE_VIEW]: Archive,
  [WORKSPACE_SETTINGS]: Settings2,
  [REPO_INSTRUCTIONS]: FileText,
  [FIRST_TASK]: ListChecks,
  /** A workspace's Work view (W6, `WorkView.tsx`). */
  [WORK_VIEW]: ListTodo,
  [HARNESS_SETUP_VIEW]: Download,
  /** A harness's capability card (HP-19, `tabs.harnessCardView`). */
  harness: Cpu,
  "piece-files": FolderGit2,
  "piece-file": FileCode,
  /** One file of the plane root (issue 1916, `pieceViews.PLANE_FILE`). */
  "plane-file": FileCode,
  /** A file outside the project a pane's link opened (#6216, `pieceViews.OUTSIDE_FILE`). */
  "outside-file": FileCode,
  /** One file against its branch's base (FM-11). */
  "piece-diff": GitCompare,
  /** What one task changed (#1511, `taskChanges.ts`). */
  [TASK_CHANGES_VIEW]: GitCompare,
  /** A change a chat proposed, whole (#1975, `proposedChangeOpen.ts`). */
  [PROPOSED_CHANGE_VIEW]: GitCompare,
  /** A runner chat's change to the project, whole (#2046, `runnerWriteOpen.ts`). */
  [RUNNER_WRITE_VIEW]: GitCompare,
  /** A runner chat's held open or dispatch, whole (`runnerDispatchOpen.ts`). */
  [RUNNER_DISPATCH_VIEW]: GitCompare,
  /** A browser, drawn live (#2012, `browsers.ts`). */
  [BROWSER_VIEW]: Globe,
  /** Every browser in scope, live (#2027, `browsersGrid.ts`). */
  [BROWSERS_GRID_VIEW.view]: LayoutGrid,
  /** This machine and its runners (#2052, `DevicesView.tsx`). */
  [DEVICES_VIEW.view]: MonitorSmartphone,
  /** A closed task's kept screen, read-only (#6214, `ChatScreenTab.tsx`). */
  [CHAT_SCREEN]: ScrollText,
  /** What a chat acts as on a forge (#4485, `AgentIdentityTab.tsx`). */
  [AGENT_IDENTITY_VIEW.view]: BadgeCheck,
  /** The token a chat's glab is handed (#1349, `GitLabAccessTab.tsx`). */
  [GITLAB_ACCESS_VIEW.view]: KeyRound,
  /** A browser's DevTools, drawn live (#2028, `inspector.ts`). */
  [INSPECTOR_VIEW]: Bug,
  /** A pinned artifact, rendered (#5952, `artifacts.ts`). */
  [ARTIFACT_VIEW]: ChartLine,
};

/** The glyph a view's tab carries: a person for a persona, a piece of a puzzle for a view an
 *  extension offers — which says *a plugin's* before any word is read. */
export function ViewMark({ view }: { view: ViewRef }) {
  // A persona's own view wears that persona's mark (#1449), on its tab: its view repeats it
  // nowhere (#3147).
  if (view.from === null && view.view === "persona" && view.key !== "")
    return <PersonaMark persona={view.key} className="tab-mark" />;
  const Mark = view.from !== null ? Puzzle : (OWN_MARKS[view.view] ?? ChartColumn);
  return <Mark className="tab-mark" aria-hidden="true" />;
}

/**
 * One view, in a pane: its first row, the views offered beside it, and its answer.
 *
 * **It carries no title of its own** (#3147, the operator's ruling of 2026-10-24): its tab is
 * its name, and the tab and the view read as one piece, on the fill the chosen tab joins. The
 * content panel is the chosen tab's panel, named by it (`tabPanelOf`); the view's own region is
 * still named by its title for a screen reader, which no one sees.
 *
 * **The first row is charter's.** What can be done to the thing the view is about (the
 * catalogue's rows), whose it is (ADR 0041 item 5 — what is in force is shown after approval, not
 * only at it), and a button for every approved extension's view about the same subject — the
 * operator's Statistics button on a persona's tab, drawn only when an extension offers one, and
 * opening its own tab rather than a section of this one. That is the whole of the consent story:
 * **reading a persona asks no extension anything**; pressing Statistics does, and it is the
 * operator's press. The row keeps the room the pane's actions take at its end (`PaneActions`,
 * `paneFrame.css`), so nothing in it is ever under them.
 */
export function ViewPane({
  plane,
  view,
  title,
  workspace,
  waits,
  offered,
  onOpenView,
  onAsk,
  onVaultChanged,
  offerFor,
  offers,
  onPress,
  changed = 0,
  onMemorySaved,
  onCloseView,
  firstTask,
  onNewChatOn,
  split,
  onSplit,
  onShowInstead,
  pane,
  onOpenViewBeside,
  onClosePane,
}: {
  plane: PlaneId;
  view: ViewRef;
  /** What the tab is called: the view's region is named by it, and the view shows it nowhere
   *  (#3147). */
  title: string;
  /** The workspace whose strip the view is on, or `undefined` outside every workspace: its
   *  settings are a layer of what an extension's view is asked under (charter-app#280). */
  workspace?: string;
  /** Put back by a launch and not asked yet (`tabs.Content.waits`). */
  waits: boolean;
  /** Every view approved extensions offer this window. */
  offered: readonly ExtensionView[];
  onOpenView: (view: ViewRef, title: string) => void;
  /** The operator pressed to have a waiting view asked. */
  onAsk: () => void;
  /** A vault's tab wrote to its vault. */
  onVaultChanged: () => void;
  /** The catalogue, by row id: what the first row's own rows are looked up in (SI-3). */
  offerFor?: (id: string) => Offer | undefined;
  /** The same catalogue, whole: what the … of a dispatch's open chat draws its list from. */
  offers?: Catalogued;
  onPress?: (offer: Offer) => void;
  /**
   * Bumped when the plane changes on disk or a memory is written (SI-9b, ADR 0065 Q10): the
   * lists and memories charter's own views read are read again, on the trigger the Todos panel
   * refreshes on. An extension's view is never asked again for it — its program runs on a
   * press, not on a file changing.
   */
  changed?: number;
  /** A memory's tab wrote its memory: the tab follows it — its name, and its key when a new
   *  memory's tab has just made one. */
  onMemorySaved?: (from: ViewRef, memory: MemoryView) => void;
  /** Close the tab showing `view` — a new memory's Cancel. */
  onCloseView?: (view: ViewRef) => void;
  /** What the first task's tab asks the plane to do: start a run, show a run's diff (FR-28). */
  firstTask?: FirstTaskDoes;
  /** Asks for a new chat on pool `pool`: Pool setup's last screen (#4483). */
  onNewChatOn?: (pool: string, workspace?: string) => void;
  /** Where this view's divider was, as its first side's share in percent (FM-2). */
  split?: number;
  /** The operator moved this view's divider. */
  onSplit?: (split: number) => void;
  /** The pane now shows `to` rather than `from`, under `title`: a memory list's archive, or
   *  Settings at another level. */
  onShowInstead?: (from: ViewRef, to: ViewRef, title: string) => void;
  /** The pane this view is in: what its buttons' Open beside goes beside (#4769). */
  pane?: number;
  /** Opens a view beside pane `pane` (#4769), or says why not. */
  onOpenViewBeside?: (view: ViewRef, title: string, pane?: number) => void;
  /** Closes this view's pane: the way out of a view whose extension went (#4769). */
  onClosePane?: () => void;
}) {
  // **The view follows the disk itself** (FD-10): the lists and memories charter's own views
  // read are any of the plane's stores. Here and not in the window, so a memory an agent saves
  // redraws this pane and not everything around it — and only what it shows, where the tab
  // says (`followed`, #1160 L3), so a todo closed does not read every memory tab again.
  const onDisk = useViewChanged([plane], followed(view));
  /** The level this is the Settings tab at, when it is that tab (SE-16, SE-17). */
  const settingsLevel = settingsLevelOf(view);
  // **What charter can do to the thing this tab is about, on its first row** (SI-3): a persona's
  // `persona.md` handed to the operator's editor and the persona deleted, a vault deleted. The
  // catalogue's rows, so the first row, the palette and a row's menu cannot disagree, and each
  // destructive one asks in its own dialog before anything goes.
  //
  // A memory list's `+` (SI-9c, ADR 0065 Q9) is one of these rows too, drawn as the glyph the
  // right column's section headings draw it as.
  //
  // A record's Resume is the place in front's own row where it lists the record, which says
  // more than the catalogue's (`sessionOffers.tsx`, #1160).
  const sessions = useSessionOffers();
  const went = useViewWent(view);
  const ownOffer = (id: string) => sessions.get(id) ?? offerFor?.(id);
  const own = (view.from === null ? (OWN_ROWS[view.view]?.(view.key) ?? []) : []).map((id) =>
    id.startsWith("memory.new:") ? (
      onPress && <HeadingOffer key={id} offer={ownOffer(id)} onPress={onPress} />
    ) : id.startsWith("memory.archived:") ? (
      // The store's archive (KN-4), beside its `+`, drawn as the Memory section draws it.
      onPress && <HeadingOffer key={id} offer={ownOffer(id)} onPress={onPress} mark={Archive} />
    ) : (
      <OfferButton key={id} offer={ownOffer(id)} onPress={onPress} />
    ),
  );
  // **Its extension went while it was open** (#4769, Q4 A): the pane stays, and says so, with
  // Close pane. Nothing moves on its own.
  if (went) {
    return (
      <section className="view-pane view-alone" aria-label={title}>
        <EmptyState
          mark={Puzzle}
          headline={`${title} is not here any more`}
          body={`${view.from} no longer offers this view: it was turned off or removed.`}
          action={
            onClosePane === undefined ? undefined : (
              <Button onPress={onClosePane}>Close pane</Button>
            )
          }
          testid="view-gone"
        />
      </section>
    );
  }
  // **A vault is charter's own view, and the one a panel answer cannot draw**: a table the
  // operator writes to (charter-app#235). Same tab, same path, same record — its own drawing.
  // Keyed by the vault, so a pane that comes to show another vault starts from "opening".
  if (view.from === null && view.view === "vault") {
    return (
      <VaultTab
        key={`${plane}\u0000${view.key}`}
        plane={plane}
        vault={view.key}
        onChanged={onVaultChanged}
        onOpenVault={(name) => onOpenView({ from: null, view: "vault", key: name }, name)}
        actions={own}
        waits={waits}
        onAsk={onAsk}
      />
    );
  }
  // **A pinned artifact** (#5952, ADR 0122): its page in a native webview of its own, under a
  // bar purlis draws. A restored tab runs nothing until pressed (`waits`).
  const artifact = artifactOf(view);
  if (artifact !== undefined) {
    return (
      <ArtifactTab
        key={`${plane}\u0000${view.key}`}
        plane={plane}
        workspace={artifact.workspace}
        folder={artifact.folder}
        title={title}
        waits={waits}
        onAsk={onAsk}
        offerFor={offerFor}
        onPress={onPress}
      />
    );
  }
  // **The keyboard shortcuts** (#2921): the key registry's cheat sheet, with no title of its own
  // (the operator's ruling of 2026-10-24, #3147): the tab is its name.
  if (view.from === null && view.view === SHORTCUTS_VIEW.view) {
    return (
      <section
        className="view-pane view-alone"
        data-testid="view-pane-shortcuts"
        aria-label={title}
      >
        <ShortcutsView />
      </section>
    );
  }
  // **Devices** (#2052): this machine and its runners, with no title of its own (#3147).
  if (view.from === null && view.view === DEVICES_VIEW.view) {
    return (
      <section className="view-pane view-alone" data-testid="view-pane-devices" aria-label={title}>
        <DevicesView />
      </section>
    );
  }
  // **A closed task's kept screen** (#6214): *Read it* on its card, keyed by the chat's ULID.
  if (view.from === null && view.view === CHAT_SCREEN) {
    return (
      <ChatScreenTab
        key={`${plane}\u0000${view.key}`}
        plane={plane}
        chat={view.key}
        title={title}
      />
    );
  }
  // **Agent identity** (#4485): keyed by the plane, whose tool lines and personas it reads.
  if (view.from === null && view.view === AGENT_IDENTITY_VIEW.view) {
    return (
      <section
        className="view-pane view-alone"
        data-testid="view-pane-agent-identity"
        aria-label={title}
      >
        <AgentIdentityTab key={plane} plane={plane} />
      </section>
    );
  }
  // **GitLab access** (#1349): keyed by the plane, whose clones and personas it reads.
  if (view.from === null && view.view === GITLAB_ACCESS_VIEW.view) {
    return (
      <section
        className="view-pane view-alone"
        data-testid="view-pane-gitlab-access"
        aria-label={title}
      >
        <GitLabAccessTab key={plane} plane={plane} />
      </section>
    );
  }
  const about = aboutOf(view, offered);
  const beside = offered.filter(
    (one) =>
      about !== undefined &&
      one.about === about &&
      !(one.extension === view.from && one.id === view.view),
  );
  // charter's own views run no program, so there is nothing a press would be consent to.
  const holding = waits && view.from !== null;
  const memoryAt = isMemory(view) ? memoryRefOf(view.key) : undefined;
  const todoAt = view.from === null && view.view === TODO_VIEW ? todoRefOf(view.key) : undefined;
  const archiveAt = archiveOf(view);
  const piece = pieceOf(view);
  const outside = outsideFileOf(view);
  const pieceDiff = pieceDiffOf(view);
  const taskChanges = taskChangesOf(view);
  /** Whether the view draws its own first row, with nothing above it (#3147). */
  const ownFirstRow =
    !holding &&
    (settingsLevel !== undefined ||
      piece?.path !== undefined ||
      outside !== undefined ||
      pieceDiff !== undefined ||
      // A browser's site and secrets are its first row (#6937), beside the pane's grip and actions.
      isBrowser(view));
  return (
    <section
      className="view-pane"
      data-testid={`view-pane-${viewKey(view).replace(/\//g, "-")}`}
      aria-label={title}
    >
      {/* **The view's first row, with no title in it** (#3147): its tab says what it is. A
          view that draws its own first row (Settings' levels, a file's or a comparison's
          toolbar) has none here, and that row keeps the pane's actions' room itself. */}
      {!ownFirstRow && (
        <div className="view-head">
          {/* Whose an extension's view is (ADR 0041 item 5): quiet words, never a title. */}
          {view.from !== null && <span className="view-head-says">{`From ${view.from}`}</span>}
          {own}
          {beside.map((one) => {
            // Opened about the same thing this view is about: statistics from steward's tab are
            // steward's statistics, and from the whole plane's view, the whole plane's.
            const key = view.key;
            const called = key === "" ? one.title : `${one.title} · ${key}`;
            const opens: ViewRef = { from: one.extension, view: one.id, key };
            // A tab of its own, or Open beside this view's pane (#4769): the beside icon after
            // the button, ⌥ held on the press, or the press's own menu.
            return (
              <ViewOpenButton
                key={`${one.extension}/${one.id}`}
                view={opens}
                name={called}
                pane={pane}
                tooltip={`Asks ${one.extension}, in a tab of its own`}
                icon={<ChartColumn className="node-icon" aria-hidden="true" />}
                onOpen={(how) =>
                  how === "beside" && onOpenViewBeside !== undefined
                    ? onOpenViewBeside(opens, called, pane)
                    : onOpenView(opens, called)
                }
              >
                {one.title}
              </ViewOpenButton>
            );
          })}
        </div>
      )}
      {/* A persona's icon and colour, picked here and written to its definition (#1449). */}
      {view.from === null && view.view === "persona" && view.key !== "" && (
        <PersonaMarkPicker key={`${plane}\u0000${view.key}`} plane={plane} persona={view.key} />
      )}
      <div className="view-body">
        {holding ? (
          <EmptyState
            mark={Puzzle}
            headline={`${title} was open when purlis last quit`}
            body={`Showing it asks ${view.from}'s program again, and purlis does not do that until you say so.`}
            action={
              <Button variant="primary" onPress={onAsk}>
                {`Ask ${view.from}`}
              </Button>
            }
            testid="view-waits"
          />
        ) : view.from === null && view.view === PROPOSED_CHANGE_VIEW ? (
          /* A change a chat proposed to purlis's own configuration, whole, with Apply (#1975,
             PC-7). Keyed by the proposal, which is the project's. */
          <ProposedChangeTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            id={Number(view.key)}
          />
        ) : view.from === null && view.view === RUNNER_WRITE_VIEW ? (
          /* A runner chat's change to the project, whole, with Apply where it may be applied
             (#2046). Keyed by the held change, which is the project's. */
          <RunnerWriteTab key={`${plane}\u0000${view.key}`} plane={plane} id={Number(view.key)} />
        ) : view.from === null && view.view === RUNNER_DISPATCH_VIEW ? (
          /* A runner chat's held open or dispatch, whole, with Approve. Keyed by the held ask,
             which is the project's. */
          <RunnerDispatchTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            id={Number(view.key)}
          />
        ) : isBrowsersGrid(view) ? (
          /* Every browser in scope, live (#2027): its Workspace is the strip's it is on. */
          <BrowsersGridTab key={plane} plane={plane} workspace={workspace} />
        ) : isBrowser(view) ? (
          /* A browser the session host runs, drawn live from its frames (#2012). Keyed by the
             browser, so a pane that comes to show another one opens its own view. */
          <BrowserView key={`${plane}\u0000${view.key}`} plane={plane} program={view.key} />
        ) : isInspector(view) ? (
          /* A browser's DevTools, drawn live from their frames (#2028). Keyed by the browser. */
          <InspectorView key={`${plane}\u0000${view.key}`} program={view.key} />
        ) : isBrowserTimeline(view) ? (
          /* A chat's browser timeline (#2017), keyed by the chat's id, which it keeps across a
             launch. */
          <BrowserTimeline key={`${plane}\u0000${view.key}`} plane={plane} chat={view.key} />
        ) : isRepoInstructions(view) ? (
          /* The agent instructions a workspace's repo carries, offered to its memory (FR-18a):
             a preview whose press is the only thing that writes. Keyed by both, as a
             workspace's settings are. */
          <RepoInstructionsTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            workspace={view.key}
            onClose={() => onCloseView?.(view)}
          />
        ) : isFirstTask(view) ? (
          /* The first task (FR-28): two runs of one task, each on a branch of its own, keyed by
             the repo's clone the runs are cut from. */
          <FirstTaskTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            clone={view.key}
            does={firstTask}
          />
        ) : isHarnessSetup(view) ? (
          /* No harness found (FR-29): each one's installer, run in a shell tab on a press.
             Keyed by both, as the repo's instructions are. */
          <HarnessSetupTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            cwd={view.key}
            workspace={workspace ?? ""}
          />
        ) : viewKey(view) === viewKey(POOL_SETUP_VIEW) ? (
          /* Pool setup (spec #4469), keyed by the plane, whose personas it reads. */
          <PoolSetupTab
            key={plane}
            plane={plane}
            workspace={workspace}
            onOpenChat={onNewChatOn}
            onOpenPools={() => onOpenView(settingsView("you"), SETTINGS_TAB_TITLE)}
          />
        ) : isSaving(view) ? (
          /* The plane's save standing and its save button (charter-app#294). Keyed by the
             plane, so a pane that comes to show another project's starts from its own read. */
          <SavingView key={plane} plane={plane} workspace={workspace} />
        ) : isLicences(view) ? (
          /* What purlis ships that others wrote, and their licences (#1719): About's, in a tab. */
          <LicencesView />
        ) : piece !== undefined ? (
          /* A piece's files, or one of them, in the light editor (RC-5). Keyed by the view, so
             a pane that comes to show another file starts from its own read. */
          <Suspense fallback={OPENING}>
            <PieceTab
              key={`${plane}\u0000${view.key}`}
              plane={plane}
              cut={piece.place}
              path={piece.path}
              onOpenView={onOpenView}
              split={split}
              onSplit={onSplit}
              onPress={onPress}
            />
          </Suspense>
        ) : outside !== undefined ? (
          /* A file outside the project a pane's link opened (#6216), read only. */
          <Suspense fallback={OPENING}>
            <PieceTab
              key={`${plane}\u0000${view.key}`}
              plane={plane}
              cut={PLANE_ROOT}
              outside={outside}
              onOpenView={onOpenView}
            />
          </Suspense>
        ) : pieceDiff !== undefined ? (
          /* One file against its branch's base (FM-11), in the light editor's merge view. */
          <Suspense fallback={OPENING}>
            <PieceDiffTab
              key={`${plane}\u0000${view.key}`}
              plane={plane}
              cut={pieceDiff.place}
              path={pieceDiff.path}
            />
          </Suspense>
        ) : taskChanges !== undefined ? (
          /* What one task changed (#1511): its files, its diffs, and for a task on its own
             branch the person's Merge and Discard. Keyed by the dispatch's id alone. */
          <TaskChangesTab
            key={`${plane}\u0000${taskChanges}`}
            plane={plane}
            id={taskChanges}
            changed={changed + onDisk}
            onOpenView={onOpenView}
          />
        ) : isSkillStudio(view) ? (
          /* The Skill studio (#2765): read from the project's skill folders, again when the
             plane changes on disk. One tab per project (#3681), its scope and pages its own. */
          <SkillStudioTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            tab={view.key}
            changed={changed + onDisk}
            offerFor={offerFor}
            onPress={onPress}
            onOpenView={onOpenView}
          />
        ) : workOf(view) !== undefined ? (
          /* A workspace's Work view (W6, #737): its repos' forge items, from the Work model,
             asked again when the project changes on disk. A linked chat is shown through the
             catalogue's verb, as a dispatch's row does. Keyed by the workspace. */
          <WorkView
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            workspace={view.key}
            changed={changed + onDisk}
            onShowChat={(session) =>
              onPress?.({
                id: `work.chat:${session}`,
                title: "Show its chat",
                available: true,
                reason: "",
                does: { verb: "showChat", session },
              })
            }
            onStartChat={
              onPress === undefined
                ? undefined
                : (item) =>
                    onPress({
                      id: `work.start:${item}`,
                      title: "Start a chat on this",
                      available: true,
                      reason: "",
                      does: { verb: "startChatOnItem", workspace: view.key, item },
                    })
            }
          />
        ) : isDispatches(view) ? (
          /* The project's dispatches (#1452), read from the app's own records. A row opens its
             chat through the catalogue's verb, or its session record as any record opens. It
             starts narrowed to the workspace whose strip it is on (#1510). */
          <DispatchesTab
            key={`${plane}\u0000${workspace ?? ""}`}
            plane={plane}
            workspace={workspace}
            changed={changed + onDisk}
            onShowChat={(session) =>
              onPress?.({
                id: `dispatch.chat:${session}`,
                title: "Show its chat",
                available: true,
                reason: "",
                does: { verb: "showChat", session },
              })
            }
            onOpenRecord={(path, title) => onOpenView(sessionView(path), sessionTitle(title))}
            onChanges={(id, task) => onOpenView(taskChangesView(id), taskChangesTitle(task))}
            offers={offers}
            onPress={onPress}
          />
        ) : isActivity(view) ? (
          /* One chat's Activity (#1495): what it and its tasks said to each other, read from
             the app's own records and followed while it is open. A line opens its chat through
             the catalogue's verb, as a dispatch's row does. Keyed by the chat. */
          <ActivityTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            session={activitySession(view)}
            onShowChat={(session) =>
              onPress?.({
                id: `activity.chat:${session}`,
                title: "Show its chat",
                available: true,
                reason: "",
                does: { verb: "showChat", session },
              })
            }
          />
        ) : isChatNetwork(view) ? (
          /* One chat's Network (#1662): what it can reach now and what it was refused, read
             from the core as it opens. Keyed by the chat. */
          <ChatNetworkTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            session={chatNetworkSession(view)}
          />
        ) : isChatLog(view) ? (
          /* One chat's Chat log (R-224): its own timeline, read from the core's query of the
             event log as it opens, and never again by itself (R-225). Keyed by the chat. */
          <ChatLogTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            session={chatLogSession(view)}
            name={chatLogName(title)}
            onShowChat={(session) =>
              onPress?.({
                id: `chat.log.chat:${session}`,
                title: "Show its chat",
                available: true,
                reason: "",
                does: { verb: "showChat", session },
              })
            }
          />
        ) : isSession(view) ? (
          /* A session record (SI-8d): read-only Markdown the window renders from the core's
             `session_record`, keyed by the record so a pane that comes to show another starts
             from its own read. */
          <SessionRecordTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            path={view.key}
            chatNamed={(session) => {
              // Its chat's Chat log, where the window has its row (R-226): by the chat's name.
              const offer = offerFor?.(chatLogId(session));
              return offer?.available === true ? offer.name : undefined;
            }}
          />
        ) : todoAt !== undefined ? (
          /* A todo (#1214): its facts and its whole text, read again when the plane changes,
             keyed by the todo so a pane that comes to show another starts from its own read. */
          <TodoTab key={`${plane}\u0000${view.key}`} plane={plane} at={todoAt} changed={onDisk} />
        ) : memoryAt !== undefined ? (
          /* A memory (SI-9b, ADR 0065): read as Markdown, edited in place, keyed by the memory
             so a pane that comes to show another — the preview tab, replaced — starts from its
             own read. */
          <MemoryTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            at={memoryAt}
            changed={changed + onDisk}
            onSaved={(memory) => onMemorySaved?.(view, memory)}
            onClose={() => onCloseView?.(view)}
            // A gone memory's tab becomes its store's archive (#1191): nothing is left in it.
            onOpenArchive={
              onShowInstead &&
              (() => onShowInstead(view, archiveView(memoryAt.scope), archiveTitle(memoryAt.scope)))
            }
          />
        ) : archiveAt !== undefined ? (
          /* A store's archive (KN-4): what was deleted from it, read-only, each with Restore.
             Keyed by the store, so a pane that comes to show another store's starts from its
             own read. */
          <MemoryArchiveTab
            key={`${plane}\u0000${view.key}`}
            plane={plane}
            scope={archiveAt}
            changed={changed + onDisk}
          />
        ) : settingsLevel !== undefined ? (
          /* Settings (SE-16, SE-17, SE-20), at the level the tab is keyed by. Its switcher moves
             this tab to another level, or brings forward the tab already there (D-SE17a). The
             workspace it offers is the one it is at, else the one whose strip it is on. */
          <SettingsTab
            plane={plane}
            workspace={settingsLevel === "workspace" ? view.key : workspace}
            level={settingsLevel}
            onLevelChange={(to) => {
              const at = settingsLevel === "workspace" ? view.key : workspace;
              if (to === "you" || to === "project")
                onShowInstead?.(view, settingsView(to), SETTINGS_TAB_TITLE);
              else if (to === "workspace" && at !== undefined)
                onShowInstead?.(view, workspaceSettingsView(at), workspaceSettingsTitle(at));
            }}
          />
        ) : (
          /* Keyed by the view, so a pane that comes to show another view starts from "asking"
             rather than drawing the last view's answer under the new one's title. */
          <Answer
            key={`${plane}\u0000${workspace ?? ""}\u0000${viewKey(view)}`}
            plane={plane}
            view={view}
            title={title}
            workspace={workspace}
            changed={view.from === null ? changed + onDisk : 0}
            offerFor={offerFor}
            onPress={onPress}
          />
        )}
      </div>
    </section>
  );
}

/**
 * **What a view tab shows on disk, where it can say** (#1160 L1, L3): a memory and a store's
 * archive their store, a todo its workspace's todos, a session record its place's `sessions/`,
 * and a persona's view that persona's memory and the definitions its facts are read from.
 * Every other view follows all the views' stores, as each did before: a list reads a store, and
 * an extension's view is never asked again for a change anyway.
 */
function followed(view: ViewRef): About | undefined {
  if (view.from !== null) return undefined;
  const memory = isMemory(view) ? memoryRefOf(view.key) : undefined;
  if (memory !== undefined) return memoryIn(memory.scope);
  const archive = archiveOf(view);
  if (archive !== undefined) return memoryIn(archive);
  if (view.view === SESSION_VIEW) return sessionsAt(view.key);
  if (view.view === "persona" && view.key !== "") return personaIn(view.key);
  const work = workOf(view);
  if (work !== undefined) return workIn(work);
  const todo = view.view === TODO_VIEW ? todoRefOf(view.key) : undefined;
  return todo === undefined ? undefined : todosIn(todo.workspace);
}

/** The catalogue rows a charter view's first row offers, by view, for the thing it shows. */
const OWN_ROWS: Record<string, (key: string) => string[]> = {
  persona: (key) => [
    `persona.edit:${key}`,
    // The profile its chats start on (#1445): the view's Profile fact, set here.
    `persona.profile:${key}`,
    `persona.remove:${key}`,
    // The persona's memory list's `+` (SI-9c), and its archive (KN-4).
    `memory.new:persona/${key}`,
    `memory.archived:persona/${key}`,
  ],
  // The shared store's own list (ADR 0065 Q6): its `+`, and its archive (KN-4).
  [SHARED_MEMORY_VIEW.view]: () => ["memory.new:shared", "memory.archived:shared"],
  vault: (key) => [`vault.remove:${key}`],
  [SESSION_VIEW]: (key) => [`session.resume:${key}`],
  // A todo's Mark done and Forget (#1214): the focused workspace's rows, and a todo's tab is on
  // its workspace's strip, which is the focused one whenever the tab is in front.
  [TODO_VIEW]: (key) => {
    const at = todoRefOf(key);
    return at === undefined ? [] : [`todo.done:${at.slug}`, `todo.forget:${at.slug}`];
  },
  // A memory's Edit and Delete (ADR 0065 Q2) — a new memory's tab has neither yet.
  [MEMORY_VIEW]: (key) =>
    memoryRefOf(key)?.slug === DRAFT ? [] : [`memory.edit:${key}`, `memory.delete:${key}`],
};

/** One catalogue row as a first row's button, in its own words. A row the catalogue does not
 *  offer draws nothing. */
function OfferButton({ offer, onPress }: { offer?: Offer; onPress?: (offer: Offer) => void }) {
  if (!offer || !onPress) return null;
  return (
    <Button
      size="sm"
      isDisabled={!offer.available}
      tooltip={offer.available ? offer.note : offer.reason}
      onPress={() => onPress(offer)}
    >
      {offer.title}
    </Button>
  );
}

/**
 * **The light editor's tabs, loaded the first time one is drawn** (RC-5). CodeMirror and its
 * grammars are a chunk of their own, so a window that never opens a file or a diff never
 * parses any of it (ADR 0086 rows M2 and L6).
 *
 * **One lazy component for a branch's file tab and a file's own tab** (#4799), because they are
 * one chunk. A lazy component suspends the first time it is drawn even when its module is
 * loaded already, and React retries it only after its fallback has stood a while. With one per
 * kind, the first tab of the second kind waited out that retry, and the tab it replaced stayed
 * in the page, hidden, under the new tab's name. One component suspends once per window.
 */
const PieceTab = lazy(() =>
  import("./editor/PieceFiles").then(({ OutsideFileTab, PieceFilesTab, PieceFileTab }) => ({
    default: function PieceTab(
      props: ComponentProps<typeof FilesTab> & {
        path?: string;
        outside?: { session: number | null; path: string; runner?: string };
      },
    ) {
      const { path, outside, ...files } = props;
      // A file outside the project (#6216), in the same chunk, so the first one suspends once.
      if (outside !== undefined)
        return (
          <OutsideFileTab
            plane={files.plane}
            session={outside.session}
            runner={outside.runner}
            path={outside.path}
          />
        );
      return path === undefined ? (
        <PieceFilesTab {...files} />
      ) : (
        <PieceFileTab
          plane={files.plane}
          cut={files.cut}
          path={path}
          onOpenView={files.onOpenView}
          onPress={files.onPress}
        />
      );
    },
  })),
);

const PieceDiffTab = lazy(() =>
  import("./editor/PieceDiff").then((module) => ({ default: module.PieceDiffTab })),
);

/** What a light editor tab shows while its chunk arrives. */
const OPENING = <EmptyState mark={LoaderCircle} headline="Opening the light editor…" />;

/** Whether `view` is a workspace's repo instructions (FR-18a). */
function isRepoInstructions(view: ViewRef): boolean {
  return view.from === null && view.view === REPO_INSTRUCTIONS;
}

/** Whether `view` is the first task's view (FR-28). */
function isFirstTask(view: ViewRef): boolean {
  return view.from === null && view.view === FIRST_TASK;
}

/** Whether `view` is the harness setup view (FR-29). */
function isHarnessSetup(view: ViewRef): boolean {
  return view.from === null && view.view === HARNESS_SETUP_VIEW;
}

/** Whether `view` is the Saving view (charter-app#294). */
function isSaving(view: ViewRef): boolean {
  return viewKey(view) === viewKey(SAVING_VIEW);
}

/** Whether `view` is the Licences view (#1719). */
function isLicences(view: ViewRef): boolean {
  return viewKey(view) === viewKey(LICENCES_VIEW);
}

/** Whether `view` is a session record (SI-8d). */
function isSession(view: ViewRef): boolean {
  return view.from === null && view.view === SESSION_VIEW;
}

/** A view asked now, and its answer, its refusal, or the sentence saying its source has gone. */
function Answer({
  plane,
  view,
  title,
  workspace,
  changed = 0,
  offerFor,
  onPress,
}: {
  plane: PlaneId;
  view: ViewRef;
  title: string;
  workspace: string | undefined;
  /** Asks again when it moves: charter's own views only (`ViewPane.changed`). */
  changed?: number;
  /** The catalogue, by row id, and what pressing one of its rows does — what a row of charter's
   *  own view runs and what its menu lists (a persona's memories, SI-9b). */
  offerFor?: (id: string) => Offer | undefined;
  onPress?: (offer: Offer) => void;
}) {
  const { from, view: id, key } = view;
  const dispatchHeading = useId();
  const keeps = isChanges(view);
  const keptAs = `${plane}\u0000${viewKey(view)}`;
  const [said, setSaid] = useState<ViewAnswerOrRefusal | undefined>(() =>
    keeps ? kept.get(keptAs) : undefined,
  );
  // Bumped by Refresh: the one thing that asks a kept view again.
  const [round, setRound] = useState(0);
  // **What an action on one of its rows answered** (charter-app#341): the view's blocks,
  // refreshed, when it answered them; and a sentence — its refusal, or what changed outside the
  // extension's declared paths — to say above the answer.
  const [refreshed, setRefreshed] = useState<readonly PanelBlock[]>();
  // `undefined` until an action has run; then what that action came to — which replaces the
  // question's own sentence, so the red line is always about the last thing the operator did.
  const [acted, setActed] = useState<{ said: string | null }>();
  const [asking, setAsking] = useState<{ row: PanelRow; action: RowAction }>();
  // **A change's Push and Land** (#474): which change's push is being asked about, which
  // member's landing, which Land is still running its gates, and each refusal, by row.
  const [pushing, setPushing] = useState<string>();
  const [landing, setLanding] = useState<{ change: string; question: LandQuestion }>();
  const [checking, setChecking] = useState<string>();
  const [refusedAt, setRefusedAt] = useState<ReadonlyMap<string, string>>(new Map());
  /** Why the project is read-only, when it is (#826): an extension's row actions are off with
   *  it, and so are this persona's dispatch limits, which are kept in the project's file. */
  const readOnly = useReadOnlySaid();

  useEffect(() => {
    if (keeps && round === 0 && kept.has(keptAs)) return;
    let gone = false;
    void ask(plane, { from, view: id, key }, workspace).then((answered) => {
      if (keeps) kept.set(keptAs, answered);
      if (!gone) setSaid(answered);
    });
    return () => {
      gone = true;
    };
  }, [plane, from, id, key, workspace, keeps, keptAs, round, changed]);

  /** Ask a kept view again: its Refresh, and what a push or landing that ran comes to. */
  const askAgain = () => {
    kept.delete(keptAs);
    setRefusedAt(new Map());
    setSaid(undefined);
    setRound((n) => n + 1);
  };

  /** Refresh, for a kept view: its only way to be asked again. */
  const refresh = keeps ? (
    <Button
      size="sm"
      onPress={askAgain}
      icon={<RefreshCw className="node-icon" aria-hidden="true" />}
      className="view-refresh"
    >
      Refresh
    </Button>
  ) : null;

  if (said === undefined) {
    return (
      <p className="pending" aria-busy="true">
        <LoaderCircle className="node-icon spinning" />
        {keeps ? "Asking the forge…" : from === null ? "Reading the project…" : `Asking ${from}…`}
      </p>
    );
  }
  if ("refused" in said) {
    // The core's sentence, which names what refused and says what to do. A view that came up
    // empty would read as a plane with nothing in it.
    return (
      <>
        {refresh}
        <p className="trouble" role="alert">
          {said.refused}
        </p>
      </>
    );
  }
  const answer = said.answer;
  /** Run `action` on `row`, and say the refusal, or draw what it answered. */
  const act = async (
    row: PanelRow,
    action: RowAction,
    confirmed: boolean,
  ): Promise<string | undefined> => {
    if (from === null) return "purlis's own views offer no extension's actions.";
    const outcome = await runExtensionAction(
      plane,
      from,
      action,
      { view: id, key, row: row.key },
      workspace,
      confirmed,
    );
    if ("refused" in outcome) return outcome.refused;
    if (outcome.answer.blocks !== null) setRefreshed(outcome.answer.blocks);
    setActed({ said: outcome.answer.overreach });
    return undefined;
  };
  if (answer.kind === "gone") {
    // **Not an error.** A tab the last launch left open can name a persona since deleted or an
    // extension since uninstalled; there is nothing to repair, so it is a sentence in the middle
    // of the tab and the tab's `×` is the way out.
    return (
      <EmptyState headline={`${title} is not here any more`} body={answer.why} testid="view-gone" />
    );
  }
  const seen = acted === undefined ? answer.overreach : acted.said;
  const lists: readonly ChangeList[] = (keeps ? answer.changes : undefined) ?? [];
  /** Land on a member row: its gates first, and a refusal beside the row; else the question. */
  const land = (row: PanelRow) => {
    const member = memberAt(lists, row.key);
    if (member === undefined || workspace === undefined || checking !== undefined) return;
    setChecking(row.key);
    void askLand(plane, workspace, member.change, member.repo).then((said) => {
      setChecking(undefined);
      setRefusedAt((was) => {
        const now = new Map(was);
        if ("refused" in said) now.set(row.key, said.refused);
        else now.delete(row.key);
        return now;
      });
      if ("ok" in said) setLanding({ change: member.change, question: said.ok });
    });
  };
  // **Push and Land are the changes view's**, switched on by its kind; which list and which
  // row each acts on is what the core sent beside the blocks (`change::view::ChangeAt`).
  const changeBlocks =
    keeps && workspace !== undefined ? withLand(answer.blocks, lists, checking) : answer.blocks;
  return (
    <>
      {refresh}
      {seen !== undefined && seen !== null && (
        /* What the core saw change outside the extension's declared paths, or an action's
           refusal: the core's sentence, naming the extension, above what it answered. */
        <p className="trouble" role="alert">
          {seen}
        </p>
      )}
      <AnsweredBlocks
        blocks={refreshed ?? changeBlocks}
        label={title}
        offerFor={from === null ? offerFor : undefined}
        onPress={from === null ? onPress : undefined}
        listHead={
          keeps && workspace !== undefined
            ? (at) => {
                const list = lists.find((one) => one.at === at);
                const change =
                  list !== undefined && list.members.length > 0 ? list.change : undefined;
                return change === undefined ? null : (
                  <Button size="sm" onPress={() => setPushing(change)} className="change-push">
                    Push {change}…
                  </Button>
                );
              }
            : undefined
        }
        besideRow={(row) => refusedAt.get(row.key)}
        // charter's own views' acts (a change's Land) write a clone, never the project.
        actsOff={from === null ? undefined : readOnly}
        onAct={
          from === null
            ? keeps
              ? (row) => land(row)
              : undefined
            : (row, action) => {
                if (action.asks_first) {
                  setAsking({ row, action });
                  return;
                }
                void act(row, action, false).then((refused) => {
                  if (refused !== undefined) setActed({ said: refused });
                });
              }
        }
      />
      {from === null && id === "persona" && (
        /* A profile its definition names that this machine does not have: offered to be made
           here, by Add profile's own command (#2039). */
        <PersonaProfileMissing
          plane={plane}
          persona={key}
          changed={changed}
          onMade={() => setRound((n) => n + 1)}
        />
      )}
      {from === null && id === "persona" && (
        /* This persona's own dispatch limits (#1440): kept in the project's file, never its
           own, and edited here as on Settings › Project › Dispatch. */
        <section className="view-dispatch" aria-labelledby={dispatchHeading}>
          <h3 id={dispatchHeading}>Dispatch limits</h3>
          <OffWhenReadOnly>
            <DispatchLimitsTable plane={plane} scope={{ kind: "persona", name: key }} />
          </OffWhenReadOnly>
        </section>
      )}
      {asking !== undefined && from !== null && (
        <AskFirst
          extension={from}
          action={asking.action}
          onRun={() =>
            act(asking.row, asking.action, true).then((refused) => {
              // Ran: the dialog closes, and what it saw is said above the answer.
              if (refused === undefined) {
                setAsking(undefined);
                return undefined;
              }
              return { refused };
            })
          }
          onCancel={() => setAsking(undefined)}
        />
      )}
      {pushing !== undefined && workspace !== undefined && (
        <PushAsk
          plane={plane}
          workspace={workspace}
          change={pushing}
          onClose={(ran) => {
            setPushing(undefined);
            if (ran) askAgain();
          }}
        />
      )}
      {landing !== undefined && workspace !== undefined && (
        <LandAsk
          plane={plane}
          workspace={workspace}
          change={landing.change}
          question={landing.question}
          onClose={(ran) => {
            setLanding(undefined);
            if (ran) askAgain();
          }}
        />
      )}
      <p className="view-took">
        {from === null ? `read in ${answer.took_ms} ms` : `answered in ${answer.took_ms} ms`}
      </p>
    </>
  );
}

/** The Land a changes view offers on each member row (#474): charter's own button, put on the
 *  row here in the window and never by an answer, and pressed through `ChangeActions`. */
function withLand(
  blocks: readonly PanelBlock[],
  lists: readonly ChangeList[],
  checking: string | undefined,
): PanelBlock[] {
  return blocks.map((block, at) => {
    const list = lists.find((one) => one.at === at);
    if (block.kind !== "list" || list === undefined) return block;
    return {
      ...block,
      rows: block.rows.map((row) =>
        list.members.some((member) => member.key === row.key)
          ? {
              ...row,
              actions: [
                {
                  id: "land",
                  title: checking === row.key ? "Checking…" : "Land…",
                  asks_first: true,
                  deletes: false,
                },
              ],
            }
          : row,
      ),
    };
  });
}

/** The change and repo of the member row keyed `key`, as the core sent them. */
function memberAt(
  lists: readonly ChangeList[],
  key: string,
): { change: string; repo: string } | undefined {
  for (const list of lists) {
    const member = list.members.find((one) => one.key === key);
    if (member !== undefined) return { change: list.change, repo: member.repo };
  }
  return undefined;
}

/** An answer's blocks, each drawn with what a panel's is drawn with: a view's, and a studio
 *  panel's on a skill's tab (ADR 0101 §6). */
export function AnsweredBlocks({
  blocks,
  label,
  onAct,
  actsOff,
  offerFor,
  onPress,
  listHead,
  besideRow,
  current,
  rowAction,
}: {
  blocks: readonly PanelBlock[];
  label: string;
  /** What each row of a table opens, where it opens anything: a grade's scorecard (SK-59). */
  rowAction?: RowOpens;
  /** The row a table marks as the one the tab was opened on, by its key: a skill run's. */
  current?: string;
  /** What a list is headed by, from its rows: a change's Push (#474). */
  listHead?: (at: number) => ReactNode;
  /** A refusal to say beside a row, in the core's words: a Land's (#474). */
  besideRow?: (row: PanelRow) => string | undefined;
  /** Run one of the extension's actions a row offers; `undefined` for charter's own views. */
  onAct?: (row: PanelRow, action: RowAction) => void;
  /** Why an extension's row actions are off: a read-only project's sentence (#826). */
  actsOff?: string;
  /** The catalogue, for charter's own views only: an extension's rows run no charter verb. */
  offerFor?: (id: string) => Offer | undefined;
  onPress?: (offer: Offer) => void;
}) {
  const [open, setOpen] = useState<string>();
  // **A memory row's own rows** (SI-9b): Open, Edit and Delete for each memory this view lists
  // (`actions.listedMemoryOffers`, which a workspace's Memory section uses too).
  // And a Move into each of the project's other stores (#1190), which the window lends.
  // A Move into a LIVE workspace's journal says it is published, so the LIVE names come too.
  // On a read-only project its Edit, Delete and Move are off with the project's sentence (#826).
  const { stores, live, readOnly } = useLentMemoryStores();
  const memories = useMemo(
    () => listedMemoryOffers(blocks, stores, live, readOnly),
    [blocks, stores, live, readOnly],
  );
  const lookUp = (id: string) => memories.get(id) ?? offerFor?.(id);
  return (
    <>
      {blocks.map((block, at) =>
        block.kind === "note" ? (
          <p
            /* By position: an answer's blocks arrive whole from one round trip and are never
               spliced, which is `Panels.tsx`'s reason for the same key. */
            key={at}
            className={block.tone === "trouble" ? "trouble" : "note"}
            role={block.tone === "trouble" ? "alert" : undefined}
          >
            {block.text}
          </p>
        ) : block.kind === "chart" ? (
          <Chart key={at} chart={block} />
        ) : block.kind === "facts" ? (
          <Facts key={at} facts={block} />
        ) : block.kind === "table" ? (
          <Table
            key={at}
            table={block}
            current={current}
            offerFor={onPress === undefined ? undefined : lookUp}
            onPress={onPress}
            rowAction={rowAction}
          />
        ) : (
          <Fragment key={at}>
            {listHead?.(at)}
            <PanelList
              rows={block.rows}
              empty={block.empty}
              label={label}
              open={open}
              onOpen={setOpen}
              onAct={onAct}
              actsOff={actsOff}
              // The empty list's way out (#1156): the catalogue's row, as a row's is.
              offerFor={onPress === undefined ? undefined : lookUp}
              onRun={
                onPress === undefined
                  ? undefined
                  : (runs, kept) => {
                      // The catalogue's row or nothing, as a panel's rows are (`Panels.tsx`); a
                      // double-click keeps what a single click previews (`actions.toKeep`).
                      const offer = lookUp(runs);
                      if (offer) onPress(kept ? toKeep(offer) : offer);
                    }
              }
              // A Land's refusal beside its member's row (#474), under its words.
              besideRow={besideRow}
              menuOf={(row) => {
                // A refused row says why and offers nothing else.
                if (besideRow?.(row) !== undefined) return undefined;
                const memory = onPress === undefined ? undefined : memoryKeyRun(row.runs);
                return memory === undefined || onPress === undefined
                  ? undefined
                  : /* Open, Edit | Delete (ADR 0065 Q12): this memory's rows. */
                    catalogueMenu({ on: "memory", key: memory }, memories, onPress);
              }}
              // A tab has the room a side region does not, so a page is twenty rather than twelve.
              page={20}
            />
          </Fragment>
        ),
      )}
    </>
  );
}

/** A table block, as the wire carries it. */
export type TableBlock = Extract<PanelBlock, { kind: "table" }>;

/** **What each row of a table opens** (SK-59): its column's heading, the press's words, and
 *  what the press opens, by the row's key. */
export type RowOpens = {
  column: string;
  label: string;
  onOpen: (key: string) => void;
};

/**
 * **Rows of words under named columns** — `purlis_core::panel::Block::Table`: a skill's Runs
 * panel, and a studio panel's. The table family's data table (`ui/table`), so a screen reader reads each
 * cell with its column; the row the tab was opened on (`current`) is marked and scrolled to.
 * With no rows, the block's own claim and what to do, as a list's empty state says them.
 */
export function Table({
  table,
  current,
  offerFor,
  onPress,
  rowAction,
}: {
  table: TableBlock;
  current?: string;
  /** What each row opens, in a column of its own after the table's. */
  rowAction?: RowOpens;
  /** The catalogue, for purlis's own tables: the empty state's way out is one of its rows. */
  offerFor?: (id: string) => Offer | undefined;
  onPress?: (offer: Offer) => void;
}) {
  const shown = useRef<HTMLTableRowElement>(null);
  useEffect(() => {
    shown.current?.scrollIntoView?.({ block: "nearest" });
  }, [table, current]);
  if (table.rows.length === 0) {
    // **The way out is the catalogue's row** (#1156), as a list's empty state's is: drawn only
    // while the catalogue offers it.
    const offer = table.empty.offer === null ? undefined : offerFor?.(table.empty.offer);
    return (
      <EmptyState
        variant="panel"
        headline={table.empty.headline}
        body={table.empty.body ?? undefined}
        action={
          offer === undefined || onPress === undefined ? undefined : (
            <Button
              variant="primary"
              isDisabled={!offer.available}
              tooltip={offer.available ? offer.note : offer.reason}
              onPress={() => onPress(offer)}
            >
              {offer.title}
            </Button>
          )
        }
        testid="table-empty"
      />
    );
  }
  return (
    <DataTable aria-label={table.caption}>
      <TableHeader>
        {table.columns.map((column, at) => (
          /* By position: two columns may share a heading, and the order is the producer's. */
          <TableColumn key={at} id={`column-${at}`} isRowHeader={at === 0}>
            {column}
          </TableColumn>
        ))}
        {rowAction !== undefined && <TableColumn id="column-opens">{rowAction.column}</TableColumn>}
      </TableHeader>
      <TableBody>
        {table.rows.map((row) => {
          const isCurrent = current !== undefined && row.key === current;
          return (
            <TableRow
              key={row.key}
              id={row.key}
              textValue={row.cells[0] ?? row.key}
              ref={isCurrent ? shown : undefined}
              data-testid={`table-row-${row.key}`}
              current={isCurrent}
            >
              {row.cells.map((cell, at) => (
                <TableCell key={at}>{cell}</TableCell>
              ))}
              {rowAction !== undefined && (
                <TableCell>
                  <Button size="sm" variant="ghost" onPress={() => rowAction.onOpen(row.key)}>
                    {rowAction.label}
                  </Button>
                </TableCell>
              )}
            </TableRow>
          );
        })}
      </TableBody>
    </DataTable>
  );
}

/** A facts block, as the wire carries it. */
export type FactsBlock = Extract<PanelBlock, { kind: "facts" }>;

/**
 * **Labelled facts, as a description list** — `purlis_core::panel::Block::Facts`: what a
 * persona's definition says, label beside value, the two columns the persona card drew. A
 * `<dl>` because that is what it is, so a screen reader announces each value with its label.
 */
export function Facts({ facts }: { facts: FactsBlock }) {
  return (
    <dl className="facts" data-testid="facts">
      {facts.facts.map((fact, at) => (
        /* By position: a block's facts arrive whole and are never spliced, and two facts may
           share a label. */
        <div key={at} className="fact">
          <dt>{fact.label}</dt>
          <dd>{fact.value}</dd>
        </div>
      ))}
    </dl>
  );
}

/** A chart block, as the wire carries it. */
export type ChartBlock = Extract<PanelBlock, { kind: "chart" }>;

/**
 * **A chart, drawn by charter from numbers and words** — `purlis_core::panel::Chart`.
 *
 * Everything that makes it look like something is charter's: each point is its own series, its
 * bar the chart palette's next colour (`chart.1` to `chart.8`, then round again, #2522) on the
 * track's `surface.sunken`, scaled to the largest value here, and every label is a text node. The producer chose the numbers, the words and one of two shapes; it
 * could not choose a colour, a width, a font or an axis, because the vocabulary has no word for
 * any of them.
 *
 * **It is a list to a screen reader, and that is the accessible version of a bar chart**: each
 * point reads as its label, its value and its note — *"steward 30 · 71%"* — and the bar itself
 * is `aria-hidden`, because a length is the one thing about it that is not also said in words.
 *
 * **Still.** No transition and no entry animation: an answer arrives once per opening, and a
 * chart whose bars grew into place every time it was opened would be motion that says nothing
 * the numbers do not (charter-app#209's rule about what stays still).
 */
export function Chart({ chart }: { chart: ChartBlock }) {
  const most = Math.max(1, ...chart.points.map((point) => point.value));
  const columns = chart.shape === "columns";
  return (
    <figure className={columns ? "chart chart-columns" : "chart chart-bars"} data-testid="chart">
      <figcaption>
        {chart.title}
        {chart.unit !== null && <span className="chart-unit">{` · ${chart.unit}`}</span>}
      </figcaption>
      {chart.points.length === 0 ? (
        <p className="none">Nothing to draw.</p>
      ) : (
        <ol className="chart-points" aria-label={chart.title}>
          {chart.points.map((point, at) => (
            <ChartPoint
              /* By position: two points may share a label ("0 others" and a persona called
                 that), and the order is the producer's meaning. */
              key={at}
              point={point}
              share={point.value / most}
              columns={columns}
              series={(at % CHART_SERIES) + 1}
            />
          ))}
        </ol>
      )}
    </figure>
  );
}

/** How many colours the chart palette has (`chart.1` to `chart.8`): a ninth point takes the
 *  first again. */
const CHART_SERIES = 8;

function ChartPoint({
  point,
  share,
  columns,
  series,
}: {
  point: PanelPoint;
  share: number;
  columns: boolean;
  /** Which of the chart palette's colours its bar is drawn in, 1 to 8. */
  series: number;
}) {
  // A percentage of the track, which is a length and not a colour or a timing, so it is the
  // one inline style this file writes. Never zero-width for a non-zero value: a bar that
  // rounds to nothing reads as a count of nothing.
  const percent = point.value === 0 ? 0 : Math.max(2, Math.round(share * 100));
  const size = `${percent}%`;
  return (
    <li className="chart-point">
      <Tooltip tip={point.label}>
        <span className="chart-label">{point.label}</span>
      </Tooltip>
      <span className="chart-track" aria-hidden="true">
        <span
          className="chart-bar"
          data-series={series}
          style={columns ? { blockSize: size } : { inlineSize: size }}
        />
      </span>
      <span className="chart-value">
        {point.value}
        {point.note !== null && <span className="chart-note">{` · ${point.note}`}</span>}
      </span>
    </li>
  );
}
