// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * Every action the window can do, in one list.
 *
 * **The palette invents no command list of its own, and neither does the bar.** The tmux
 * frame learned this the expensive way: `charter/frame/palette.py` builds its rows out of
 * `frame/actions.py`'s offers and nothing else, because the menu it replaced had grown a
 * second answer to "how do I do a thing" and the two answers drifted. Here the same rule is
 * kept by making :func:`catalogue` the only place an action is written down — the header's
 * buttons are a view of it, filtered to the few ids that have earned a permanent place on
 * the bar, and the palette is a view of all of it. Delete a row here and the button goes
 * with it, which is what a test asserts.
 *
 * **An offer is DATA, not a closure.** What a row does is a `Does` — a value naming the verb
 * and what it is about — and the window turns that into work through :func:`perform`, in an
 * event handler. Two things fall out of that. The catalogue is a pure function of the window
 * as it stands, so the whole of it can be asserted on without a window; and no row can be
 * holding a stale copy of the arrangement it was built from, because a row holds no copy of
 * anything.
 *
 * **An action that cannot run right now is listed WITH ITS REASON.** It is never dropped: an
 * operator cannot ask about an option they cannot see. `available` and `reason` are two
 * fields rather than one derived from the other, so a row that says the wrong thing is a
 * defect here and not an ambiguity in the surface drawing it.
 *
 * **A refusal is a value, not a throw.** `perform` answers a `Ran`, so a refusal the core
 * gave travels to the operator as the core's own sentence rather than as whatever a `catch`
 * decided to say about it.
 */
import { cannotReopen, chatScreenTitle, chatScreenView } from "./closedChat";
import { splitRefused } from "./paneFold";
import type { Size } from "./paneDrop";
import type {
  ChatCard,
  ChatWorktree,
  Curations,
  ExtensionCommand,
  ExtensionView,
  FinishedTask,
  FolderRow,
  HarnessGlance,
  StudioLink,
  MemoryScope,
  PanelBlock,
  RowAction,
  SubjectCurations,
} from "./bindings";
import type { Failed } from "./repoClones";
import { activityTitle, activityView } from "./activity";
import { chatNetworkTitle, chatNetworkView } from "./chatNetwork";
import { chatLogTitle, chatLogView } from "./chatLog";
import { DISPATCHES_TITLE, DISPATCHES_VIEW } from "./dispatches";
import { BROWSERS_GRID_TITLE, BROWSERS_GRID_VIEW } from "./browsersGrid";
import {
  SKILL_NEEDS_IN,
  SKILL_STUDIO_IN,
  SKILL_STUDIO_SHOW,
  SKILL_STUDIO_TITLE,
  SKILL_STUDIO_VIEW,
  asPersona,
  OPEN_SKILL_STUDIO,
  skillStudioAs,
  skillNeedsAs,
  skillStudioAt,
  inWorkspace,
  skillStudioView,
} from "./skillStudio";
import { backSaid } from "./chatState";
import { listed as namesListed } from "./chatMoves";
import { chatNumberIn } from "./chatNumber";
import { handedOff, tasksOf, type ListedChat } from "./chatsTree";
import { MAIN } from "./here";
import {
  DRAFT,
  MEMORY_VIEW,
  SHARED_MEMORY_TITLE,
  SHARED_MEMORY_VIEW,
  archiveTitle,
  archiveView,
  archiveWhere,
  memoryKey,
  memoryOf,
  memoryRefOf,
  scopeKey,
  type MemoryRef,
} from "./memories";
import { publishedSaid } from "./memoryMoves";
import { SAID } from "./menuWords";
import { searchFromFocus, type SearchAsk } from "./contentSearch";
import { pieceFilesTitle, pieceFilesView, type Place } from "./pieceViews";
import { screenReaderMode, setScreenReaderMode } from "./screenReader";
import { QUIET_NOW, quietNow, setQuietNow } from "./quiet";
import type { SandboxSwitch } from "./sandboxSwitch";
import { searchKeySaid } from "./searchKey";
import { SESSION_VIEW, sessionTitle, sessionTitleOf, sessionView } from "./sessions";
import { shellKeySaid } from "./shellKey";
import { switcherKeySaid } from "./switcherKey";
import { focusKeySaid, shortcutsKeySaid } from "./keys/ownKeys";
import { askedByOf } from "./tabChats";
import { taskKeySaid } from "./taskKeys";
import { todoDeleteId, todoOpenId, todoReopenId, todoView } from "./todos";
import { onAMac } from "./tabKeys";
import type { RegionId, Toggled } from "./regions";
import {
  RIGHT_SIDEBAR_VIEWS,
  VIEWS,
  type OwnViewId,
  type PanelViewId,
  type ViewId,
  type ViewPlace,
} from "./sideViews";
import { RESTORING_HAS_NO_CLOSE } from "./restoringChats";
import { SIDE_KEYS_SAID } from "./sideKeys";
import { SETTINGS_GROUPS } from "./settings/catalogue";
import { everySetting, keyOf } from "./settings/search";
import { inAFile, type Level } from "./settings/groups";

/** The Workspace level's Skills group (#2767), behind the Skill studio's flag. */
const WORKSPACE_SKILLS = "workspace.skills";
const PROJECT_SKILLS = "project.skills";
import { profilePage } from "./settings/profileAddress";
import { SETTINGS_GROUP_ROW, type SettingsLink } from "./settings/links";
import { showSettingsLink } from "./settings/show";
import {
  changesTitle,
  changesView,
  chatOf,
  chatShownBy,
  contentsOf,
  hasOnePane,
  ONE_JOB_STAYS,
  focusedChat,
  focusedContent,
  harnessCardView,
  panesOf,
  placedOf,
  returnsTo,
  SHORTCUTS_TITLE,
  SHORTCUTS_VIEW,
  AGENT_IDENTITY_TITLE,
  AGENT_IDENTITY_VIEW,
  GITLAB_ACCESS_TITLE,
  GITLAB_ACCESS_VIEW,
  DEVICES_TITLE,
  DEVICES_VIEW,
  workTitle,
  workView,
  type AskedBy,
  type Direction,
  isOneJob,
  ONE_JOB_IN_TAB,
  type Tabs,
  type ViewRef,
  type Tab,
  tabNameOf,
} from "./tabs";
import { renameOf } from "./tabRenaming";
import { canTileAll, isSplit, zoomedOf } from "./tiling";
import { canUndoLayout } from "./layoutUndo";
import { isBrowser } from "./browsers";
import { anyPoolKept, startAddingAPool } from "./pools";
import { isDriven } from "./browserDriving";

/**
 * **Where a refusal is put right, when that is a setting** (#1201, SE-22): the words of the link
 * and the Settings group it opens. "Choose your editor in Settings first." names a setting, and
 * a sentence that names one without a way to it leaves the person to find it.
 */
export type SettingsWay = { label: string; link: SettingsLink };

/** A finished task's Merge… on its row's menu (#1534), by its dispatch's id. */
export const taskMergeId = (id: string) => `task.merge:${id}`;
/** A finished task's Discard branch… on its row's menu (#1534), by its dispatch's id. */
export const taskDiscardId = (id: string) => `task.discard:${id}`;

/** The row that asks the focused workspace's refused reads again (#1244). */
export const READ_AGAIN = "workspace.readagain";

/** What running an action answered: one line to say, or a refusal in the words it came in —
 *  with the Settings group that puts it right, where a setting does. */
export type Ran =
  | { ok: true; said?: string }
  | {
      ok: false;
      refused: string;
      settings?: SettingsWay;
      /** Where to go on from the refusal, as its notice offers it: Approve and start… (#3968). */
      ways?: readonly SaidWay[];
      /** The clones it reports as failed (#4394), carried onto what the window says of it. */
      notCloned?: NotCloned;
    };

/**
 * **The clones a line says failed** (#4394): a repo that lands later takes itself out of the line.
 * `told` is how the line reads with only `rest` of them left, never with none, since a line with
 * none is gone.
 */
export type NotCloned = {
  workspace: string;
  failed: Failed;
  told: (rest: Failed) => Partial<Said>;
};

/** A way on from what an action answered (#3344): "Open git-ci-cd", the filled primary where
 *  `primary`, or "Add a vision". */
export type SaidWay = {
  label: string;
  onPress: () => void;
  primary?: boolean;
  /** The way to the chat it is about: Go to chat, in a Notices centre card's head (#5217). */
  go?: boolean;
};

/**
 * **What the window says about the last action** — the closable notice at the top of the
 * content, and the palette's line while it is up: one state drawn in two places, and kept in
 * the Inbox's Notices under Results (#3344). `settings` is a refusal's way to the setting that
 * puts it right (#1201), drawn as a link beside the words, and either line follows it.
 *
 * `words` is one plain sentence in the app's own words. `title` heads it where the action has
 * one (`actionResult.ts` writes the known ones); `details` is what the core said, behind a
 * Details disclosure, never a line the core wrote for an agent; `ways` are where to go on.
 */
export type Said = {
  from: string;
  refused: boolean;
  words: string;
  settings?: SettingsWay;
  title?: string;
  details?: string;
  ways?: readonly SaidWay[];
  /** A line about work still under way ("Cloning 2 repos…"), which the next line replaces:
   *  said, but not kept under Results, unless it is on a `track`. Its mark says it is running. */
  progress?: boolean;
  /** How far that work has got, drawn as a bar under it: the stage, and its percent (#4079). */
  meter?: { label: string; percent: number };
  /** **The run of lines it is one of** (#3649): a line on a track takes the place of the one
   *  kept before it on that track, in place, so a clone's progress turns into its result in one
   *  notice. A progress line on a track is kept until then. */
  track?: string;
  /** **A line said just before it, in the same breath** (#3649): a workspace's ready notice,
   *  said a moment before its clone's first line. The window draws only the newest line of a
   *  render, so it keeps this one first, where it has not kept it already. */
  after?: Said;
  /** **The one workspace it is about**, where it is about a whole workspace (a workspace made):
   *  its notice hangs from that workspace's chip in the title bar (`noticePlace.ts`, #3648). */
  workspace?: string;
  /** **The chat whose arrival it announces** (#4759), by session: a handoff, or a task that
   *  can't report asks, started in `workspace` in no pane. */
  arrived?: number;
  /** The clones it says failed, where it does (#4394). */
  notCloned?: NotCloned;
};

/** What the window says of a row's answer: nothing for a quiet success. */
export function saidOf(from: string, answer: Ran): Said | undefined {
  if (answer.ok) return answer.said ? { from, refused: false, words: answer.said } : undefined;
  return {
    from,
    refused: true,
    words: answer.refused,
    ...(answer.settings === undefined ? {} : { settings: answer.settings }),
    ...(answer.ways === undefined ? {} : { ways: answer.ways }),
    ...(answer.notCloned === undefined ? {} : { notCloned: answer.notCloned }),
  };
}

/**
 * The key the palette claims, and the key it can hand back.
 *
 * `F2` is the tmux frame's own key and it is claimed on the window, capture-phase, so the
 * pane's terminal never sees it (`Palette.opensIt`). An operator whose harness binds `F2`
 * therefore had no way to send it — no chord, no second press, no setting (charter-app#47).
 *
 * **The way out is the frame's own idiom, not a new one.** tmux answers the same question
 * with `send-prefix`: press the prefix twice and the second one goes through. So the second
 * `F2` closes the palette and delivers `F2` to the chat in front, and the row below is the
 * same thing with a name, so it can be browsed and typed for rather than only known.
 */
export const PASS_THROUGH_KEY = "F2";

/** The row that sends it, looked up by id wherever the keystroke is handled. */
export const PASS_THROUGH_ID = "pane.sendkey";

/** The row that turns screen-reader mode on or off (DS-6, #629). Its id names what it changes,
 *  every terminal's mode, after the colon: it is no row about what is in front
 *  (`aboutWhatIsInFront`), so a verb typed for the chat in front still ranks above it. */
export const SCREEN_READER_ID = "terminals:screen-reader";

/** The row that turns "Quiet now" on or off (#6017). Its id names what it changes, every
 *  notification, after the colon: it is no row about what is in front. */
export const QUIET_NOW_ID = "notifications:quiet-now";

/**
 * What a terminal sends for that key, so the second press delivers exactly what the first
 * one swallowed.
 *
 * `ESC O Q` (SS3 Q) is what xterm.js itself sends for an unmodified `F2` — its
 * `evaluateKeyboardEvent` maps key code 113 with no modifier to `C0.ESC + "OQ"`. Read out of
 * the version this app depends on rather than off a table, because the claim is not "this is
 * F2 in VT100" but "this is what the pane would have sent".
 */
export const PASS_THROUGH_BYTES = "\u001bOQ";

/**
 * The mark a pane puts on itself to say the chat has the keyboard in here.
 *
 * **It is what makes "whose key is this?" answerable at all.** The window claims its keys on
 * the window, capture-phase, which is before the focus has had any say — so the only thing a
 * listener up there can ask about the chat is where the keystroke was DELIVERED. xterm reads
 * from its own textarea, and that textarea is a descendant of the pane holding it, so a
 * keydown inside a marked element is a keydown the operator aimed at a shell
 * (`Palette.theChatKeepsIt`, charter-app#106).
 *
 * An attribute rather than the pane's class, because the class is how the pane is DRAWN and
 * this is what it MEANS: a rule that reads `.pane` is one restyling away from being wrong.
 */
export const CHAT_KEYBOARD = "data-chat-keyboard";

/**
 * The mark that says `F2` renames here (charter-app#254, #5343): on a tab (its Rename) and a
 * chat's row in the list (Rename chat). Not a pane's head: F6 lands the keyboard there, and F2
 * from it is the palette's (#1751).
 *
 * `F2` is the platform's rename key for a focused item — and it is also the palette's, claimed
 * on the window, capture-phase, from anywhere (`Palette.opensIt`). **These are the places the
 * palette stands back**, for the reason `CHAT_KEYBOARD` gives about a pane: the key means
 * something else where it landed. The palette is still `⌘K` from them, and `F2` from anywhere
 * else, a chat's terminal included. An attribute rather than a role, because the role is what
 * the thing IS and this is what the key MEANS on it: a view's tab is a tab too, and has no
 * rename.
 */
export const RENAMES_ON_F2 = "data-renames-on-f2";

/**
 * The **plane root**: the workspace strip's first tab, always drawn (SI-1), and the strip every
 * chat working in no workspace appears on.
 *
 * It began as the strip for chats outside every workspace, drawn only when there were some:
 * the sidebar has always shown those chats rather than dropping them, and a strip that shows
 * one workspace's chats has to have somewhere to put them (charter-app#130). The operator's
 * ruling made it permanent, because the plane root is where a chat that looks after the plane
 * itself — its personas, its settings, its workspaces — works. It is not a workspace: it has
 * no `workspace.md`, no memory and no todos, and a chat started on it is told so
 * (`$CHARTER_PLANE_ROOT_SESSION`).
 *
 * The internal name stays what it was, because it is still exactly what it holds: a chat
 * whose directory is in no workspace. Slashes, because this stands where a workspace name
 * stands and a workspace name is a directory name: no directory can contain one, so it can
 * never collide with a real workspace. It never reaches the operator — `catalogue` gives its
 * rows their own words.
 */
export const OUTSIDE = "outside/every/workspace";

/** What the palette, a menu and a screen reader call it: the glossary's **plane root**. */
export const OUTSIDE_TITLE = "Plane root";

/** The root tab's tooltip — the operator's words, exactly (SI-1). The tab draws only an icon. */
export const ROOT_TIP = "Project — chats here start at the project root";

/** The key that opens a shell tab, as this platform spells it — said on the row, so the palette
 *  is where an operator learns it (`shellKey.ts`). */
export const SHELL_KEY_SAID = shellKeySaid(onAMac());

/** The key that shows the Search view, as this platform spells it — said on *Search in files*'s
 *  row, for the same reason (`searchKey.ts`, #1137). */
export const SEARCH_KEY_SAID = searchKeySaid(onAMac());

/** The key that opens the project switcher, as this platform spells it — said on its row, for
 *  the same reason (`switcherKey.ts`, FR-27). */
export const SWITCHER_KEY_SAID = switcherKeySaid(onAMac());
/** Focus mode's key, as its row says it (`keys/ownKeys.ts`). */
export const FOCUS_KEY_SAID = focusKeySaid(onAMac());
/** The keyboard shortcuts' key, as its row says it. */
export const SHORTCUTS_KEY_SAID = shortcutsKeySaid(onAMac());

/** What a row does, as a value the window can carry out. */
export type Does =
  /** `ownTab`: from the strip's `+` list (#5292), a tab of its own even where a pane is empty. */
  | { verb: "chat.new"; ownTab?: true }
  /** The strip's `+` (#4758; spec story 13): a new tab holding one empty pane. */
  | { verb: "tab.new" }
  /** Opens a plain shell (SI-5) by the one rule (#5289): the operator's own `$SHELL`, no
   *  harness, no profile — in `workspace`'s directory and filed under it, or where a new chat
   *  would start when it names none. Nothing asks first: a shell starts no harness, so ADR 0022's picker has
   *  nothing to ask about. */
  | { verb: "newShell"; workspace?: string; ownTab?: true }
  /** Starts a browser in the session host and opens it in a view tab (#2012). The person's
   *  own act: nothing asks first, and Stop all refuses it. */
  | { verb: "newBrowser" }
  /** Opens the picker for a chat that starts in `path`, by the one rule (#5289): the plane
   *  root's own row (SI-1), and a clone's "New chat in <repo>", which leaves the explorer's pick
   *  as it was (making the clone the spot for every chat after is `pickClone`'s). It starts
   *  nothing by itself; the picker is the only path ADR 0022 admits. */
  | { verb: "newChatIn"; path: string }
  /** **Start a chat on this** (W15, #739): opens the picker for a chat on work item `item` of
   *  `workspace`, which starts on a branch named after the issue and linked to it
   *  (`start_chat_on_item`). It starts nothing by itself: the picker is the only path ADR 0022
   *  admits. The Work view's open issue rows offer it. */
  | { verb: "startChatOnItem"; workspace: string; item: string }
  | { verb: "split"; direction: Direction }
  /** Brings tab `tab` forward and splits its pane (#5318), from the menu of a view's tab. */
  | { verb: "splitTab"; tab: number; direction: Direction }
  /** Hands a key the palette claimed to the chat in front, rather than swallowing it. */
  | { verb: "sendKey"; key: string }
  /** **A close never ends a chat** (#4756): Close pane clears the focused pane, Close tab closes
   *  a layout, and their chats go on in the sidebar. Ending is End…, the chat's own row. */
  | { verb: "closePane" }
  | { verb: "closeTab"; tab: number }
  /** Close other tabs (#4762): `closes` is the tabs it closes, every other tab on the strip of
   *  `tab` but the pinned ones. */
  | { verb: "closeOtherTabs"; tab: number; closes: readonly number[] }
  | { verb: "selectTab"; tab: number }
  /** Opens Rename chat (charter-app#254, #4753, #5343): the dialog that renames a chat
   *  everywhere it is named, by the chat's number. */
  | { verb: "renameChat"; session: number }
  /** Opens a tab's Rename (#5343), which says what it renames: a tab with one chat renames the
   *  chat unless only the tab is named, and a split names the tab only (`tabRenaming`). */
  | { verb: "renameTab"; tab: number; split: boolean }
  /** Asks which work item a chat works on, and links it (V60, ADR 0088). */
  | { verb: "linkWorkItem"; session: number }
  /** Ends a chat's work link. */
  | { verb: "unlinkWorkItem"; session: number }
  /** Asks, then starts a chat again on the project's instructions as they are now (NO-3): the
   *  same chat, in a new run with no conversation resumed. */
  | { verb: "startFresh"; session: number }
  /** Restarts a chat on its conversation (#1462): by its number, with a tab or without. */
  | { verb: "restartChat"; session: number }
  /** Asks, then restarts a chat without the sandbox on a yes (#7612). */
  | { verb: "restartWithoutSandbox"; session: number }
  /** Asks, then restarts in the sandbox a chat that runs without it (#7612). */
  | { verb: "restartInSandbox"; session: number }
  /** Whether a chat the person runs without the sandbox passes it on to its own persona's tasks
   *  (#7612 part 2): `run` asks first, keep is one press. */
  | { verb: "passOn"; session: number; run: boolean; persona: string }
  /** Hibernates a chat by hand (SC-4a, #7630): its program ends at a turn boundary and its
   *  conversation is kept. Its Resume is Restart chat's. */
  | { verb: "hibernateChat"; session: number }
  /** Moves a chat to pool `to`'s runner, or here for `null` (#2048): prepared now, it moves at
   *  the chat's next pause. */
  | { verb: "moveChat"; session: number; to: string | null }
  /** Opens the dialog that asks a persona for something from a chat. It starts nothing by
   *  itself: the dialog's answer does, through `ask_persona_chat`. */
  | { verb: "askPersona"; session: number; persona: string }
  /** Opens **Use skill…** for a chat (#2775): its skills, to type one into it unsent. It types
   *  nothing by itself: the pick does, through `use_skill`. */
  | { verb: "useSkill"; session: number }
  /** Opens **Links in this pane…** on chat or shell `session`'s pane (#6332): the links on its
   *  screen, to pick from. Opens nothing where no pane draws it. */
  | { verb: "listLinks"; session: number }
  /** Shows the chat's skills in the sidebar's Skills view (S8, #5204). */
  | { verb: "showChatSkills"; session: number }
  /** Opens the skill the Skill studio started the chat for (#5185, #5204). */
  | { verb: "openStudioChat"; session: number }
  /** **End…, a chat's own row** (#4753): asks first (`EndingChat`), then ends the chat's
   *  program and takes it off the board, wherever it is drawn. Never a task's: a task ends by
   *  Stop and get its report or Close now. */
  | { verb: "endChat"; session: number }
  /** Pins or unpins a chat, a workspace or a project (ADR 0039).
   *
   *  Three verbs and not one, because they are three stores: a project's pin and a
   *  workspace's go in the machine store and a chat's goes in the plane's own app record
   *  (ADR 0040). A design that treated "pin" as one thing would discover that in review. */
  | { verb: "pinTab"; tab: number; pinned: boolean }
  /** Tile all (#4765): evens `tab`'s own panes into a grid, with Undo. */
  | { verb: "tileAll"; tab: number }
  /**
   * **Move to new window** (`to` null) or **Move to window ▸** (`to` a window of the project,
   * `0` its project window) (#4768): tab `tab`, or its focused pane where `pane`, goes to that
   * window as its front tab. The core moves it, and each window draws its share.
   */
  | { verb: "moveToWindow"; tab: number; pane: boolean; to: number | null }
  /** Move… (#4764): picks a chat or a tab up for placement mode, the keyboard's drag. */
  | { verb: "moveTo"; source: MovedFrom }
  /** Focus this pane in a split (#4765): zooms the focused pane, or brings the split back. */
  | { verb: "zoomPane" }
  /** Undo (#4763, #4765): the window's last layout change put back, once. */
  | { verb: "undoLayout" }
  | { verb: "pinWorkspace"; workspace: string; pinned: boolean }
  /** One place earlier (−1) or later (1) among the project's pins (#3128). */
  | { verb: "moveWorkspacePin"; workspace: string; by: -1 | 1 }
  | { verb: "pinProject"; plane: string; pinned: boolean }
  | { verb: "focusWorkspace"; workspace: string }
  /** Asks for a new workspace. It creates nothing by itself: the name, and the validation the
   *  CLI applies to it, are the dialog's and the core's (`workspace_create`). */
  | { verb: "createWorkspace" }
  /** Asks to delete one workspace and everything in it.
   *
   *  **It deletes nothing by itself, and it carries no `force`.** The core's guard
   *  (`wscmd::work_at_risk`) is what decides, in `workspace_remove`; the dialog shows what is
   *  at risk, the first press is refused when work would be discarded, and forcing is a
   *  second press on a sentence the operator has read. A `force` here would be a row that
   *  discards work with nobody warned — the same objection `worktree.discard` records. */
  | { verb: "removeWorkspace"; workspace: string }
  /** A needs-you item's Go (and the palette's row for one): a chat whose task failed goes to
   *  that task, and the failure is looked at as it is shown. */
  | { verb: "showChat"; session: number }
  /** **Shows chat `session`**, in its tab or the workspace it is in, and nothing more: a pane's
   *  `chat 641` link (#6217). Never a needs-you item's Go, so a failure the chat is flagged for
   *  is neither gone to nor taken as looked at. */
  | { verb: "focusChat"; session: number }
  /** **Reopen** on a closed chat's card (#6214): finished task `id`'s conversation started
   *  again as an ordinary chat, as Reopen on its finished row does (#1485). */
  | { verb: "reopenTask"; id: string }
  /** **Reopen** on a closed chat's card drawn from its chat's record (#6485): that chat, by its
   *  ULID `chat`, never its number, which another closed chat's record may answer to (#7123). */
  | { verb: "reopenClosedChat"; chat: string }
  /** ⌘⇧H (#4757): the focused pane goes back to the chat it showed before. Nothing ends. */
  | { verb: "paneBack" }
  /** Gives a task a tab of its own (#1489). Nothing ends, and nothing is asked. */
  | { verb: "ownTab"; session: number }
  /** Opens a task beside the session that asked for it, split from that chat's pane (#1489). */
  | { verb: "beside"; session: number }
  /** Sends a task back out of its own tab or its pane (#1489): the minimise. **It ends
   *  nothing**, so it is never asked about, and it is not a close. */
  | { verb: "sendBack"; session: number }
  /** Opens the menu of the tasks chat `session` asked for (#5058, ruled on #4699), under the
   *  focused pane. It shows nothing by itself: a row of that menu does, in that pane. */
  | { verb: "showChatTasks"; session: number }
  /** Opens the Brief panel of a task (#1494): the brief it was sent, read back from its
   *  dispatch record. It reads, and changes nothing. */
  | { verb: "showBrief"; session: number }
  /** Opens the form that answers the question task `session` put to its asking chat (#1496,
   *  #1551). It sends nothing by itself: the person's Send in the form does. */
  | { verb: "answerQuestion"; session: number }
  /** Drops a chat's request for the operator until it asks again (charter-app#248). The chat
   *  itself is untouched; the core holds the ignore, so the window's queue is told, not kept. */
  | { verb: "ignoreNeedsYou"; session: number }
  /** Cancels a chat's smart close (ADR 0064): nothing is sent to it and nothing is closed — the
   *  chat stays open and running, and a record it writes afterwards closes nothing. */
  | { verb: "cancelSmartClose"; session: number }
  /** Takes a chat off the needs-you list where its Smart close stopped without a record
   *  (SI-8f). Nothing is asked of the core: the list's entry is the window's own. */
  | { verb: "dismissStopped"; session: number }
  /** Asks to stop a chat, or a chat and every chat `below` it (#1448). **It stops nothing by
   *  itself**: the window asks first, and the core's `stop_chat` is what ends anything. Only a
   *  person's press reaches it: no chat has a way to this verb. */
  | { verb: "stopChat"; session: number; below: boolean }
  /** Asks to stop every task at work below a session, and keep the session (#1498, V100-53).
   *  **It stops nothing by itself**: the window asks once, naming how many, and the core's
   *  `stop_all_tasks` is what ends anything, each task the way Stop and get its report does. */
  | { verb: "stopAllTasks"; session: number }
  /** Ends a task one of the two ways a person ends one (#1488, V100-5): `report` is Stop and
   *  get its report, `now` is Close now. **It ends nothing by itself**: the window asks the
   *  core what ending it would do, asks the person where the task is mid-turn or has tasks at
   *  work below it, and the core's `end_task` is what ends anything. Only a person's press
   *  reaches it: no chat has a way to this verb. */
  | { verb: "endTask"; session: number; way: TaskEndWay }
  /** Opens a view in a tab of its own, or brings forward the tab already showing it.
   *
   *  **One verb for charter's views and an extension's** — the persona view is
   *  `{ from: null, view: "persona", key }` and persona statistics is the extension's id and
   *  its view's. It reads and changes nothing by itself: what an extension's view shows is
   *  asked of its program when the tab draws it, through the core's gate. A persona's row is
   *  here rather than only a click on the panel because a menu is a third reader of this list
   *  (`Menus.tsx`) and the persona rows had nothing in it to read (charter-app#174). */
  | { verb: "openView"; view: ViewRef; title: string }
  /** **Open beside** (#4769): an extension's view in a split beside the focused pane, or the
   *  pane showing it brought forward. Refused before anything moves where a side would fall
   *  under the minimum pane size, with Open in a tab offered instead. */
  | { verb: "openViewBeside"; view: ViewRef; title: string }
  /** Resumes a session from its record (SI-8d): a NEW chat in the record's place, on its
   *  harness, given its conversation where it can be, and told the record in its briefing. It
   *  starts a chat, so it answers a `Ran` — the core can refuse. */
  | { verb: "resumeSession"; path: string }
  /** Opens a memory's tab (SI-9b, ADR 0065): in the strip's preview tab, replacing what it
   *  previewed — or, `keep`, as a tab of its own that nothing replaces (a double-click). */
  | { verb: "openMemory"; ref: MemoryRef; title: string; keep: boolean }
  /** Opens a memory's tab, kept, in edit mode: starting an edit keeps a preview (ADR 0065 Q1). */
  | { verb: "editMemory"; ref: MemoryRef; title: string }
  /** The window's Delete for a memory: it moves to its store's `archive/`, its tab closes, and
   *  an Undo is offered for a few seconds (ADR 0065 Q8). Nothing asks first, because nothing
   *  is lost: Undo, or `unarchive` on the command line, puts it back. */
  | { verb: "archiveMemory"; ref: MemoryRef; title: string }
  /** Moves a memory whole to the store `to` (KN-3, #1190): the tab's own Move, from a row's
   *  menu or the palette, with the same Undo. Nothing asks first, as the tab's Move does not:
   *  the row says who reads the store it goes to, and Undo moves it back. */
  | { verb: "moveMemory"; ref: MemoryRef; title: string; to: MemoryScope }
  /** Opens a new memory's tab in edit mode, for the store `scope` (ADR 0065 Q9). Nothing is
   *  written until it is saved. */
  | { verb: "newMemory"; scope: MemoryScope }
  /** Keeps a preview tab (SI-9b): the next single click previews in a tab of its own. */
  | { verb: "keepTab"; tab: number }
  /** Runs an extension's action on nothing in particular — a palette command's (charter-app#341).
   *
   *  **It runs nothing by itself when the action asks first**: the window asks, and the core
   *  refuses an action that asks first without the operator's yes, so a surface that forgot
   *  is a refusal rather than a delete. `name` is the extension's, for the question's words. */
  | { verb: "runAction"; extension: string; action: RowAction; name: string }
  /** Asks which of the plane's vaults to open (charter-app#235). It opens nothing by itself:
   *  what the picker's row runs is that vault's own `vault.open:<name>`. */
  | { verb: "pickVault" }
  /** Asks for a new vault's name and provider. It makes nothing by itself: what may be called
   *  what is `charter vault add`'s to say, through `vault_create`. */
  | { verb: "createVault" }
  /** Asks to delete one vault (SI-3). It deletes nothing by itself: the dialog lists what the
   *  vault holds and takes the vault's name typed back before `vault_remove` runs. */
  | { verb: "removeVault"; vault: string }
  /** Asks for a new persona's name, role and routing line. It makes nothing by itself: what a
   *  persona may be called and what it needs is `charter persona create`'s to say, through
   *  `persona_create`. */
  | { verb: "createPersona" }
  /** Opens a persona's `persona.md` in whatever the system opens a `.md` file with. charter
   *  has no editor of its own for one, and the core finds the file from the name. */
  | { verb: "editPersona"; persona: string }
  /** Asks which profile one persona's chats start on (#1445). It writes nothing by itself: the
   *  dialog lists the project's profiles, and `persona_set_profile` refuses any other. */
  | { verb: "setPersonaProfile"; persona: string }
  /** Asks to delete one persona. It deletes nothing by itself: the dialog says what goes, and
   *  `persona_remove` refuses one another persona still extends or uses. */
  | { verb: "removePersona"; persona: string }
  /** Closes one of the focused workspace's todos as done: the journal records it first. */
  | { verb: "closeTodo"; workspace: string; slug: string }
  /** Pins a chat's browser, so it outlives its chat, or unpins it (#2022). */
  | { verb: "pinBrowser"; program: string; session: number; pinned: boolean }
  /** Hands a browser no chat uses to an open chat, whose browser tools use it from then (#2022). */
  | { verb: "handBrowser"; program: string; session: number }
  /** Stops a pinned browser whose chat has closed (#2022): it ends, and what it held. */
  | { verb: "stopBrowser"; program: string }
  /** Opens the browser timeline of the chat whose id is `chat`, called `name`, in a tab of its
   *  own (#2017): what its agent did in its browsers, with the screenshots it took. It changes
   *  nothing. */
  | { verb: "openBrowserTimeline"; chat: string; name: string }
  /** Drops one of the focused workspace's todos with nothing journalled. */
  | { verb: "forgetTodo"; workspace: string; slug: string }
  /** Opens one of the focused workspace's done todos again, as it was (ADR 0106, R131). */
  | { verb: "reopenTodo"; workspace: string; slug: string }
  /** Deletes one of the focused workspace's done todos, with nothing journalled (ADR 0106). */
  | { verb: "forgetDoneTodo"; workspace: string; slug: string }
  /** **Names the worktree it acts on**, and never "whichever one is in front".
   *
   *  It used to carry only `force`, which made `worktree.remove` a row about the chat in
   *  front and left the explorer's own rows with nothing to offer (charter-app#174). The
   *  front chat's row still exists and still says "this chat's" — it now simply spells out
   *  the piece it means, the same way `tab.close:<id>` spells out its tab. */
  | { verb: "removeWorktree"; cut: Cut; force: boolean }
  | { verb: "mergeWorktree"; cut: Cut }
  /** **Push N commits** (M2, R-300): the folder's own branch to its remote, as `purlis worktree
   *  push` does, after purlis's scan of what it would publish. **It never commits**: what the
   *  folder holds uncommitted stays so (`repo_folder_push`). */
  | { verb: "pushCommits"; cut: Cut }
  /** **Pull N commits** (M2, R-300): the repo's clone brought up to the remote branch it
   *  follows, as `purlis worktree update` standing in it does, never over uncommitted changes
   *  (`repo_clone_pull`). */
  | { verb: "pullCommits"; workspace: string; repo: string }
  /** **Wire again** (M2, R-300): the project's layer written into the folder again, as a cut
   *  writes it (`repo_folder_wire_again`). */
  | { verb: "wireAgain"; cut: Cut }
  /** **See check** (M2, R-300): the request's checks, on its forge, in the person's browser.
   *  The page is the core's (`repo_check_page`), built from the forge the plane declares. */
  | { verb: "openCheck"; workspace: string; repo: string; request: number }
  /** **Merge when checks pass** (M2, R-300): the forge asked to merge the branch's open request
   *  once its checks pass, at the head it has now. Refused for a change's branch (R-611). */
  | { verb: "mergeWhenChecksPass"; workspace: string; repo: string; branch: string; seen: string }
  /** **Land the change…** (M2, R-611): in Merge's place on a branch of a cross-repo change,
   *  that change's own landing in order, asked first (`change_land_question`, then
   *  `change_land`). It lands nothing by itself. */
  | { verb: "landChange"; workspace: string; repo: string; branch: string }
  /** Records the piece `done` in its log, as `charter worktree done` run inside it would
   *  (charter#368). Not destructive: the tree and the branch are left as they are. */
  | { verb: "declareWorktreeDone"; cut: Cut }
  /** Focuses the explorer on one branch, which turns it into that branch's cockpit (FM-5): its
   *  state, its chats and its files. It changes nothing on disk. */
  | { verb: "focusBranch"; cut: Cut }
  | { verb: "focusRepo"; repo: string }
  /** Makes a clone the spot the next chat starts in — the explorer's pick, one level up from a
   *  piece (charter-app#174). It starts nothing: the picker still asks, and the core still
   *  decides whether that directory can be started in. The path is the one the core spelled. */
  | { verb: "pickClone"; repo: string; path: string }
  /** Opens the dialog that cuts a new branch in that clone (GL-1, ADR 0072 §4). The dialog
   *  names the branch; the core cuts it, and nothing is started. */
  | { verb: "newBranch"; repo: string }
  /** Clones repos the workspace names and this machine has not cloned, one after another,
   *  through the clone path Settings › Repos uses (`clone_repo`, #1215). Where each lands is
   *  the core's answer; credentials are git's and the forge's, never asked for here. */
  | { verb: "cloneMissing"; workspace: string; repos: string[] }
  /** Asks whether to take a repo the workspace names, and this machine has not cloned, out of
   *  the workspace (#1228). It writes nothing by itself: the question's yes calls
   *  `drop_repo_membership`, which drops only the repo's row in `workspace.json`. */
  | { verb: "askDropMembership"; workspace: string; repo: string }
  | { verb: "forgetFailedClone"; workspace: string; repo: string }
  /** Shows the opener, so another project can be opened into this window beside the ones it
   *  already holds. It opens nothing by itself — the trust gate is the opener's (ADR 0035). */
  | { verb: "openProject" }
  /** Shows the dialog that makes a NEW project — a plane charter scaffolds.
   *
   *  It scaffolds nothing by itself, for `openProject`'s reason one step further on: what is
   *  written is `scaffold::init`'s and the open that follows is `Planes::open_if_approved`'s.
   *  **A plane charter has just created is still opened through the gate** (ADR 0035), so the
   *  first open of it raises the same trust dialog any other project's would. */
  | { verb: "createProject" }
  /** Shows what has contributed what to this window: charter's own themes, and every
   *  extension this machine has, with what each is contributing right now (ADR 0041).
   *  It puts nothing in force by itself — an extension contributes only once it is approved,
   *  and the approval is the dialog's. */
  | { verb: "showExtensions" }
  /** Focus mode on or off (#2921, N32): the window's, which hides its rail, bars and panels. */
  | { verb: "toggleFocusMode" }
  /** Shows a view of a side and gives it the keyboard (#1673): what its key does. */
  | { verb: "showSideView"; view: ViewId }
  /** Opens the editor of a workspace's vision (#3344): what `workspace.md` opened from the
   *  workspace's own files links to (#5375). */
  | { verb: "editVision"; workspace: string }
  /** **A write on the person's own workspace files** (#5376, ADR 0081 amended 2026-11-05),
   *  each asked first: the name of a new file or folder, a rename's new name, a delete's one
   *  confirmation, or the system's file picker. Only ever on a row of the person's own (never
   *  a repo's, a branch's or one purlis keeps), and refused there too by the core. */
  | WorkspaceWrite
  /** Puts a region away or brings it back, as its status-line toggle and ⌘B do. */
  | { verb: "toggleRegion"; region: Toggled }
  /** Moves the keyboard to the next region drawn, or with `back` the one before, as F6 and
   *  Shift+F6 do (#1751, P-13). */
  | { verb: "focusRegion"; back: boolean }
  /** Turns xterm's screen-reader mode on or off in every chat's terminal (DS-6, #629): the
   *  window's own preference, kept in the layout file (`screenReader.ts`). Nothing else. */
  | { verb: "screenReader"; on: boolean }
  /** Turns "Quiet now" on or off (#6017, ADR 0121 decision 13): notifications wait while it is
   *  on, and the ✋ still counts. Held by the core for the app's run (`quiet.ts`). */
  | { verb: "quietNow"; on: boolean }
  /** Moves a view to its side's other place (#1740, P-3): its half of the Panel, or its
   *  sidebar. Never across sides: the layout model refuses any other move. */
  | { verb: "moveView"; view: ViewId; to: ViewPlace }
  /** Puts the app's own `charter` on a terminal's `PATH` — VS Code's "Install 'code' command
   *  in PATH". Only ever on this row: nothing links a command anywhere behind the operator's
   *  back (spec decision 21, `purlis_core::clipath`). A refusal comes back as the core's
   *  sentence: somebody else's `charter` already there, a cancelled password prompt, or a
   *  platform where the installer already did it. */
  | { verb: "installCli" }
  /** Brings a project this window already holds to the front. Nothing is opened, nothing is
   *  closed, and the project that was in front keeps every chat it had running. */
  | { verb: "selectProject"; plane: string }
  /** Opens the project switcher (FR-27): the palette, listing only the projects this window
   *  holds, the last one the operator was in first. It switches nothing by itself; a row in it
   *  is a `selectProject`. */
  | { verb: "switchProject" }
  /** Lets go of one project, which ends its chats and takes its tab out. Nothing of the
   *  project on disk goes. */
  | { verb: "closeProject"; plane: string }
  /** Moves a project into another OS window — a new one when `to` is null, the main window
   *  when it is `"main"` (charter#126). Nothing is closed and nothing is started: its chats go
   *  on running, and the window it arrives in draws them. */
  | { verb: "moveProject"; plane: string; to: string | null }
  /** Opens Settings at that project's Project level (SE-19; charter-app#252) — bringing the project to the
   *  front first when it is not. It writes nothing by itself: a save is the tab's, through the
   *  core's own checks. */
  | { verb: "openSettings"; plane: string }
  /** Opens that project's Saving tab (charter-app#294) — bringing the project to the front
   *  first when it is not. It saves nothing by itself: the save is the tab's button. */
  | { verb: "openSaving"; plane: string }
  | { verb: "openPoolSetup"; plane: string }
  /** Opens Settings at that workspace's level (SE-20; charter-app#280), on that workspace's
   *  strip. It writes nothing by itself: a write is the tab's, through the core's own checks. */
  | { verb: "openWorkspaceSettings"; workspace: string }
  /** Asks whether to make that workspace LIVE or LOCAL (charter-app#301): a confirmation that
   *  says what it publishes and where. Nothing changes until it is answered. */
  | { verb: "switchLive"; workspace: string }
  /** Asks for a workspace's new name. It renames nothing by itself: the name, the refusals and
   *  the move are the core's (`workspace_rename`, `wscmd::rename`), as they are for
   *  `charter workspace rename` (charter#367). */
  | { verb: "renameWorkspace"; workspace: string }
  /** Shows Settings over the window (SE-16) at the focused level (SE-23): the focused
   *  workspace's, else the project in front's, else You. It writes nothing by itself: a value
   *  is changed in Settings. */
  | { verb: "showSettingsAtFocus" }
  /** Shows Settings at the You level (SE-23): this machine's settings, whatever is focused, so
   *  they stay one palette row away while a project is in front (V89c). */
  | { verb: "openYourSettings" }
  | { verb: "addDockerPool" }
  | { verb: "addClusterPool" }
  /** Opens Settings at one group (#1201): a row per group, by the group's address. A You group
   *  carries the project in front when there is one, and none when the window has no project;
   *  a Project group carries its project, and a Workspace group its project and workspace. */
  | {
      verb: "openSettingsGroup";
      group: string;
      plane?: string;
      workspace?: string;
      /** The setting of the group whose field the link lands on (#2920). */
      setting?: string;
    }
  | { verb: "readAgain" }
  | { verb: "taskBranch"; id: string; act: "merge" | "discard" }
  /** Opens a new chat for one curation action on one subject, with the action's prompt typed
   *  into it and never sent (ADR 0061). It carries the action's id and nothing of its text: the
   *  core resolves the subject again (`curate`), so what is typed is the core's prompt now.
   *  `label` is only what a refusal's Approve and start… names it by (#3968). */
  | { verb: "curate"; subject: string; action: string; label: string }
  | { verb: "quit" }
  /** Puts a branch file's or folder's path on the clipboard (FM-10): relative to the branch's
   *  folder, or `absolute`. The core places the path and copies it, so the absolute path is
   *  never one the window joined. It changes nothing on disk. */
  | { verb: "copyPath"; at: BranchPath; absolute: boolean }
  /** Shows a branch file or folder in the operating system's file manager (FM-10). The core
   *  places it, inside the branch and through no link, and reveals it. */
  | { verb: "revealPath"; at: BranchPath }
  /** Saves one file or folder at the top of a LIVE workspace's own folder with the project
   *  (#5377): one line in the workspace's LIVE allowlist, so the next save shares it. Only this
   *  press adds one, since a script may hold a token. */
  | { verb: "saveWithTheProject"; at: BranchPath }
  /** Opens Pin to workspace for an `.html` file (#5953, ADR 0122): the dialog that pins it to
   *  the workspace for everyone in the project. It pins nothing by itself. */
  | { verb: "pinToWorkspace"; at: BranchPath }
  /** Opens a branch file in the operator's editor at `line` (RC-20). */
  | { verb: "openInEditor"; at: BranchPath; line: number }
  /** Opens a shell tab whose working directory is a folder of a branch (FM-10). The core
   *  resolves the folder; the shell starts no harness, so nothing asks first. */
  | { verb: "shellInFolder"; at: BranchPath }
  /** Opens the picker of this project's chats for a branch file or folder (FM-9, #1151): the
   *  one picked has a reference to it typed in, and never sent. It types nothing by itself:
   *  the pick does, through the core, which places the path as it does for a drop. */
  | { verb: "addToChat"; rows: readonly FileRef[] }
  /** Starts a chat on the branch, in its folder, with a reference to this file or folder typed
   *  as its first prompt and never sent (FM-9). The core places the path and renders it in the
   *  harness's syntax; on a harness it cannot type into, the reference is copied instead. */
  | { verb: "startChatHere"; at: BranchPath }
  /** A row that cannot run. It still carries a `Does`, so "what it would do" and "whether it
   *  can" stay separate questions — and `perform` refuses it rather than guessing. */
  | { verb: "nothing" };

/** One thing the window can do, and everything a surface needs to offer it. */
export type Offer = {
  /**
   * Charter's own name for the action.
   *
   * **A colon separates the verb from a name it is about**, and that is structural rather
   * than decorative: `matches` filters on the part BEFORE the colon, so typing `7` does not
   * list every tab whose number happens to contain a seven while typing `select` still
   * lists them all. `frame/tabmenu.py` spells the same distinction for the same reason — a
   * name reaches the list without becoming part of charter's vocabulary.
   */
  id: string;
  /** What the operator reads, on the row and on the button. One source for both. */
  title: string;
  available: boolean;
  /** Non-empty exactly when `available` is false. */
  reason: string;
  does: Does;
  /**
   * The NAME this row's title carries, when it carries one — a tab's name, a workspace's, a
   * chat's — as the exact substring of `title` it appears as.
   *
   * It is a field rather than something read back out of the title, because what is a name
   * and what is charter's own word is not recoverable from the finished sentence: `Switch to
   * tab release.3` and `Remove steward 1's branch folder` both contain `re`. `narrow`
   * uses it to put a row the operator's words FOUND ahead of a row that merely has those
   * letters in somebody's name — which at fifty chats is the whole difference (charter-app#48).
   */
  name?: string;
  /**
   * Other words that find this row, never drawn (#5688): what a person may call it that its
   * title does not say, such as "telemetry" for Your settings: Reports. Found as the title's
   * own words are, never as a name.
   */
  also?: readonly string[];
  /**
   * **Listed only once words are typed** (#2920): a row among a hundred alike, every setting's,
   * which a person finds by what they want to change. With nothing typed the palette lists what
   * the window does, and these would bury it.
   */
  whenTyped?: true;
  /**
   * **The chat this row goes to, by its current number** (#6213): on the rows that bring a chat
   * on screen (Switch to tab, Show task), so typing `641` or `#641` finds chat 641 there, ahead
   * of any row whose title merely holds those digits ({@link narrow}). Never drawn: the tab's
   * hover and the pane's head say it (#6212).
   */
  chat?: number;
  /**
   * What this row does that its title cannot fit, for a row whose consequence is worth a
   * second sentence. Drawn beside the row in the palette, and as the tooltip of a button that
   * is only a glyph.
   *
   * It is not a `reason`: a reason is why a row CANNOT run, and is non-empty exactly when
   * `available` is false. A note is about a row that can.
   */
  note?: string;
  /** Words the row itself says under its label, in a menu (#616). */
  says?: string;
  /**
   * For a row about one chat whose words differ while that chat is mid-turn: the chat, and
   * what the row reads then. **The surface that draws the row reads the chat's state as it
   * draws** ({@link titleOf}), so the catalogue is not built again each time a chat moves,
   * which would redraw the whole window for one chat's turn.
   */
  midTurn?: { session: number; title: string };
  /**
   * For a row about one chat whose note differs while that chat reports no state: the chat, and
   * what the note reads then. Read as the row is drawn ({@link noteOf}), as `midTurn` is.
   */
  noState?: { session: number; note: string };
  /**
   * The group a submenu draws this row under, for a row that is in one: a curation action's
   * declaring persona, or [`LEFT_OUT`] for an action the core left out. None for charter's own
   * — they come first, ungrouped. The palette ignores it: its rows name their group in the
   * title already.
   */
  group?: string;
  /**
   * **A row of a menu that the palette leaves out** (#1468): one of a set made per tab, where
   * the palette lists only the in-front tab's. Twenty tabs and eight personas made 160 rows
   * all titled alike ("Ask devops…"); the palette lists the eight of the chat in front, and
   * each tab's menu keeps its own ({@link inPalette}).
   */
  menuOnly?: true;
  /**
   * **The window's key for this row works here now** (#6488): set on a pane's *Links in this
   * pane…* row while that pane is the focused one of the tab in front, the only terminal
   * ⇧⌘L reaches. A menu draws the key on this row alone (`menuModel.ts`).
   */
  keyHere?: true;
  /**
   * **A row about the chat in front, though its id names it** (#4851): the palette ranks it
   * with the rows that name nothing ({@link aboutWhatIsInFront}). A chat's Branch rows used to
   * be `worktree.merge` and `worktree.remove`, about the chat in front alone, and at fifty
   * pieces `remove` must still find this chat's folder before fifty others (charter-app#174).
   */
  inFront?: true;
  /**
   * **What ⌥Enter on the row does instead** (#4769): a row that opens an extension's view opens
   * it beside the focused pane. Only such a row has one; ⌥Enter on any other row runs it.
   */
  beside?: Does;
  /**
   * **A row of the strip's `+` list** (#5292; spec #5288 story 79): what starts goes first, then
   * the views, each in the catalogue's order, and the list draws `said` where the row's title
   * is not what the list should say ("New tab" is the list's "Empty tab"). Marked where the row
   * is built, so a new view joins the list with no menu of its own (`newTabList.ts`). Each opens
   * in a tab of its own there ({@link Does}'s `ownTab`).
   */
  plus?: { group: "start" | "view"; said?: string };
};

/** The window as it now stands: everything an offer's availability is decided from. */
export type Now = {
  tabs: Tabs;
  /**
   * **Why this purlis opens the project read-only** (#826, FR-24): the core's one sentence,
   * which the project's tab says once. Every row that writes a committed project file is
   * listed unavailable with it as the reason ({@link readOnlyOffers}). None for a project
   * this purlis may write.
   */
  readOnly?: string;
  /** The plane's workspaces, in the order the sidebar lists them. */
  workspaces: readonly string[];
  /** The ones that are LIVE (charter-app#301): published with the plane. */
  live?: readonly string[];
  /** The workspace the panels are showing. */
  focused?: string;
  /**
   * **The branch folder each chat works in**, by its number, where it works in one purlis cut
   * (#4851): what its Branch rows on its list act on. None for a chat working anywhere else, and
   * none not yet asked about, so a chat has no Branch rows until the core has said where it is.
   */
  worktreeOf?: (session: number) => ChatWorktree | undefined;
  /**
   * The focused workspace's worktrees, as the explorer lists them (charter-app#174).
   *
   * **This is the ~100 rows the issue put a number on**, and it is the price of the
   * explorer's rows having a menu at all: two rows per piece, at ADR 0026's ten clones with
   * five pieces each. `menuRows` is what pays it per render, and it stopped scanning for it
   * — see [`catalogued`].
   *
   * Only the FOCUSED workspace's, because that is the only one any surface draws: the
   * explorer, the bottom bar and this list all answer about one workspace, and carrying every
   * workspace's pieces would multiply the number above by the workspace count to serve rows
   * nothing can right-click.
   */
  pieces?: readonly Cut[];
  /**
   * The focused workspace's clones, each with the path the core spelled (`Panels.paths`).
   *
   * Three rows each (charter-app#174, GL-1): a clone had no menu because nothing here was about one,
   * and nothing could be until the core said where a clone is. Ten clones is thirty rows,
   * counted beside the pieces in `actions.test.ts`.
   */
  clones?: readonly Clone[];
  /**
   * The repos the focused workspace names that are not cloned here (`Panels.absent`), one
   * `Clone <repo>` row each, and one row that clones them all (#1215).
   */
  absent?: readonly string[];
  /** Repos whose clone failed here that the workspace does not name, so not among `absent`: a
   *  `Clone <repo>` row each as well, for their Retry, and a row that puts each away (#4395). */
  failedNotNamed?: readonly string[];
  /** Of those, the ones this window is cloning or about to: their rows say so rather than
   *  start a second clone of the same repo. */
  cloning?: readonly string[];
  /** Where the next chat starts, when the explorer has picked somewhere — the path, so a
   *  clone's pick row can say it is already the spot rather than offer it again. */
  startsIn?: string;
  /**
   * The plane's personas, as the right-hand panel lists them.
   *
   * One row each, and they are cheap: a plane has a handful, not a workspace's worth.
   */
  personas?: readonly string[];
  /**
   * The project's harness profiles, by name: one Settings row each, to the profile's own page
   * (#1201, D-1201-4). Absent until the window holds the list, and then no row is drawn.
   */
  profiles?: readonly string[];
  /**
   * Whether screen-reader mode is on (DS-6, #629), from the store a render follows
   * (`useScreenReaderMode`), so the row is built again when it turns. Read from the store
   * where it is not given.
   */
  screenReader?: boolean;
  /** "Quiet now" is on (#6017): its row says it ends it. Left out, `quiet.ts` says. */
  quietNow?: boolean;
  /**
   * The plane's vaults, by name (`vault_list`), one row each: a vault opens its own tab. A
   * vault is the plane's, so these rows are the same whichever workspace is focused.
   */
  vaults?: readonly string[];
  /** Whether the Skill studio's flag is on (#2765): its row is offered only then. */
  skillStudio?: boolean;
  /**
   * The focused workspace's open todos, by slug and title (`Panels.todos`), one close and one
   * forget row each. Only the focused workspace's: the Todos panel is the one surface that
   * draws them, and it is about that workspace.
   */
  todos?: readonly { slug: string; title: string }[];
  /**
   * The focused workspace's done todos (`Panels.done_todos`, ADR 0106), one Reopen and one
   * Delete row each. They stay, struck through, until one or the other.
   */
  doneTodos?: readonly { slug: string; title: string }[];
  /**
   * The project's chats' browsers (#2022): a Pin or Unpin row each, and for a pinned one whose
   * chat has closed, a row to hand it to each chat of `listed`, and Stop. `chat` is what its
   * chat is called, or was called when it closed.
   */
  browsers?: readonly BrowserOffered[];
  /**
   * The views approved extensions offer this window (`extension_views`), one row each. The
   * palette is how a keyboard reaches them; the personas panel's heading is how a pointer does.
   */
  views?: readonly ExtensionView[];
  /**
   * The palette commands approved extensions add (`extension_commands`, charter-app#341), one
   * row each, named `<extension's name>: <title>`.
   */
  commands?: readonly ExtensionCommand[];
  /** The plane's root. Every worktree command needs it, and there may not be one. */
  plane?: string;
  /**
   * Every project this window holds, left to right as the project tabs show them.
   *
   * A window can hold several (ADR 0033), and switching between them is navigation rather
   * than a state change: the project left behind keeps every chat it had running. The rows
   * are here for the same reason the tab rows are — a way to reach a project without a
   * pointer, and at eight projects the palette is faster than the strip.
   */
  projects?: readonly Project[];
  /** Whether this window is a split window — a project tab moved into a window of its own
   *  (charter#126) — and so offers to move its projects back to the main window. */
  split?: boolean;
  /**
   * The ROW whose refusal the operator has not answered yet, by id.
   *
   * It was the refusal's words, and only presence was ever read. Now that a removal names its
   * piece there are as many removals as there are pieces, and the discard row has to appear
   * beside the one that was refused rather than beside all of them — so what the window hands
   * over is which row spoke, and this module matches the ids it wrote itself.
   */
  refused?: string;
  /**
   * Whether a read of the focused workspace stands refused (#1244): the workspace, the forge
   * cache, a repo or a tree purlis could not read. While one does, {@link READ_AGAIN} is a row,
   * on the refusal line's menu and in the palette, so its way out does not hang on the explorer.
   */
  readRefused?: boolean;
  /** The chats asking for you, oldest first. */
  needsYou: readonly number[];
  /**
   * What this operator has pinned (ADR 0039).
   *
   * Lists rather than a flag on each thing, because a pin is not a property of the workspace
   * or the plane — it is the operator's arrangement of them, held somewhere else entirely (ADR
   * 0040), and a copy on the thing would be a second answer. A tab's pin is the tab's own
   * (`Tab.pinned`, #4935), so it is read off {@link Now.tabs}.
   */
  pinned?: {
    readonly workspaces: readonly string[];
    readonly projects: readonly string[];
  };
  /** The chats that can be waiting on you without saying so, by name — a Codex chat stopped
   *  mid-turn for an approval says nothing (charter-app#52). The row for the queue reads it,
   *  so a palette that says "Nothing needs you." is never saying more than charter knows. */
  quiet?: readonly string[];
  /** What a chat is called, for a row that names one. */
  nameOf: (session: number) => string;
  /** The chats that reported back to a chat in the queue, by name (charter-app#259), so its row
   *  says what the operator is being asked to look at. */
  reportsTo?: (session: number) => readonly string[];
  /** What a chat in the queue had its commits refused for (SQ-16), so its row says so. */
  refusedIn?: (session: number) => readonly string[];
  /**
   * What the plane's workspaces, personas and the plane itself are offered to curate
   * (`curation_offers`, ADR 0061) — the core's answer, one row per action and one disabled row
   * per action it left out. Every subject's, because the palette lists them all; the menus
   * pick theirs out by id ([`curateRows`]).
   */
  curations?: Curations;
  /** The chats being smart-closed (ADR 0064): each one's tab offers to cancel it. */
  wrappingUp?: readonly number[];
  /** The chats a launch has still to start (`restoring.rs`): none has a close until it has
   *  started, since there is no program yet to end. */
  restoring?: readonly number[];
  /** The chats ended on purpose that a pane still shows, under the ended band (#5019): the core
   *  has closed them, so they have no rows, and the band's Resume and Clear pane are their ways
   *  out. */
  endedHere?: readonly number[];
  /** **The chat each ended task a pane still shows was asked by** (#5366), by the task: the last
   *  but one of the path its pane last had (#4757). The core lists the task no more, so its
   *  `↳ from` row is had from here, while the chat that asked is listed. */
  endedAskedBy?: ReadonlyMap<number, number>;
  /** The tabs Close other tabs on tab `tab` would close (#4762): every other tab on its strip
   *  but the pinned ones (`tabs.otherTabsToClose`). None where the window does not say. */
  otherTabs?: (tab: number) => readonly number[];
  /**
   * **The project's other windows** (#4768): its project window (`0`) and its tab windows,
   * less this one, which Move to window ▸ lists. None for a project of one window.
   */
  otherWindows?: readonly number[];
  /** The work item each chat works on, by session, as `chat_work_item` answered (ADR 0088). */
  workItems?: Readonly<Record<number, string>>;
  /** Whether a chat can have a work link: it is filed in a workspace. A chat at the project
   *  root, or working outside the project, is offered neither row (ADR 0088 §4). */
  linkable?: (session: number) => boolean;
  /** The files each chat started on that the project has changed since, by session
   *  (`chats_plane_updated`, charter#369): such a chat is offered Start fresh (NO-3). */
  planeUpdated?: Readonly<Record<number, readonly string[]>>;
  /** Whether a chat can be restarted on its conversation: it has a Restart chat row. A shell
   *  has no conversation, and no row. */
  restartable?: (session: number) => boolean;
  /** Which way a restart could switch a chat's sandbox, and what holds it where it is (#7612,
   *  `sandboxSwitch.ts`). Nothing for a chat the core has said nothing of. */
  sandboxSwitch?: (session: number) => SandboxSwitch | undefined;
  /** **What a chat the person runs without the sandbox passes on to its tasks** (#7612 part 2):
   *  the persona its tasks run as, and whether they run without the sandbox now. Nothing for a
   *  chat that is no such chat, or under a policy that keeps every task sandboxed. */
  passOn?: (session: number) => { persona: string; runs: boolean } | undefined;
  /** Whether a chat has a conversation at all, so a Start fresh row (NO-3): not a shell. Unlike
   *  {@link restartable}, true for a chat whose conversation went with its runner (#8486), since
   *  a fresh start needs none. Where not given, {@link restartable} answers. */
  conversational?: (session: number) => boolean;
  /** Whether a chat has a Hibernate row (SC-4a, #7630): not a shell, which has no conversation
   *  to pick up. Whether it may be hibernated now is the core's answer, in words, when pressed. */
  hibernatable?: (session: number) => boolean;
  /** Why a chat's Hibernate row is greyed, in the window's words, where it is (#7877): a chat
   *  that may never be hibernated where it runs, such as a runner's, whose link refuses the act.
   *  Nothing for a chat offered Hibernate, or offered no row. */
  hibernateGreyed?: (session: number) => string | undefined;
  /** Where a chat can move (#2048): each pool it may move to, or `null` for this machine, for a
   *  chat on a pool's runner. Nothing for a chat that does not move. */
  movesTo?: (session: number) => readonly (string | null)[];
  /** Whether a chat could move to a pool if this machine kept one (#4484): a harness chat that
   *  runs here, with no pool to move to. It is offered Pool setup instead. */
  movesOnceAPoolIsSetUp?: (session: number) => boolean;
  /** The other chats of a chat's workspace running where it runs (#3453), by name: they share
   *  its clones, so they move with it, and its Move rows name them. */
  movesWith?: (session: number) => readonly string[];
  /** Whether Move here brings back the repositories a chat cloned on its runner (#3811): the
   *  runner names the clones it holds. */
  clonesComeBack?: (session: number) => boolean;
  /** Why each chat's Smart close stopped without its record (SI-8f), for its needs-you rows. */
  stopped?: Readonly<Record<number, string>>;
  /**
   * What **Ask {persona}…** offers on this project's chats (`ask_persona_offer`): the personas
   * that can be asked, or why none can, where an administrator's policy locks all dispatch.
   * None until the core has answered, and then there are no rows.
   */
  ask?: {
    personas: readonly string[];
    locked: string | null;
    /** The asks policy takes off one chat's tab: a locked pair, from the persona that chat
     *  runs as to the one asked, and policy's sentence saying who locked it. */
    locked_for?: readonly { session: number; persona: string; why: string }[];
  };
  /** Whether a persona can be asked from a chat's tab: not from a shell, which is on no
   *  harness profile to start the persona's chat on. */
  askable?: (session: number) => boolean;
  /** The harness chat `session` runs on, as its card names it, where it has one (HP-19, #5204). */
  cardOf?: (session: number) => HarnessGlance | undefined;
  /** What the Skill studio started chat `session` for, where it did (#5185, #5204). */
  studioOf?: (session: number) => StudioLink | undefined;
  /** Why a chat in the queue needs you when nothing it said itself says so (#1448), as its row
   *  says each. */
  neededFor?: (session: number) => readonly string[];
  /** The chats a chat in the queue started that the operator stopped, by name (#1448). */
  stoppedBelow?: (session: number) => readonly string[];
  /** Every running chat of the project, with or without a tab, as the Chats section lists it
   *  (#1447): each is offered Stop (#1448). */
  listed?: readonly ListedChat[];
  /** Which chat a task is a task of, where the window knows it before `listed` is read (at a
   *  launch, from what was put back): what makes a task's own tab a task's from its first
   *  frame (#1489). Left out, it is read off `listed`. */
  askedBy?: AskedBy;
  /** Whether the core starts a task fresh (#1609): left out, {@link TASKS_START_FRESH}. */
  tasksStartFresh?: boolean;
  /** The chats being stopped (#1448): each one's Stop row ends it now. */
  stopping?: readonly number[];
  /** Each chat's finished tasks, by its number (#1485): a tab whose tasks have all finished
   *  still has a task menu to open (#1487). */
  finished?: ReadonlyMap<number, readonly FinishedTask[]>;
  /** The branch nearest the operator: the cockpit's, else the one the explorer picked. What
   *  *Search in files* searches first, as ⌘⇧F does (#1137). */
  branch?: Place;
  /** The cards of the harnesses the project has (`harnessCards.ts`, #1134): one
   *  *What <product> can do here* row each, with no chat open. */
  harnesses?: readonly HarnessGlance[];
  /** The project's memory stores (`memory_scopes`): an open memory tab's Move rows, one per
   *  store but its own (#1190). None while unread, and then there are no Move rows. */
  memoryStores?: readonly MemoryScope[];
  /** The regions put away (#1673), and the Panel while it is hidden (#1737): each side's region
   *  row, and the Panel's, says whether it brings it back or puts it away. */
  away?: readonly Toggled[];
  /** Focus mode is on (#2921, N32): its row says it brings the rail, bars and panels back. */
  focusMode?: boolean;
  /** The focused pane's size as drawn (`paneFold.ts`, #4766): Split right and Split down grey
   *  out, with their reason, where a half would be under the minimum. Not known, they split. */
  paneRoom?: Size;
  /** The extensions' panels the right side shows as views (#1678), each a row by its name. */
  sidePanels?: readonly { view: PanelViewId; name: string }[];
  /**
   * **Where each side's view lives now** (#1752), as the window draws it: the region whose bar
   * holds it, its name, and where `SAID.toPanel` or `SAID.toSidebar` would put it (none for the
   * Inbox, which is pinned). Each move is a palette row, and each region's row names the views
   * there now. Absent, the views are where the catalogue starts them and no move is offered.
   */
  places?: readonly ViewPlaced[];
};

/** One view of a side, where it lives now (#1752). */
export type ViewPlaced = { view: ViewId; name: string; region: RegionId; to?: ViewPlace };

/** What the window does when a row is run. One function per verb, whichever surface asked. */
export type Doing = {
  /** `ownTab`: from the strip's `+` list (#5292), a tab of its own. */
  newChat: (opening?: { ownTab?: boolean }) => void;
  /** The strip's `+` (#4758): a new tab with one empty pane, on the strip in front. */
  newTab: () => void;
  /** A shell tab, in `workspace` when a row names one, else where a new chat would start, or
   *  in a tab of its own with `ownTab` (#5292). */
  newShell: (workspace?: string, opening?: { ownTab?: boolean }) => void;
  /** A browser, in a view tab of its own (#2012). */
  newBrowser: () => void;
  split: (direction: Direction) => void;
  splitTab: (tab: number, direction: Direction) => void;
  closePane: () => void;
  closeTab: (tab: number) => void;
  /** Closes each of `tabs`, as its own close does (#4762). */
  closeOtherTabs: (tabs: readonly number[]) => void;
  selectTab: (tab: number) => void;
  /** Opens Rename chat. Nothing is renamed until the operator says the name, so it answers no
   *  `Ran`. */
  renameChat: (session: number) => void;
  /** Opens a tab's Rename. As `renameChat`, it answers no `Ran`. */
  renameTab: (tab: number) => void;
  /** Opens the dialog that asks for the work item. Nothing is linked until it is answered. */
  linkWorkItem: (session: number) => void;
  /** Asks whether to start the chat fresh, and does on a yes (NO-3). */
  startFresh: (session: number) => void;
  /** Restarts the chat on its conversation, once its turn has ended. A task is asked first. */
  restartChat: (session: number) => void;
  /** Opens the question that restarts the chat without the sandbox (#7612). */
  restartWithoutSandbox: (session: number) => void;
  /** Opens the question that restarts the chat in the sandbox again (#7612). */
  restartInSandbox: (session: number) => void;
  /** Answers whether the chat's tasks of its persona run without the sandbox too (#7612 part 2):
   *  `run` opens its confirm first. */
  passOn?: (session: number, run: boolean) => void;
  /** Hibernates the chat (SC-4a, #7630): the core refuses, in a sentence, where it may not. */
  hibernateChat?: (session: number) => void;
  /** Asks for the chat to move to pool `to`'s runner, or here (#2048). */
  moveChat: (session: number, to: string | null) => void;
  /** Opens the dialog that asks `persona` for something from the chat. */
  askPersona: (session: number, persona: string) => void;
  /** Opens Use skill… for the chat (#2775). */
  useSkill: (session: number) => void;
  /** Opens Links in this pane… on the pane that draws `session` (#6332). */
  listLinks: (session: number) => void;
  /** Shows the chat's skills in the sidebar's Skills view (S8, #5204). */
  showChatSkills: (session: number) => void;
  /** Opens what the Skill studio started the chat for (#5185, #5204). */
  openStudioChat: (session: number) => void;
  /** Ends the chat's work link, through `chat_work_unlink`; a refusal is the core's sentence. */
  unlinkWorkItem: (session: number) => Promise<Ran>;
  /** Ends the chat, once the person has answered End… (`EndingChat`), or says why the core did
   *  not (#10931). */
  endChat: (session: number) => Promise<Ran>;
  /** Each answers a `Ran`, because a pin can be refused: the stores are bounded, and
   *  "charter pins at most 32 projects — unpin one first" is a sentence the operator can act
   *  on and must therefore reach them. */
  pinTab: (tab: number, pinned: boolean) => Promise<Ran>;
  /** Tiles `tab`'s own panes into an even grid (#4765). */
  tileAll: (tab: number) => void;
  /** Moves `tab`, or its focused pane, to another window of the project, or a new one when
   *  `to` is null (#4768). Answers the core's refusal, where it refused. */
  moveToWindow: (tab: number, pane: boolean, to: number | null) => Promise<Ran>;
  /** Picks `source` up for placement mode (#4764), as its grip, its row or ⌘⇧M would. */
  moveTo: (source: MovedFrom) => void;
  /** Zooms the focused pane of the tab in front, or brings its split back (#4765). */
  zoomPane: () => void;
  /** Puts the last layout change back (#4763, #4765): a drop, a split or Tile all. */
  undoLayout: () => void;
  pinWorkspace: (workspace: string, pinned: boolean) => Promise<Ran>;
  /** Puts a pinned workspace one place earlier or later among the project's pins (#3128). */
  moveWorkspacePin: (workspace: string, by: -1 | 1) => Promise<Ran>;
  pinProject: (plane: string, pinned: boolean) => Promise<Ran>;
  focusWorkspace: (workspace: string) => void;
  /** Opens the new-workspace dialog. Nothing is created until it is answered. */
  createWorkspace: () => void;
  /** Opens the delete dialog for one workspace. Nothing is deleted until it is answered, and
   *  what deletes is `workspace_remove` — never a lower-level call that would be past the
   *  core's guard. */
  removeWorkspace: (workspace: string) => void;
  showChat: (session: number) => void;
  /** Shows chat `session` and does nothing more (#6217): no needs-you item is gone to. */
  focusChat: (session: number) => void;
  /** Reopens finished task `id` (#6214): a refusal is the core's sentence. */
  reopenTask: (id: string) => Promise<Ran>;
  /** *Reopen* on a closed chat's card drawn from its chat's record (#6485), by its ULID (#7123). */
  reopenClosedChat: (chat: string) => Promise<Ran>;
  /** The focused pane goes back to the chat it showed before, or to where that chat is. */
  paneBack: () => void;
  /** Gives a task a tab of its own, in front. */
  ownTab: (session: number) => void;
  /** Opens a task beside the chat that asked for it, split from its pane, with the keyboard
   *  in it. */
  beside: (session: number) => void;
  /** Takes a task's own tab or pane away. The task goes on, a row in the Chats list. */
  sendBack: (session: number) => void;
  /** Opens the menu of the tasks chat `session` asked for, with the keyboard on the first. */
  showChatTasks: (session: number) => void;
  /** Opens the Brief panel of the task chat `session` (#1494). It reads and changes nothing
   *  by itself, so it answers no `Ran`. */
  showBrief: (session: number) => void;
  /** Opens the Answer form of the task chat `session` (#1551). It sends nothing by itself, so
   *  it answers no `Ran`. */
  answerQuestion: (session: number) => void;
  /** Answers a `Ran`, because it is a command the core can refuse — a project closed meanwhile. */
  ignoreNeedsYou: (session: number) => Promise<Ran>;
  /** Answers a `Ran`, because the core can refuse it — a project closed meanwhile. */
  cancelSmartClose: (session: number) => Promise<Ran>;
  dismissStopped: (session: number) => void;
  /** Opens the question a stop asks first, or ends at once a chat that is already stopping.
   *  Nothing is stopped until it is answered, so it answers no `Ran`. */
  stopChat: (session: number, below: boolean) => void;
  /** Opens the one question Stop all tasks asks first (#1498). Nothing is stopped until it is
   *  answered, so it answers no `Ran`. */
  stopAllTasks: (session: number) => void;
  /** Ends a task the way pressed, asking first where V100-18 says to. It answers no `Ran`:
   *  what it does is said by the question, or by the task's row going. */
  endTask: (session: number, way: TaskEndWay) => void;
  /** Opens a view's tab, or brings forward the one showing it. It reads and changes nothing
   *  by itself, so it answers no `Ran`. */
  openView: (view: ViewRef, title: string) => void;
  /** Opens a view beside the focused pane (#4769), or says why not. */
  openViewBeside: (view: ViewRef, title: string) => void;
  /** Resumes a session from its record at `path`, in a tab of its own. */
  resumeSession: (path: string) => Promise<Ran>;
  /** Opens a memory's tab: previewed, or kept when `keep` (SI-9b). */
  openMemory: (ref: MemoryRef, title: string, keep: boolean) => void;
  /** Opens a memory's tab, kept, with its editor open. */
  editMemory: (ref: MemoryRef, title: string) => void;
  /** Archives a memory, closes its tab and offers Undo. The core can refuse. */
  archiveMemory: (ref: MemoryRef, title: string) => Promise<Ran>;
  /** Moves a memory to another store, its tab following it, and offers Undo. The core can
   *  refuse: a store holding that name already, one charter may not write. */
  moveMemory: (ref: MemoryRef, title: string, to: MemoryScope) => Promise<Ran>;
  /** Opens a new memory's tab for `scope`, in edit mode. */
  newMemory: (scope: MemoryScope) => void;
  /** Keeps a preview tab. */
  keepTab: (tab: number) => void;
  /** Runs an extension's action — asking first when it says to, and always when it deletes. It
   *  answers a `Ran`: the core can refuse, and what it saw change outside the extension's
   *  declared paths is a sentence the operator is owed. */
  runAction: (extension: string, action: RowAction, name: string) => Promise<Ran>;
  /** Opens the vault picker. Nothing is opened until a vault in it is. */
  pickVault: () => void;
  /** Opens the new-vault dialog. Nothing is made until it is answered. */
  createVault: () => void;
  /** Opens the delete dialog for one vault. Nothing is deleted until its name is typed back. */
  removeVault: (vault: string) => void;
  /** Opens the new-persona dialog. Nothing is made until it is answered. */
  createPersona: () => void;
  /** Hands the persona's definition to the system's editor. The core can refuse — a persona
   *  deleted meanwhile — so it answers a `Ran`. */
  editPersona: (persona: string) => Promise<Ran>;
  /** Opens the profile dialog for one persona. Nothing is written until it is answered. */
  setPersonaProfile: (persona: string) => void;
  /** Opens the delete dialog for one persona. Nothing is deleted until it is answered. */
  removePersona: (persona: string) => void;
  /** Each answers a `Ran`: the core can refuse, and what it did is a sentence the operator is
   *  owed — which todo closed, and that the journal has it or does not. */
  closeTodo: (workspace: string, slug: string) => Promise<Ran>;
  forgetTodo: (workspace: string, slug: string) => Promise<Ran>;
  reopenTodo: (workspace: string, slug: string) => Promise<Ran>;
  forgetDoneTodo: (workspace: string, slug: string) => Promise<Ran>;
  /** Each answers a `Ran`: the core can refuse (#2022), a browser gone meanwhile, a chat
   *  already holding as many as a project may. */
  pinBrowser: (program: string, session: number, pinned: boolean) => Promise<Ran>;
  handBrowser: (program: string, session: number) => Promise<Ran>;
  stopBrowser: (program: string) => Promise<Ran>;
  /** Opens a chat's browser timeline's tab (#2017). */
  openBrowserTimeline: (chat: string, name: string) => void;
  /** Each takes the piece it acts on. The window no longer decides which worktree a removal
   *  meant by looking at what happens to be in front (charter-app#174). */
  removeWorktree: (cut: Cut, force: boolean) => Promise<Ran>;
  mergeWorktree: (cut: Cut) => Promise<Ran>;
  declareWorktreeDone: (cut: Cut) => Promise<Ran>;
  /** The Repos view's new acts (M2, R-300), each its own command. Absent where no project is
   *  open, and so no Repos view is drawn. Push never commits. */
  pushCommits?: (cut: Cut) => Promise<Ran>;
  pullCommits?: (workspace: string, repo: string) => Promise<Ran>;
  wireAgain?: (cut: Cut) => Promise<Ran>;
  openCheck?: (workspace: string, repo: string, request: number) => Promise<Ran>;
  /** Merge `branch`'s open request once its checks pass, at `seen`, the commit its row showed:
   *  the forge's head must be that commit, so nothing pushed since merges unseen. */
  mergeWhenChecksPass?: (
    workspace: string,
    repo: string,
    branch: string,
    seen: string,
  ) => Promise<Ran>;
  /** Asks the change `branch` belongs to how it lands (#474's question). Lands nothing until
   *  it is answered; the `Ran` says why the question could not be asked. */
  landChange?: (workspace: string, repo: string, branch: string) => Promise<Ran>;
  /** Focuses the explorer on that branch: its cockpit (FM-5). It starts and writes nothing. */
  focusBranch: (cut: Cut) => void;
  /** Narrows the explorer to a clone of the focused workspace, its own folder (#1152): the
   *  branch cockpit without Merge and Done. */
  focusRepo: (repo: string) => void;
  /** Makes that clone where the next chat starts. It starts nothing, so it answers no `Ran`. */
  pickClone: (repo: string, path: string) => void;
  /** Opens the New branch dialog for that clone. It cuts nothing until it is answered. */
  newBranch: (repo: string) => void;
  /** Clones those repos into the workspace, in turn. Each one's progress and failure is drawn
   *  on its own row; the `Ran` says which failed, in the core's words. */
  cloneMissing: (workspace: string, repos: string[]) => Promise<Ran>;
  /** Asks whether to take that repo out of the workspace's membership. Nothing is written
   *  until it is answered. */
  askDropMembership: (workspace: string, repo: string) => void;
  /** Puts away the row of a failed clone the workspace does not name (#4395). */
  forgetFailedClone: (workspace: string, repo: string) => void;
  /** Opens the picker for a new tab whose chat starts in that directory, and nowhere else. */
  newChatIn: (path: string) => void;
  /** Opens the picker for a chat on work item `item` of `workspace` (W15, #739). */
  startChatOnItem: (workspace: string, item: string) => void;
  sendKey: (key: string) => Promise<Ran>;
  openProject: () => void;
  /** Opens the new-project dialog. Nothing is scaffolded and nothing is opened until it is
   *  answered, and the open it ends in is the gated one. */
  createProject: () => void;
  showExtensions: () => void;
  /** Focus mode on or off (#2921). Absent where nothing can hide. */
  toggleFocusMode?: () => void;
  showSideView: (view: ViewId) => void;
  /** The vision editor of `workspace` (#3344). Absent where no project is open. */
  editVision?: (workspace: string) => void;
  /** Asks what a write on the person's own workspace files needs, then makes it (#5376). Absent
   *  where no project is open. */
  askWorkspaceWrite?: (does: WorkspaceWrite) => void;
  toggleRegion: (region: Toggled) => void;
  /** `SAID.toPanel` or `SAID.toSidebar` (#1740). Absent where no project is open, and so no
   *  side has views to move: its row is never offered there. */
  moveView?: (view: ViewId, to: ViewPlace) => void;
  /** F6, or Shift+F6 with `back` (#1751): the keyboard to the next region, or the one before.
   *  Absent where no project is open, and so no regions are drawn. */
  focusRegion?: (back: boolean) => void;
  installCli: () => Promise<Ran>;
  selectProject: (plane: string) => void;
  /** Opens the project switcher. Nothing is switched until a row in it is run. */
  switchProject: () => void;
  closeProject: (plane: string) => Promise<Ran>;
  /** Moves that project into another window, or a new one. The core can refuse. */
  moveProject: (plane: string, to: string | null) => Promise<Ran>;
  /** Brings that project to the front and opens Settings at its Project level. */
  openSettings: (plane: string) => void;
  /** Brings that project to the front and opens its Saving tab. */
  openSaving: (plane: string) => void;
  openPoolSetup: (plane: string) => void;
  /** Shows Settings at that workspace's level. */
  openWorkspaceSettings: (workspace: string) => void;
  /** Asks whether to make that workspace LIVE or LOCAL, in a confirmation. */
  switchLive: (workspace: string) => void;
  /** Opens the rename dialog for one workspace. Nothing is renamed until it is answered. */
  renameWorkspace: (workspace: string) => void;
  /** Shows Settings over the window at the focused level. */
  showSettingsAtFocus: () => void;
  /** Shows Settings over the window at the You level. */
  openYourSettings: () => void;
  /** Asks the focused workspace's reads again — the plane's, git's and the forge cache's —
   *  after one was refused (#1244): the explorer's Read again. */
  readAgain: () => void;
  /** Asks about a finished task's Merge or Discard of its own branch (#1534), by its dispatch's
   *  id: the Changes tab's own question, answered in the window. Nothing changes until then. */
  taskBranch: (id: string, act: "merge" | "discard") => void;
  /** Opens a curation chat. The core can refuse — the action gone, a harness that cannot be
   *  typed into — so it answers a `Ran`. */
  curate: (subject: string, action: string, label: string) => Promise<Ran>;
  quit: () => void;
  /** Each answers a `Ran`: the core places the path and can refuse it — a path that left the
   *  branch, a link, a file gone meanwhile — and says so in its own sentence. */
  copyPath: (at: BranchPath, absolute: boolean) => Promise<Ran>;
  revealPath: (at: BranchPath) => Promise<Ran>;
  /** The core checks the entry is the person's and the workspace LIVE, and says why not. */
  saveWithTheProject: (at: BranchPath) => Promise<Ran>;
  /** Opens Pin to workspace for the page at `at` (#5953). */
  pinToWorkspace: (at: BranchPath) => Promise<Ran>;
  /** Refused, rather than guessed, while no editor is chosen in Settings. */
  openInEditor: (at: BranchPath, line: number) => Promise<Ran>;
  /** A shell tab in that folder; a refusal is said the way a shell tab's is. */
  shellInFolder: (at: BranchPath) => void;
  /** A chat on the branch with a reference to `at` typed into it (FM-9). */
  startChatHere: (at: BranchPath) => Promise<Ran>;
  /** Opens the chat picker for `rows`, handed as one paste. Nothing is typed until a chat in it
   *  is picked. */
  addToChat: (rows: readonly FileRef[]) => void;
};

/**
 * One file or folder of a branch, as a file row names it (FM-10): the branch by workspace,
 * repo and piece — no piece for the repo's own folder (#948) — and the path inside it. Never a
 * directory: what it is on disk is the core's answer (`files::place`).
 */
export type BranchPath = { workspace: string; repo: string; piece: string | null; path: string };

/** A file or folder of a branch, as it is handed to a chat (FM-9, #1151). */
export type FileRef = { at: BranchPath; folder: boolean };

/**
 * One worktree charter cut, named the way every worktree command names one.
 *
 * Three parts and not a path: `worktree_remove` and `worktree_merge` take the workspace, the
 * clone and the piece, so this is what a row carries and nothing here ever joins a path
 * together. The workspace is part of it because the chat in front may be working in a piece of
 * a workspace that is not the one focused.
 */
/** A piece the window can act on: its workspace, its repo and its folder's name, and the branch
 *  git has checked out there when the listing said (#989). The branch is what a row names; a
 *  folder git has on no branch is named as the folder. */
export type Cut = { workspace: string; repo: string; piece: string; branch?: string | null };

/** One clone of the focused workspace: its name, and where it is as the core spelled it. */
export type Clone = { repo: string; path: string };

/** The id `Cut` gets inside a row: the clone and the piece, which is unique within one
 *  workspace and is what the explorer's row can name without looking anything up. */
function idOf(cut: Cut): string {
  return `${cut.repo}/${cut.piece}`;
}

/** One project a window holds, as the strip and the palette both name it. */
export type Project = {
  /** Its root, which is its id everywhere else in the app. */
  plane: string;
  /** What to call it on a tab — the directory's own name. */
  name: string;
};

/**
 * Every row about the projects a window holds.
 *
 * **Exported because the project strip draws these rows and so does the palette**, and the
 * rule this module opens with says there is one place an action is written down. `catalogue`
 * splices them into its two sections — switching is navigation and goes above the line,
 * letting go of a project ends its chats and goes below — and the strip looks them up by the
 * index of the project they belong to. `switchTo` and `close` are therefore in `projects`'
 * own order, one row each, always.
 */
export function projectRows(
  projects: readonly Project[],
  /** The project in front, when one is. */
  front: string | undefined,
  /** The projects this operator has pinned, by root. */
  pinned: readonly string[] = [],
  /** Whether this window is a split window, which offers to move a project back (charter#126). */
  split = false,
): {
  open: Offer;
  create: Offer;
  /** The one row that opens the switcher over every project here (FR-27). */
  switcher: Offer;
  switchTo: Offer[];
  pin: Offer[];
  settings: Offer[];
  saving: Offer[];
  poolSetup: Offer[];
  /** Into a new window of its own, one row per project (charter#126). */
  window: Offer[];
  /** Back to the main window — only in a split window, so empty in the main one. */
  back: Offer[];
  close: Offer[];
} {
  return {
    // Always available, and available with no project open too: it is how a window with
    // nothing in it gets its first one, and how a window with eight gets a ninth.
    open: can("project.open", "Open a project…", { verb: "openProject" }),
    // **The seam the project strip's `+` is drawn from**, and the id anything else that wants
    // to start a project asks for. Always available, and available with nothing open, for
    // `project.open`'s reason: a window holding no project is exactly where one is made.
    create: {
      ...can("project.create", "New project…", { verb: "createProject" }),
      note: "Makes a project in a directory of its own. It never writes into a repo you point at.",
    },
    // **One row for all of them, beside the one row per project** (FR-27). The rows below find
    // a project by its name from the whole palette; this one is the palette listing nothing but
    // the projects, the last one the operator was in aimed at, so a switch back is the key and
    // Enter. A window holding one project has nowhere to switch to, and says so in the words
    // `project.window` uses for the same fact.
    switcher:
      projects.length < 2
        ? cannot(
            "project.switch",
            "Switch project…",
            projects.length === 0
              ? "This window holds no project."
              : "It is the only project in this window.",
          )
        : {
            ...can("project.switch", "Switch project…", { verb: "switchProject" }),
            note: `The projects open in this window, the last one you were in first. ${SWITCHER_KEY_SAID}.`,
          },
    switchTo: projects.map((project) => {
      const title = `Switch to project ${project.name}`;
      // The project in front has a row that says so and cannot run — the same rule the tab
      // strip follows, and for the same reason: a strip that lists eight and a palette that
      // lists seven is the second answer this module exists to not have.
      return project.plane === front
        ? cannot(`project.select:${project.plane}`, title, "It is already in front.", project.name)
        : can(
            `project.select:${project.plane}`,
            title,
            { verb: "selectProject", plane: project.plane },
            project.name,
          );
    }),
    pin: projects.map((project) => {
      const held = pinned.includes(project.plane);
      return {
        ...can(
          `project.pin:${project.plane}`,
          `${held ? "Unpin" : "Pin"} project ${project.name}`,
          { verb: "pinProject", plane: project.plane, pinned: !held },
          project.name,
        ),
        // One thing a project's pin does that the other two do not, so it is said here and
        // not in `PIN_NOTE`: charter remembers 64 planes, and a pinned one is kept past that.
        note: held ? UNPIN_NOTE : `${PIN_NOTE} Keeps it in the opener's list.`,
      };
    }),
    // The words the operator asked for on the tab's menu, and the project's name in the note:
    // in a menu the project is the one right-clicked, and in the palette the note is what tells
    // eight of these rows apart.
    settings: projects.map((project) => ({
      ...can(`project.settings:${project.plane}`, "Project settings…", {
        verb: "openSettings",
        plane: project.plane,
      }),
      note: `${project.name}: charter.toml, for the team, and charter.local.toml, for this machine.`,
    })),
    poolSetup: projects.map((project) => ({
      ...can(`project.pool-setup:${project.plane}`, "Pool setup…", {
        verb: "openPoolSetup",
        plane: project.plane,
      }),
      note: `${project.name}: run chats on another machine, step by step.`,
    })),
    saving: projects.map((project) => ({
      ...can(`project.saving:${project.plane}`, "Saving…", {
        verb: "openSaving",
        plane: project.plane,
      }),
      note: `${project.name}: what is not saved yet, and the save button.`,
    })),
    // **A project tab can be split into a window of its own, and moved back** (ADR 0033: planes
    // merge into one window and split back out of it). A window holding one project has
    // nothing to split it from, so the row says so rather than making a second window the same
    // as the first.
    window: projects.map((project) => {
      const title = `Move project ${project.name} to a new window`;
      return projects.length < 2
        ? cannot(
            `project.window:${project.plane}`,
            title,
            "It is the only project in this window.",
            project.name,
          )
        : {
            ...can(
              `project.window:${project.plane}`,
              title,
              { verb: "moveProject", plane: project.plane, to: null },
              project.name,
            ),
            note: "Its chats go on running. Closing that window moves it back.",
          };
    }),
    back: split
      ? projects.map((project) => ({
          ...can(
            `project.main:${project.plane}`,
            `Move project ${project.name} to the main window`,
            { verb: "moveProject", plane: project.plane, to: MAIN },
            project.name,
          ),
          note: "Its chats go on running.",
        }))
      : [],
    close: projects.map((project) => ({
      ...can(
        `project.close:${project.plane}`,
        `Close project ${project.name}`,
        { verb: "closeProject", plane: project.plane },
        project.name,
      ),
      // Its `×` is the same glyph as a tab's and it does more, so it says so too. Both halves
      // matter: what goes is every chat, and what does NOT go is anything on disk.
      note: "Ends every chat in it. Nothing of the project on disk goes.",
    })),
  };
}

/**
 * What ending a chat costs, said on the row that does it (charter-app#130): End…, the one row
 * that ends a chat since a close ends nothing (#4756).
 */
export const ENDS_IT = "Ends the program it runs. There is no undo.";

/** **What shows a chat from wherever another place names it** (#5185, #5248): a studio chat's
 *  line above its skill's tabs, its row on Runs, its job on the Grades card, and its draft. */
export const OPEN_CHAT = "Open chat";

/** **What opens a studio chat's draft where it waits for review**, on Drafts (#5248). */
export const REVIEW_DRAFT = "Review draft";

/** **What stops the chat at work on the Grades card's running job** (#5248; the prototype's
 *  words): it asks first, as the chat's own Stop does. */
export const STOP_IT = "Stop it";

/** What a close says of the one chat it takes off the screen (#4756): it ends nothing. */
export const ONE_CHAT_GOES_ON = "Its chat goes on in the sidebar.";

/** What a close says of the chats it takes off the screen (#4756). */
export const CHATS_GO_ON = "Its chats go on in the sidebar.";

/**
 * What deleting a workspace costs, said on the row that asks for it.
 *
 * Named in full rather than as "deletes the workspace", which is a word that sounds like a
 * tab closing. What goes is a directory of clones: every repo cloned into it, every worktree
 * cut in it, its memory and its todos. What charter will refuse over — uncommitted and
 * unpushed work — is the core's guard and is said by the core, on the dialog, about the
 * workspace actually in front of the operator. This is what is true of every workspace.
 */
export const DELETES_A_WORKSPACE =
  "Deletes its clones, its branches' folders, its memory and its todos. There is no undo.";

/**
 * What a pin does, said on the row that does it.
 *
 * Both halves matter and neither is obvious from the word "pin": **where** it is kept, because
 * charter's founding rule is that the plane is the state and this is one of the few things
 * that is not; and **who** it is for, because an operator who thinks a pin travels with the
 * clone will arrange a plane for a team that never sees it.
 */
export const PIN_NOTE = "Draws it first on its strip. Yours, on this machine only.";

/** And the same said the other way, so unpinning is not a row with no consequence on it. */
/** The ids of a pin's Move left and Move right, before the workspace's name (#3128). */
export const PIN_LEFT = "workspace.pin-left:";
export const PIN_RIGHT = "workspace.pin-right:";

/**
 * **The pins in their order after `workspace` moves `by` one place** (#3128), among `pins`, the
 * ones the plane still has as the chips draw them; or nothing where it cannot go that way (an
 * end, or not a pin). One answer for the menu row's being off and for what its press writes.
 */
export function pinMoved(
  pins: readonly string[],
  workspace: string,
  by: -1 | 1,
): string[] | undefined {
  const at = pins.indexOf(workspace);
  const to = at + by;
  if (at < 0 || to < 0 || to >= pins.length) return undefined;
  const order = [...pins];
  [order[at], order[to]] = [order[to], order[at]];
  return order;
}

export const UNPIN_NOTE = "Puts it back in the plane's own order.";

/**
 * What removing a worktree costs, said on the row that does it (charter-app#174).
 *
 * The half that is worth saying is the half nobody expects: **the branch stays**. `git
 * worktree remove` takes the directory and leaves the ref, so "remove" here is not the same
 * word it is on a workspace, and a row that popped up under the pointer saying only `Remove
 * worktree fix-it` reads as the harsher of the two. What IS lost is what was never committed,
 * and the core refuses over that rather than this row warning about it.
 */
export const KEEPS_THE_BRANCH = "Takes the folder, not the branch. The branch stays where it is.";

/** Nothing happened worth saying, which is the ordinary answer. */
const DID: Ran = { ok: true };

/** The row that clones every repo the focused workspace names and this machine lacks — the
 *  explorer's `Clone all` presses it (#1215). */
export const CLONE_ALL_ID = "absent.cloneAll";

/** The row that clones one of them — the explorer's row button and its Retry press it. */
export const cloneMissingId = (repo: string) => `absent.clone:${repo}`;

/** The row that asks to take one of them out of the workspace (#1228) — the explorer's row
 *  button presses it, and its menu draws it last, uncoloured: nothing is deleted. */
export const dropMembershipId = (repo: string) => `absent.drop:${repo}`;

/** The row that puts away a failed clone the workspace does not name (#4395): the explorer's row
 *  button presses it, and its menu draws it where Remove from workspace… would be. */
export const forgetFailedCloneId = (repo: string) => `absent.forget:${repo}`;

/** What the row that takes a repo out of the workspace says, wherever it is drawn. */
export const dropMembershipTitle = (repo: string) => `Remove ${repo} from workspace…`;

/** Whether one of the operator's pins names this thing. */
function isPinned<T>(held: readonly T[], one: T): boolean {
  return held.includes(one);
}

/**
 * **A chat's rows are keyed by the chat, never by a tab** (#4753): `chat.<act>:<session>`. A
 * chat's number is what every surface that draws it has (its pane, its sidebar row, the
 * palette), and a chat with no tab has every row a chat with one has.
 */
/** The catalogue's id for the row that opens chat `session`'s Activity (#1495). */
export const activityId = (session: number) => `chat.activity:${session}`;
/** The catalogue's id for the row that opens chat `session`'s Network view (#1662). */
export const networkId = (session: number) => `chat.network:${session}`;
/** The catalogue's id for the row that opens chat `session`'s Chat log (R-224, T1-27). */
export const chatLogId = (session: number) => `chat.log:${session}`;
/** The id of the row that opens the card of the harness chat `session` runs on (#5204). */
export const chatHarnessId = (session: number) => `chat.harness:${session}`;
/** The id of the row that focuses the workspace chat `session` works in (#5204). */
export const chatWorkspaceId = (session: number) => `chat.workspace:${session}`;
/** The id of the row that goes to the chat chat `session` came from (#5204). */
export const askerId = (session: number) => `chat.asker:${session}`;
/** The id of the row that shows chat `session`'s skills in the Skills view (#5204). */
export const chatSkillsId = (session: number) => `chat.skills:${session}`;
/** The id of the row that opens what the Skill studio started chat `session` for (#5204). */
export const chatStudioId = (session: number) => `chat.studio:${session}`;
/** The id of the row that opens Links in this pane… on chat or shell `session`'s pane (#6332). */
export const chatLinksId = (session: number) => `chat.links:${session}`;
/** The id of the row that opens Use skill… for chat `session` (#2775). */
export const usingSkillId = (session: number) => `chat.useskill:${session}`;
/** The id of Rename chat… for chat `session`. */
export const renameId = (session: number) => `chat.rename:${session}`;
/** The id of a tab's Rename… (#5343). */
export const tabRenameId = (tab: number) => `tab.rename:${tab}`;
/** The id of Link to work item… for chat `session` (V60). */
export const workLinkId = (session: number) => `chat.worklink:${session}`;
/** The id of Unlink work item for chat `session` (V60). */
export const workUnlinkId = (session: number) => `chat.workunlink:${session}`;
/** The id of Start fresh for chat `session` (NO-3). */
export const freshId = (session: number) => `chat.fresh:${session}`;
/** What starts the id of every Move to row of chat `session` (#2048). */
export const chatMovePrefix = (session: number) => `chat.move:${session}:`;
/** The id of Move to for chat `session` (#2048): one per place, `""` for this machine. */
export const moveId = (session: number, to: string | null) =>
  `${chatMovePrefix(session)}${to ?? ""}`;
/** The id of Move to a pool… for chat `session` while no pool is kept (#4484): Pool setup. */
export const poolSetupMoveId = (session: number) => `chat.pool-setup:${session}`;
/** What Move to a pool… says it does while no pool is kept (#4484). */
export const MOVE_ONCE_SET_UP_NOTE =
  "No pool is set up yet. Pool setup makes one on your Docker, and then this chat can move there.";
/** The id of End… for chat `session` (#4753). */
export const endId = (session: number) => `chat.end:${session}`;

/** The catalogue's id for the row that opens the project's Dispatches tab (#1452). */
export const DISPATCHES_SHOW = "dispatches.show";
/** The catalogue's id for the row that opens the project's Browsers grid (#2027). */
export const BROWSERS_SHOW = "browsers.show";
/** The Skill studio (#2765), offered only while its flag is on: `skillStudio.ts` spells it. */
export { SKILL_STUDIO_SHOW };

/** Why Close other tabs is not offered on a tab (#4762). */
const NO_OTHER_TAB = "Every other tab here is pinned, or there is none.";

/** An offer that can run, spelled once so `reason` cannot drift from `available`. */
function can(id: string, title: string, does: Does, name?: string): Offer {
  return { id, title, available: true, reason: "", does, name };
}

/** What Move to pool says it does (#2048). */
export const MOVE_TO_RUNNER_NOTE =
  "Its branch, uncommitted work and conversation go with it at its next pause. Its browsers start fresh there.";

/**
 * What Move here says it does (#2048), and of a clone the runner made (#3454): a runner before
 * session protocol 1.51 cannot name its clones, so such a clone stays there.
 */
export const MOVE_HERE_NOTE =
  "Its branch, uncommitted work and conversation come back to this machine at its next pause. A repository cloned only on the runner stays there.";

/** What Move here says it does from a runner that names its clones (1.51, #3811). */
export const MOVE_HERE_WITH_CLONES_NOTE =
  "Its branch, uncommitted work and conversation come back to this machine at its next pause, with each repository it cloned on the runner.";

/** What a Move row says of the other chats of the workspace that move with it (#3453). */
export const MOVE_TOGETHER_NOTE =
  "They share its workspace's clones, so they move together: each keeps working until it is at a pause, and none starts there before all of their work is there. If one cannot move, none does.";

/** What Restart chat keeps and what it changes. */
const RESTART_KEEPS =
  "It keeps its conversation and starts on this project's settings as they are now.";

/**
 * What Restart chat keeps, what it changes and when it happens, said beside its row. The wait
 * is in the note, so the palette, which shows a row's plain title, says it as a menu does.
 */
export const RESTART_NOTE = `${RESTART_KEEPS} Mid-turn, it restarts when the turn ends.`;

/**
 * The note on Hibernate chat (SC-4a, #7630): what it ends, what it keeps, and what brings the
 * chat back. Only a chat at a turn's end, on a harness that resumes by itself, is hibernated.
 */
export const HIBERNATE_NOTE =
  "Ends its program and keeps its conversation. Resume starts it again where it left off.";

/**
 * The note for a chat that reports no state (docs/ui-copy.md, "Uncertainty is stated, not
 * hidden"): purlis cannot wait for the end of a turn it cannot see, so it does not say it will.
 */
export const restartNoteNoState = (name: string): string =>
  `${name} reports no state, so purlis cannot tell whether it is mid-turn, and restarts it at once. ${RESTART_KEEPS}`;

/** What a row reads now: its mid-turn words while the chat it is about is `running`. */
export function titleOf(offer: Offer, running: boolean): string {
  return running && offer.midTurn !== undefined ? offer.midTurn.title : offer.title;
}

/** What a row's note reads now: its no-state words while the chat it is about reports none. */
export function noteOf(offer: Offer, unknown: boolean): string | undefined {
  return unknown && offer.noState !== undefined ? offer.noState.note : offer.note;
}

/** *Search in files*'s row (#1137). */
export const SEARCH_ID = "search.files";

/** The palette's row that shows a side's view (#1673). */
export const sideViewId = (view: ViewId) => `view.show:${view}`;
/** The palette's row that puts the navigation region away or brings it back (#1673). */
export const TOGGLE_NAVIGATION_ID = "view.toggle:navigation";
/** The palette's row that puts the attention region away or brings it back (#1678). */
export const TOGGLE_ATTENTION_ID = "view.toggle:aside";
/** The palette's row that shows the Panel or hides it, ⌘J's (#1737, P-6). */
export const TOGGLE_PANEL_ID = "view.toggle:panel";
/** Focus this pane's row (#2921, #4765): zoom in a split, Focus mode in a one-pane tab. */
export const FOCUS_MODE_ID = "focus.toggle";
/** What Focus this pane's row says while it would zoom or hide (#4765). */
export const FOCUS_THIS_PANE = "Focus this pane";
/** What a Move… row picks up (#4764): a chat, by its number, or a tab. A pane's own route is
 *  its grip. */
export type MovedFrom = { kind: "chat"; session: number } | { kind: "tab"; tab: number };
/** Move…'s row for chat `session` (#4764). */
export const moveToChatId = (session: number) => `chat.moveto:${session}`;
/** Move…'s row for tab `tab` (#4764). */
export const moveToTabId = (tab: number) => `tab.moveto:${tab}`;
/** What a Move… row says it does (#4764). */
export const MOVE_WITH_KEYS_NOTE =
  "Picked up to move with the keys: the arrows choose a side, Tab the next pane, Enter drops.";
/** Tile all's row for tab `tab` (#4765). */
export function tileAllId(tab: number): string {
  return `tab.tile:${tab}`;
}
/** Undo's row: the last layout change put back (#4763, #4765); ⌘Z's too. */
export const UNDO_LAYOUT_ID = "layout.undo";
/** Why Tile all cannot run on a tab of one pane (#4765). */
export const ONE_PANE_TO_TILE = "It has one pane, so there is nothing to tile.";
/** The keyboard shortcuts' row (#2921). */
export const SHORTCUTS_ID = "shortcuts.show";
/** The Devices view's row (#2052). */
export const DEVICES_ID = "devices.show";
export const AGENT_IDENTITY_ID = "agent-identity.show";
export const GITLAB_ACCESS_ID = "gitlab-access.show";
/** The right sidebar's own views, as the region's palette row names them: "Inbox, Personas and
 *  Vaults" (#1738). */
const RIGHT_VIEWS_SAID = ((names: string[]) =>
  `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`)(
  RIGHT_SIDEBAR_VIEWS.map((view) => VIEWS[view].name),
);
/** Names as a sentence lists them: "A", "A and B", "A, B and C". */
function listSaid(names: readonly string[]): string {
  return names.length < 2
    ? (names[0] ?? "")
    : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/**
 * **What a side's region row says it holds** (#1752): the views in `regions` now, from where the
 * window says each lives, else `fallback` (where the catalogue starts them). A side every view
 * has left says so.
 */
function sideSaid(
  places: readonly ViewPlaced[] | undefined,
  regions: readonly RegionId[],
  fallback: string,
  where: string,
): string {
  if (places === undefined) return `${fallback} ${where}.`;
  const names = places.filter((one) => regions.includes(one.region)).map((one) => one.name);
  if (names.length === 0) return `No views ${where}: each is in the Panel.`;
  return `The ${listSaid(names)} ${names.length === 1 ? "view" : "views"} ${where}.`;
}

/** What a half of the Panel holds now, for the Panel's row (#1752); nothing, when it has none. */
function halfSaid(
  places: readonly ViewPlaced[] | undefined,
  half: RegionId,
  fallback: string,
): string {
  if (places === undefined) return fallback;
  const names = places.filter((one) => one.region === half).map((one) => one.name);
  return names.length === 0 ? "nothing" : listSaid(names);
}

/** What each view is, on its palette row. */
const VIEW_NOTES: Record<Exclude<OwnViewId, "search">, string> = {
  chats: "The project's chats and their tasks, on the left.",
  explorer: "The project's workspaces and the files of where the next chat starts, on the left.",
  skills: "The focused workspace's skills by level, and what needs you, on the left.",
  changes:
    "The focused workspace's repos: branch, uncommitted files, branches and pipeline, in the Panel.",
  repos:
    "The focused workspace, its repos and their branches, where the next chat starts, in the Panel.",
  asks: "What waits on you in this project, answered in place, on the right.",
  updates: "What happened in the project lately, on the right.",
  notices: "What stands wrong in this project, with its fix, in the Panel.",
  todos: "What is left to do in the focused workspace, in the Panel.",
  memory: "What the focused workspace remembers, in the Panel.",
  personas: "The project's personas, on the right.",
  sessions: "The focused workspace's session records, in the Panel.",
  vaults: "The project's vaults, on the right.",
};

/** The row that opens `harness`'s card (#1134). */
export function harnessCardId(harness: string): string {
  return `harness.card:${harness}`;
}

/** What the Search view asked on `ask` looks in, as its row's note says it. */
function searchedSaid(ask: SearchAsk): string {
  if (ask.kind === "branch" && ask.branch !== undefined)
    return `branch ${ask.branch.piece ?? ask.branch.repo}`;
  if (ask.kind === "workspace" && ask.workspace !== undefined) return `workspace ${ask.workspace}`;
  return "this project";
}

/** An offer that cannot, which therefore has to say why. */
function cannot(id: string, title: string, reason: string, name?: string): Offer {
  return { id, title, available: false, reason, does: { verb: "nothing" }, name };
}

/**
 * The group a curation row the core left out is drawn under. Slashes, for `OUTSIDE`'s reason:
 * no persona can be called this, so it cannot collide with a declaring persona's group.
 */
export const LEFT_OUT = "left/out";

/** The prefix every curation row of one subject's id starts with. */
function curateId(subject: string): string {
  return `curate:${subject}/`;
}

/**
 * One subject's curation rows: its actions in the core's order — charter's own first, then
 * each persona's — and a row that cannot run for each action the core left out, with the
 * core's sentence as its reason.
 *
 * `cannot` is why no curation chat can be opened in this project right now (its default
 * harness cannot be typed into); every action row is then drawn with it as its reason rather
 * than refused on a click.
 */
function curationRows(subject: SubjectCurations, cannotOpen: string | null): Offer[] {
  const name = subject.name;
  const rows: Offer[] = subject.actions.map((action) => {
    const id = `${curateId(subject.subject)}${action.id}`;
    const title = `Curate ${name}: ${action.label}`;
    const group = action.declared_by ?? undefined;
    if (cannotOpen !== null) return { ...cannot(id, title, cannotOpen, name), group };
    const who = action.runner === null ? "with no persona" : `as ${action.runner}`;
    return {
      ...can(
        id,
        title,
        { verb: "curate", subject: subject.subject, action: action.id, label: action.label },
        name,
      ),
      note: `Opens a chat ${who} in ${action.cwd}, with its prompt typed and not sent.`,
      // Said on the row, not only in its tooltip (#616).
      says: action.says ?? undefined,
      group,
    };
  });
  subject.left_out.forEach((left, i) => {
    rows.push({
      ...cannot(
        `${curateId(subject.subject)}!${i}`,
        `Curate ${name}: ${left.what} is left out`,
        left.why,
        name,
      ),
      group: LEFT_OUT,
    });
  });
  if (subject.trouble !== null && rows.length === 0) {
    rows.push(cannot(`${curateId(subject.subject)}!`, `Curate ${name}`, subject.trouble, name));
  }
  return rows;
}

/** A session record as the place in front lists it (`SessionRecordRow`). */
export type ListedRecord = { path: string; title: string; resumable: boolean };

/** A record's Resume: a new chat from it, with `note` saying what it is given. */
function resumeRow(path: string, title: string, note: string): Offer {
  return {
    ...can(
      `session.resume:${path}`,
      `Resume session: ${title}`,
      { verb: "resumeSession", path },
      title,
    ),
    note,
  };
}

/**
 * **The session records of the place in front, two rows each** (SI-8d): open one as a view
 * tab, and resume it as a new chat. Only the place in front's, because the Sessions panel the
 * rows stand beside is about that place — a workspace, or the plane root.
 *
 * **Not the catalogue's** (#1160): a record written in the workspace in front would build the
 * catalogue again, and so draw the whole project view. The rows are built beside the panels
 * that list the records (`sessionOffers.tsx`), and the palette takes them with the catalogue.
 */
export function sessionOffers(records: readonly ListedRecord[] | undefined): Offer[] {
  return (records ?? []).flatMap((record) => [
    can(
      `session.open:${record.path}`,
      `Open session record: ${record.title}`,
      {
        verb: "openView",
        view: sessionView(record.path),
        title: sessionTitle(record.title),
      },
      record.title,
    ),
    resumeRow(
      record.path,
      record.title,
      record.resumable
        ? "A new chat, given its conversation back, with the record in its briefing."
        : "A new chat with the record in its briefing — the record holds no conversation to give back.",
    ),
  ]);
}

/** One of the project's chats' browsers, as the catalogue offers rows for it (#2022). */
export type BrowserOffered = {
  program: string;
  /** What its chat calls it: `b1`. */
  name: string;
  /** The chat it is of, or was of. */
  session: number;
  /** What that chat is called, or was called when it closed. */
  chat: string;
  pinned: boolean;
  /** Pinned, and its chat has closed: the workspace's. */
  kept: boolean;
  /** Its chat's id, which its browser timeline is kept by (#2017); `null` for a chat with none
   *  yet, or one that has closed. */
  chatId: string | null;
  /** The login purlis performed in it, where it holds one: said on its hand-over rows. */
  login: string | null;
};

/** The id of the row that pins or unpins browser `program` (#2022). */
export const browserPinId = (program: string): string => `browser.pin:${program}`;
/** The id of the row that hands browser `program` to chat `session` (#2022). */
export const browserHandId = (program: string, session: number): string =>
  `browser.hand:${program}:${session}`;
/** The id of the row that stops browser `program` (#2022). */
export const browserStopId = (program: string): string => `browser.stop:${program}`;
/** The id of the row that opens chat `session`'s browser timeline (#2017). */
export const browserTimelineId = (session: number): string => `browser.timeline:${session}`;

/**
 * Every offer, in the order a palette lists them and a bar picks from them.
 *
 * **Destructive rows go last**, which is `frame/leave.py`'s rule and the reason the palette
 * is safe to open and press Enter in: closing a chat is never one keystroke away from the
 * row the cursor starts on.
 *
 * **Names are rows too.** The tmux frame kept its forty workspaces out of the browsable list
 * because each was a whole `Action` that would have spawned a second charter process; a row
 * here is a value, so the objection does not carry — and a row an operator cannot see by
 * browsing is a row they have to be told about. What the frame was actually protecting
 * against is answered by `narrow` ranking a verb above a name, not by leaving the name out:
 * at fifty chats it is the TABS that crowd a query, and no version of this list ever left
 * those out.
 */
/** The `+` list's groups (#5292): what starts, and the views. */
const PLUS_STARTS = { group: "start" } as const;
const PLUS_VIEWS = { group: "view" } as const;
const EMPTY_TAB_ON_PLUS = { group: "start", said: "Empty tab" } as const;

export function catalogue(now: Now): Offer[] {
  const front = now.tabs.inFront === undefined ? undefined : now.tabs.byId[now.tabs.inFront];
  // What the pane with the keyboard shows. A row about "the chat in front" is about THIS, and a
  // pane showing a view has no chat for it to be about.
  const focusedOn = focusedContent(now.tabs);
  const chatInFocus = focusedOn?.kind === "session";
  // A browser the person drives takes the key as a chat does (#2014).
  const drivenInFocus =
    focusedOn?.kind === "view" && isBrowser(focusedOn.view) && isDriven(focusedOn.view.key);
  const offers: Offer[] = [];

  // A chat starts through the picker, which is the only path ADR 0022 admits. The palette
  // opens that question; it never answers it. **The chat opens by the one rule** (#5289,
  // `tabs.opensAt`): it fills an empty pane or gets a tab of its own, and replaces nothing.
  // **The strip's `+`** (#4758; spec story 13): a tab with one empty pane, which New chat then
  // fills. "New tab" still means a tab, and its list calls it Empty tab (#5292).
  offers.push({ ...can("tab.new", SAID.newTab, { verb: "tab.new" }), plus: EMPTY_TAB_ON_PLUS });
  offers.push({ ...can("chat.new", SAID.newChat, { verb: "chat.new" }), plus: PLUS_STARTS });

  // **Beside it, and never inside the picker** (SI-5). A shell runs no harness, so there is no
  // profile to pick and nothing for ADR 0022 to ask. It is still a chat to the core — a session
  // with a number, recorded and put back — which is why it opens like one (#5289).
  offers.push({
    ...can("shell.new", "New shell", { verb: "newShell" }),
    note: `Your own shell, with no harness, in an empty pane or a new tab. ${SHELL_KEY_SAID}.`,
    plus: PLUS_STARTS,
  });

  // A browser purlis runs and you watch in a tab (#2012): it never opens as a window of its own.
  // It goes to an address you type in its tab (#2176).
  offers.push({
    ...can("browser.new", "New browser", { verb: "newBrowser" }),
    note: "A browser purlis runs, shown live in a tab of its own, going where you type.",
    plus: PLUS_VIEWS,
  });

  // **Always available, and available with nothing open.** ADR 0041 item 5: ADR 0035
  // shows what a project contributes in the dialog and nothing shows it afterwards, so the
  // surface every later trust decision is read on is the one that lists what is in force NOW.
  // It is about the machine and not about a project, which is why it does not wait for one.
  offers.push({
    ...can("extensions.show", "Extensions…", { verb: "showExtensions" }),
    plus: PLUS_VIEWS,
  });

  // **Search in files** (FM-8, #1137): the Search view ⌘⇧F shows on the left (#1676), searching
  // as narrow as the focus — the branch nearest the operator, else the workspace in front, else
  // the project. The key is said on the row, so the palette is where it is learned. It is the
  // Search view's palette row: the views' rows below leave Search out rather than say it twice.
  {
    const ask = searchFromFocus(
      now.branch,
      now.focused === undefined || now.focused === OUTSIDE ? undefined : now.focused,
    );
    offers.push(
      now.plane === undefined
        ? cannot(
            SEARCH_ID,
            "Search in files",
            "No project is open, so there are no files to search.",
          )
        : {
            ...can(SEARCH_ID, "Search in files", { verb: "showSideView", view: "search" }),
            note: `Every file of ${searchedSaid(ask)}, in the Search view. ${SEARCH_KEY_SAID}.`,
          },
    );
  }

  // **Each side's views, and the sides themselves** (#1673, #1678, B-10): every view is a row,
  // with its key said where it has one, so the palette is where the keys are learned — as
  // Search's is. An extension's panel is a view too, by the name it declared. Search's row is
  // *Search in files*, above (#1676), so it is not said twice.
  for (const view of Object.keys(VIEWS) as OwnViewId[]) {
    if (view === "search") continue;
    // Behind the Skill studio's preview (#3266): no row while the view is drawn nowhere.
    if (view === "skills" && now.skillStudio !== true) continue;
    const key = SIDE_KEYS_SAID[view];
    offers.push({
      ...can(sideViewId(view), `Show the ${VIEWS[view].name} view`, { verb: "showSideView", view }),
      note: key === undefined ? VIEW_NOTES[view] : `${VIEW_NOTES[view]} ${key}.`,
    });
  }
  for (const { view, name } of now.sidePanels ?? []) {
    offers.push({
      ...can(sideViewId(view), `Show the ${name} view`, { verb: "showSideView", view }),
      note: "An extension's panel, on the right.",
    });
  }
  offers.push({
    ...can(
      TOGGLE_NAVIGATION_ID,
      now.away?.includes("navigation")
        ? "Bring the Navigation region back"
        : "Put the Navigation region away",
      { verb: "toggleRegion", region: "navigation" },
    ),
    note: `${sideSaid(now.places, ["navigation"], "The Chats, Explorer and Search views", "on the left")} ${SIDE_KEYS_SAID.navigation}.`,
  });
  offers.push({
    ...can(
      TOGGLE_ATTENTION_ID,
      now.away?.includes("aside")
        ? "Bring the Attention region back"
        : "Put the Attention region away",
      { verb: "toggleRegion", region: "aside" },
    ),
    note: `${sideSaid(now.places, ["aside"], RIGHT_VIEWS_SAID, "on the right")} ${SIDE_KEYS_SAID.aside}.`,
  });
  // **The Panel** (#1737, P-6): ⌘J's row, whole, as the key shows and hides it whole.
  offers.push({
    ...can(TOGGLE_PANEL_ID, now.away?.includes("panel") ? "Show the panel" : "Hide the panel", {
      verb: "toggleRegion",
      region: "panel",
    }),
    note: `The Panel under the sidebars and the editor: ${halfSaid(now.places, "panel-left", "Repos and Changes")} in its left half, ${halfSaid(now.places, "panel-right", "Memory, Todos and Sessions")} in its right. ${SIDE_KEYS_SAID.panel}.`,
  });
  // **Each view's move** (#1752, P-3): the row its icon's menu has, named for the view, so the
  // palette moves a view as VS Code's does. None for the Inbox, which is pinned (P-4).
  for (const { view, name, to } of now.places ?? []) {
    if (to === undefined) continue;
    offers.push({
      ...can(
        `view.move:${view}`,
        `Move ${name} to the ${to === "panel" ? "panel" : "sidebar"}`,
        { verb: "moveView", view, to },
        name,
      ),
      note:
        to === "panel"
          ? "Into its side's half of the Panel, open there."
          : "Back to its side's sidebar, open there.",
    });
  }
  // **F6 and Shift+F6** (#1751, P-13): the keyboard from region to region, with the keys said.
  offers.push({
    ...can("view.region:next", "Focus the next region", { verb: "focusRegion", back: false }),
    note: `The left sidebar, the editor, the right sidebar, then each half of the Panel. ${SIDE_KEYS_SAID.next}.`,
  });
  offers.push({
    ...can("view.region:previous", "Focus the previous region", {
      verb: "focusRegion",
      back: true,
    }),
    note: `The same regions, the other way round. ${SIDE_KEYS_SAID.previous}.`,
  });
  // **Focus mode** (#2921, N32): one row whose words say what pressing it does now, as each
  // region's do; and **the keyboard shortcuts**, the key registry's cheat sheet in a tab of its
  // own (N25). Their keys are drawn on the rows from the registry.
  // **Focus this pane** (#4765): in a split it zooms the focused pane and the same row brings
  // the split back; in a one-pane tab it is focus mode, which, once on, it leaves first.
  const zooms = now.focusMode !== true && isSplit(now.tabs, front?.id);
  const zoomed = zooms && front !== undefined && zoomedOf(now.tabs, front.id) !== undefined;
  const [focusTitle, focusVerb, focusNote]: [string, Does, string] = zooms
    ? zoomed
      ? [
          "Back to the split",
          { verb: "zoomPane" },
          "Every pane of this tab drawn again, as it was.",
        ]
      : [
          FOCUS_THIS_PANE,
          { verb: "zoomPane" },
          "This pane fills the tab for now, and the others keep running.",
        ]
    : now.focusMode === true
      ? [
          "Leave focus mode",
          { verb: "toggleFocusMode" },
          "The rail, the bars and the panels back where they were.",
        ]
      : [
          FOCUS_THIS_PANE,
          { verb: "toggleFocusMode" },
          "The rail, the bars and the panels hidden: the work alone.",
        ];
  offers.push({
    ...can(FOCUS_MODE_ID, focusTitle, focusVerb),
    note: `${focusNote} ${FOCUS_KEY_SAID}.`,
  });
  offers.push({
    ...can(SHORTCUTS_ID, "Keyboard shortcuts", {
      verb: "openView",
      view: SHORTCUTS_VIEW,
      title: SHORTCUTS_TITLE,
    }),
    note: `Every key the window answers, where it applies. ${SHORTCUTS_KEY_SAID}.`,
    plus: PLUS_VIEWS,
  });

  // **Screen-reader mode** (DS-6, #629): one row whose words say what pressing it does now.
  // It needs no chat in front: it is every terminal's, the ones up now and every one after.
  {
    const on = now.screenReader ?? screenReaderMode();
    offers.push({
      ...can(SCREEN_READER_ID, `Turn screen-reader mode ${on ? "off" : "on"}`, {
        verb: "screenReader",
        on: !on,
      }),
      note: "Every chat's terminal keeps rows a screen reader can read. Kept for the next launch.",
    });
  }

  // **Quiet now** (#6017, ADR 0121 decision 13): one row whose words say what pressing it does
  // now, as the switch at the top of Asks does.
  {
    const on = now.quietNow ?? quietNow().by_hand;
    offers.push({
      ...can(QUIET_NOW_ID, on ? "End Quiet now" : QUIET_NOW, { verb: "quietNow", on: !on }),
      note: on
        ? "Notifications come again, and what waited is summed up at the top of Asks."
        : "Notifications wait until you end it. The ✋ still counts.",
    });
  }

  // **A harness's card with no chat open** (HP-19, #1134): one row per harness the project
  // has, opening its card tab as a chat's header button does.
  for (const card of now.harnesses ?? []) {
    offers.push({
      ...can(
        harnessCardId(card.name),
        card.label,
        { verb: "openView", view: harnessCardView(card.name), title: card.label },
        card.title,
      ),
      note: `What a chat on ${card.title} can and cannot do in this project, in a tab of its own.`,
    });
  }

  for (const [id, onTab, title, direction] of [
    ["pane.split.right", "tab.split.right", "Split right", "row"],
    ["pane.split.down", "tab.split.down", "Split down", "column"],
  ] as const) {
    const refused = splitRefused(now.paneRoom, direction);
    offers.push(
      !front
        ? cannot(id, title, "No chat is in front, so there is no pane to split.")
        : refused !== undefined
          ? cannot(id, title, refused)
          : can(id, title, { verb: "split", direction }),
    );
    // **A view alone in its tab has no controls over its content** (#5318), so its splits are its
    // tab's menu's too. The menu's alone: the palette has the rows above, for the pane in front.
    for (const tab of now.tabs.order) {
      if (!hasOnePane(now.tabs, tab) || contentsOf(now.tabs, tab)[0].content.kind !== "view")
        continue;
      const row = `${onTab}:${tab}`;
      // The room is the focused pane's in front, which says nothing of a tab behind it.
      const noRoom = tab === now.tabs.inFront ? refused : undefined;
      offers.push({
        ...(noRoom !== undefined
          ? cannot(row, title, noRoom)
          : can(row, title, { verb: "splitTab", tab, direction })),
        menuOnly: true,
      });
    }
  }

  // The key the palette claimed, handed back. Not destructive and not below the line: it is
  // how an operator whose harness binds `F2` types `F2` at all (charter-app#47).
  const sendKey = drivenInFocus
    ? `Send ${PASS_THROUGH_KEY} to the page you are driving`
    : `Send ${PASS_THROUGH_KEY} to the chat in front`;
  offers.push(
    chatInFocus || drivenInFocus
      ? can(PASS_THROUGH_ID, sendKey, { verb: "sendKey", key: PASS_THROUGH_KEY })
      : cannot(
          PASS_THROUGH_ID,
          sendKey,
          front === undefined
            ? "No chat is in front, so there is nowhere to send it."
            : focusedOn?.kind === "empty"
              ? "The pane in focus shows nothing, so there is nowhere to send it."
              : "The pane in focus shows a view, not a chat, so there is nowhere to send it.",
        ),
  );

  // The needs-you queue, as rows. The first row is always here so it can be browsed to on a
  // quiet plane, and says so rather than going missing.
  //
  // **And it says only as much as charter knows.** A harness that cannot report everything —
  // a Codex chat stopped mid-turn for an approval says nothing (charter-app#52) — makes
  // "Nothing needs you." a claim charter cannot stand behind, so the reason hedges instead.
  const [oldest] = now.needsYou;
  offers.push(
    oldest === undefined
      ? cannot("needs.next", "Show the chat that needs you", nothingSaidSoFar(now.quiet ?? []))
      : can("needs.next", "Show the chat that needs you", { verb: "showChat", session: oldest }),
  );
  offers.push(
    ...needsYouRows(
      now.needsYou,
      now.nameOf,
      now.tabs,
      now.reportsTo,
      now.refusedIn,
      now.neededFor,
      (session) => (now.listed ?? []).some((chat) => chat.session === session),
      now.stoppedBelow,
    ),
  );
  offers.push(...stoppedRows(now.stopped ?? {}, now.needsYou, now.nameOf, now.tabs));

  const pinned = now.pinned ?? { workspaces: [], projects: [] };

  for (const tab of now.tabs.order) {
    const name = tabNameOf(now.tabs.byId[tab]);
    const title = `Switch to tab ${name}`;
    // Found by the number of the chat it shows (#6213), as its tooltip says it (#6212).
    const chat = chatShownBy(now.tabs, tab);
    const row =
      tab === now.tabs.inFront
        ? cannot(`tab.select:${tab}`, title, "It is already in front.", name)
        : can(`tab.select:${tab}`, title, { verb: "selectTab", tab }, name);
    offers.push(chat === undefined ? row : { ...row, chat });
  }

  // **Rename…** (#5343): a tab's own, which its dialog says the meaning of: the chat of a tab
  // that holds one, or the tab alone. A view's tab has none: it says the view's own name. On a
  // tab's menu, a double-click on it and F2 on it; the palette lists a split tab's in front.
  for (const tab of now.tabs.order) {
    const renames = renameOf(now.tabs, tab);
    if (renames === undefined) continue;
    const name = tabNameOf(now.tabs.byId[tab]);
    const split = renames.kind === "tab";
    // A tab with one chat renames the chat, and says so: the palette has that chat's own row,
    // so this one is the tab's menu's, its double-click's and its F2's alone.
    const title = split ? `Rename tab ${name}…` : `Rename chat ${name}…`;
    offers.push({
      ...can(tabRenameId(tab), title, { verb: "renameTab", tab, split }, name),
      ...(tab !== now.tabs.inFront || !split ? { menuOnly: true as const } : {}),
    });
  }

  // **Pinning is here and not on the tab**, which is the whole of its surface. A `📌` on
  // fifty tabs is fifty more controls on the one strip that already breaks at fifty, and a
  // pin is a deliberate, occasional act — which is what the palette is for. What a pinned
  // thing gets on its strip is a mark, and pressing the mark runs this same row.
  for (const tab of now.tabs.order) {
    const name = tabNameOf(now.tabs.byId[tab]);
    // **The one pin is the tab's** (#4762, #4935): its own, whatever its panes hold, so a tab
    // whose only pane is empty is pinned as any other.
    const held = now.tabs.byId[tab].pinned === true;
    offers.push({
      ...can(
        `tab.pin:${tab}`,
        `${held ? "Unpin" : "Pin"} tab ${name}`,
        { verb: "pinTab", tab, pinned: !held },
        name,
      ),
      note: held ? UNPIN_NOTE : PIN_NOTE,
    });
  }

  // **Tile all** (#4765): one row per tab, as Pin tab's, so the tab menu of a tab behind has its
  // own; it evens only that tab's panes, and a tab of one pane has nothing to even.
  for (const tab of now.tabs.order) {
    const name = tabNameOf(now.tabs.byId[tab]);
    const id = tileAllId(tab);
    const title = `Tile all in ${name}`;
    offers.push(
      canTileAll(now.tabs, tab)
        ? {
            ...can(id, title, { verb: "tileAll", tab }, name),
            note: "Its panes, evened into a grid in reading order. Undo puts them back.",
          }
        : cannot(id, title, ONE_PANE_TO_TILE, name),
    );
  }

  // **Move to new window and Move to window ▸** (#4768, ruled on #4701): a tab, or the focused
  // pane, into another window of the project as a tab of its own there. One set per tab, as Pin
  // tab's, so a tab's menu has its own; the palette lists the tab in front's. Nothing ends.
  const windows = now.otherWindows ?? [];
  for (const tab of now.tabs.order) {
    const name = tabNameOf(now.tabs.byId[tab]);
    const behind = tab !== now.tabs.inFront ? { menuOnly: true as const } : {};
    const holds = contentsOf(now.tabs, tab).some(
      (one) => one.content.kind === "session" || one.content.kind === "view",
    );
    const move = (id: string, title: string, to: number | null): Offer =>
      holds
        ? can(id, title, { verb: "moveToWindow", tab, pane: false, to }, name)
        : cannot(id, title, EMPTY_TAB_STAYS, name);
    offers.push({
      ...move(toNewWindowId(tab), `Move tab ${name} to new window`, null),
      note: TO_WINDOW_NOTE,
      ...behind,
    });
    for (const to of windows)
      offers.push({
        ...move(toWindowId(tab, to), `Move tab ${name} to ${windowNamed(to)}`, to),
        ...behind,
      });
  }
  if (front !== undefined) {
    const content = contentsOf(now.tabs, front.id).find((one) => one.pane === front.focused);
    const movable = content?.content.kind === "session" || content?.content.kind === "view";
    const move = (id: string, title: string, to: number | null): Offer =>
      movable
        ? { ...can(id, title, { verb: "moveToWindow", tab: front.id, pane: true, to }) }
        : cannot(id, title, EMPTY_PANE_STAYS);
    offers.push({ ...move(PANE_TO_NEW_WINDOW, "Move this pane to new window", null) });
    for (const to of windows)
      offers.push(move(paneToWindowId(to), `Move this pane to ${windowNamed(to)}`, to));
  }

  // **Move…** (#4764): the keyboard's drag of a tab, from its right-click, onto the strip or
  // another tab's pane. The palette lists the tab in front's alone, as Close other tabs'.
  for (const tab of now.tabs.order) {
    const name = tabNameOf(now.tabs.byId[tab]);
    offers.push({
      ...can(
        moveToTabId(tab),
        `Move tab ${name}…`,
        { verb: "moveTo", source: { kind: "tab", tab } },
        name,
      ),
      note: MOVE_WITH_KEYS_NOTE,
      ...(tab === now.tabs.inFront ? {} : { menuOnly: true as const }),
    });
  }

  // **Undo** (#4763, #4765): the window's last layout change, while nothing has changed since.
  // Only while it can run, as the change it undoes was just made; its toast and ⌘Z run the same.
  if (canUndoLayout(now.tabs))
    offers.push({
      ...can(UNDO_LAYOUT_ID, "Undo the last layout change", { verb: "undoLayout" }),
      note: "The panes back where they were before.",
    });

  offers.push(...chatRows(now));

  // **A preview tab can be kept** (SI-9b, ADR 0065 Q1): the next single click on a memory then
  // previews in a tab of its own. A double-click on the tab runs this same row, as VS Code's
  // does; a kept tab has nothing to keep, so it has no row.
  for (const tab of now.tabs.order) {
    const lead = contentsOf(now.tabs, tab)[0]?.content;
    if (lead?.kind !== "view" || !lead.preview) continue;
    const name = tabNameOf(now.tabs.byId[tab]);
    offers.push({
      ...can(`tab.keep:${tab}`, `Keep tab ${name} open`, { verb: "keepTab", tab }, name),
      note: "The next memory you click opens in a tab of its own instead of replacing this one.",
    });
  }

  // The workspaces of this project, which is the axis the tmux frame had and the port lost
  // (ADR 0036). These rows are the workspace strip as well as palette rows — one place the
  // words and the availability are written down, the same rule the tab strip follows.
  for (const workspace of now.workspaces) {
    const [title, name] =
      workspace === OUTSIDE
        ? ["Focus the plane root", undefined]
        : [`Focus workspace ${workspace}`, workspace];
    offers.push(
      workspace === now.focused
        ? cannot(`workspace.focus:${workspace}`, title, "It is already focused.", name)
        : can(`workspace.focus:${workspace}`, title, { verb: "focusWorkspace", workspace }, name),
    );
    // **The plane root has a chat and a shell of its own, and nothing else** (SI-1): it is not
    // a workspace on the plane, so there is nothing on disk for a pin, its settings, a rename
    // or a delete to name. Its directory is the plane's, and a chat started there is told it
    // is in no workspace.
    if (workspace === OUTSIDE) {
      const noRoot = "The plane has not been read yet, so there is no root to start in.";
      offers.push(
        now.plane === undefined
          ? cannot("root.chat", "New chat at the project root", noRoot)
          : {
              ...can("root.chat", "New chat at the project root", {
                verb: "newChatIn",
                path: now.plane,
              }),
              note: "In no workspace: it looks after the project and names a workspace with -w.",
            },
        now.plane === undefined
          ? cannot(`shell.new:${OUTSIDE}`, "New shell at the project root", noRoot)
          : can(`shell.new:${OUTSIDE}`, "New shell at the project root", {
              verb: "newShell",
              workspace: OUTSIDE,
            }),
      );
      continue;
    }
    // A shell in this workspace's own directory, filed under it (SI-5): the workspace menu's
    // way to reach a terminal there without focusing it first.
    offers.push(
      can(
        `shell.new:${workspace}`,
        `New shell in ${workspace}`,
        { verb: "newShell", workspace },
        workspace,
      ),
    );
    const held = isPinned(pinned.workspaces, workspace);
    offers.push({
      ...can(
        `workspace.pin:${workspace}`,
        `${held ? "Unpin" : "Pin"} workspace ${workspace}`,
        { verb: "pinWorkspace", workspace, pinned: !held },
        workspace,
      ),
      note: held ? UNPIN_NOTE : PIN_NOTE,
    });
    // **Move left, Move right** (#3128): the keyboard's way to reorder the title bar's chips,
    // on a pin's menu only, while there are two pins or more to order. Places are counted among
    // the pins the plane still has, as the chips are drawn ({@link pinMoved}); at an end the row
    // says why, so the menu's rows never move under the person.
    const livePins = held ? pinned.workspaces.filter((name) => now.workspaces.includes(name)) : [];
    if (livePins.length > 1)
      for (const [by, prefix, title, end] of [
        [-1, PIN_LEFT, "Move left", "It is the first pin."],
        [1, PIN_RIGHT, "Move right", "It is the last pin."],
      ] as const) {
        const id = `${prefix}${workspace}`;
        offers.push({
          ...(pinMoved(livePins, workspace, by) === undefined
            ? cannot(id, title, end, workspace)
            : can(id, title, { verb: "moveWorkspacePin", workspace, by }, workspace)),
          note: `${workspace}: one place ${by < 0 ? "earlier" : "later"} among the pins, which moves the key that goes to it too.`,
          menuOnly: true,
        });
      }
    // Its settings (charter-app#280): Settings at this workspace's level (SE-20), told
    // apart by the name in the note, as `project.settings` rows are.
    offers.push({
      ...can(`workspace.settings:${workspace}`, "Workspace settings…", {
        verb: "openWorkspaceSettings",
        workspace,
      }),
      note: `${workspace}: Settings at its level — live, repos, extensions and appearance.`,
    });
    // Its chats' skills (#2767): the Skill studio on this workspace, behind the studio's flag.
    // The Skills row of its Settings level runs it.
    if (now.skillStudio)
      offers.push({
        ...can(
          `${SKILL_STUDIO_IN}${workspace}`,
          OPEN_SKILL_STUDIO,
          {
            verb: "openView",
            view: skillStudioView(inWorkspace(workspace)),
            title: SKILL_STUDIO_TITLE,
          },
          workspace,
        ),
        note: `${workspace}: every skill its chats get, and why any other is left out.`,
      });
    // Its Needs you (#3695): what its Skills summary's "need you" runs. Not a row of the palette
    // or a menu, which offer the studio itself.
    if (now.skillStudio)
      offers.push({
        ...can(`${SKILL_NEEDS_IN}${workspace}`, `Skills that need you in ${workspace}`, {
          verb: "openView",
          view: skillStudioAt(inWorkspace(workspace), "needs"),
          title: SKILL_STUDIO_TITLE,
        }),
        menuOnly: true,
      });
    // Its cross-repo changes (charter#470), for the workspace in front of the operator: a view
    // tab keyed by the workspace and filed on its strip, which asks the forge when it opens and
    // when its Refresh is pressed, never on a switch.
    if (workspace === now.focused) {
      offers.push({
        ...can(`workspace.changes:${workspace}`, "Open changes", {
          verb: "openView",
          view: changesView(workspace),
          title: changesTitle(workspace),
        }),
        note: `${workspace}: each cross-repo change, each member's request and its checks.`,
      });
    }
    // Its Work view (W6, #737), for the workspace in front of the operator: a view tab keyed by
    // the workspace and filed on its strip, which reads what the item cache already holds.
    if (workspace === now.focused) {
      offers.push({
        ...can(`workspace.work:${workspace}`, "Open work", {
          verb: "openView",
          view: workView(workspace),
          title: workTitle(workspace),
        }),
        note: `${workspace}: its repos' issues, and the chats working on each.`,
      });
    }
    // LIVE or LOCAL (charter-app#301): the row says which way it goes, and asks before it does.
    const live = now.live?.includes(workspace) ?? false;
    offers.push({
      ...can(
        `workspace.live:${workspace}`,
        live ? `Make ${workspace} local…` : `Make ${workspace} live…`,
        { verb: "switchLive", workspace },
        workspace,
      ),
      note: live
        ? "Stop publishing its charter, memory and todos with the project."
        : "Publish its charter, memory and todos with the project.",
    });
    // A new name (charter#367). It asks first, in a dialog that takes the name; the core
    // refuses a taken or invalid one, and a chat running in it, in its own words.
    offers.push({
      ...can(
        `workspace.rename:${workspace}`,
        `Rename workspace ${workspace}…`,
        { verb: "renameWorkspace", workspace },
        workspace,
      ),
      note: "Its folder, its branches' folders and everything that names it. Not while a chat runs in it.",
    });
  }

  // **A workspace can be made from here, and this is the only row that offers it.** The name
  // it takes is checked by the core and by nothing written here: `workspace_create` goes
  // through `wscmd::create`, which is `charter workspace create`, so the app and a terminal
  // refuse the same names with the same sentence. A second alphabet in the window would be a
  // second answer to what a workspace may be called.
  const newWorkspace = "New workspace…";
  offers.push(
    now.plane === undefined
      ? cannot(
          "workspace.create",
          newWorkspace,
          "purlis found no project, so there is nowhere to make a workspace.",
        )
      : can("workspace.create", newWorkspace, { verb: "createWorkspace" }),
  );

  // The projects this window holds. Switching between them is navigation and not a state
  // change — the project left behind keeps every chat it had running — so these sit up here
  // with the tabs and the workspaces. Letting go of one is below the line, with the tab
  // closes it is the bigger version of.
  const projects = projectRows(now.projects ?? [], now.plane, pinned.projects, now.split);
  offers.push(
    projects.open,
    projects.create,
    projects.switcher,
    ...projects.switchTo,
    ...projects.pin,
    ...projects.settings,
    ...projects.saving,
    ...projects.poolSetup,
    ...projects.window,
    ...projects.back,
  );
  // **Settings, beside the projects' own settings** (SE-16; charter-app#283 before it): it
  // opens at the focused level (SE-23, V89g) — the focused workspace's, else the project's, else
  // You, which is the machine's and not a project's, so the row is there with no project open
  // too, as `extensions.show` is. The app menu's Settings… (`⌘,`) runs the same verb.
  offers.push({
    ...can("settings.show", "Settings…", { verb: "showSettingsAtFocus" }),
    note: "At the workspace you are in, else the project, else this machine's.",
    plus: PLUS_VIEWS,
  });
  // **And the You level by name** (SE-23, D-SE23e as amended): Settings… lands on the focused
  // level, so this machine's own settings get a row of their own, there with or without a
  // project, as Settings… is.
  offers.push({
    ...can("settings.you", "Your settings…", { verb: "openYourSettings" }),
    note: "Your text sizes and your editor, on this machine.",
  });
  // **Add a pool…** (#2679): the way to this machine's first pool, there with or without a
  // project, as Your settings… is. A Docker pool is added in Pool setup where a project is in
  // front (#4484), else in its dialog; a cluster pool in its own dialog (#3292).
  offers.push({
    ...can("pool.add", "Add a pool…", { verb: "addDockerPool" }),
    note: "A runner on your Docker, set up step by step in Settings.",
  });
  offers.push({
    ...can("pool.add-cluster", "Add a cluster pool…", { verb: "addClusterPool" }),
    note: "A runner claimed in your team's cluster.",
  });
  // **Agent identity** (#4485): what a chat acts as on a forge, always one row away.
  offers.push({
    ...can(AGENT_IDENTITY_ID, AGENT_IDENTITY_TITLE, {
      verb: "openView",
      view: AGENT_IDENTITY_VIEW,
      title: AGENT_IDENTITY_TITLE,
    }),
    note: "What chats act as on GitHub. Your own sign-in never reaches a chat.",
    plus: PLUS_VIEWS,
  });
  // **GitLab access** (#1349): the token a chat's glab is handed, where your own sign-in is held back.
  offers.push({
    ...can(GITLAB_ACCESS_ID, GITLAB_ACCESS_TITLE, {
      verb: "openView",
      view: GITLAB_ACCESS_VIEW,
      title: GITLAB_ACCESS_TITLE,
    }),
    note: "What chats use on GitLab. Your own glab sign-in never reaches a chat.",
  });
  // **Devices** (#2052): this machine and every runner it keeps, offered once it keeps a pool,
  // so nothing about runners shows before the first is added (spec #2041 story 6).
  if (anyPoolKept())
    offers.push({
      ...can(DEVICES_ID, DEVICES_TITLE, {
        verb: "openView",
        view: DEVICES_VIEW,
        title: DEVICES_TITLE,
      }),
      note: "This machine and each runner, with the chats and browsers on it and each pool's use.",
      plus: PLUS_VIEWS,
    });
  offers.push(
    ...settingsGroupRows(
      now.plane,
      now.focused === OUTSIDE ? undefined : now.focused,
      now.skillStudio ?? false,
    ),
  );
  offers.push(...profilePageRows(now.plane, now.profiles));

  // **A finished task's Merge… and Discard branch…, on its row's menu** (#1534): for a task
  // that worked on a branch purlis cut for it. Each opens the task's Changes tab's own
  // question, which reads what the core says now; nothing is merged or discarded until it is
  // answered, and a merge the core would refuse is said instead. In the row's menu only
  // (D-1534-5): the Changes tab and the Dispatches row are where the palette's keyboard has them.
  for (const tasks of now.finished?.values() ?? [])
    for (const task of tasks) {
      if (task.branch === null || task.waits !== null) continue;
      offers.push({
        ...can(taskMergeId(task.id), "Merge…", { verb: "taskBranch", id: task.id, act: "merge" }),
        note: `Merge ${task.branch}, the branch of ${task.name}, into the branch it was cut from.`,
        menuOnly: true,
      });
      offers.push({
        ...can(taskDiscardId(task.id), "Discard branch…", {
          verb: "taskBranch",
          id: task.id,
          act: "discard",
        }),
        note: `Discard the folder of ${task.branch}, the branch of ${task.name}.`,
        menuOnly: true,
      });
    }

  // **Read again, while a read of the focused workspace stands refused** (#1244). ADR 0038 keeps
  // the bottom region unpressable, so its refusals had their way out only on the explorer's
  // Notices; with the explorer hidden there was nothing to press. The row is the explorer's own
  // Read again, and it exists only while there is something to read again (D-1244-2), as the
  // discard row exists only while a removal stands refused.
  if (now.readRefused === true && now.focused !== undefined && now.focused !== OUTSIDE)
    offers.push({
      ...can(READ_AGAIN, "Read the workspace again", { verb: "readAgain" }),
      note: `What purlis could not read in ${now.focused} is asked again.`,
    });

  // **The plane's personas, one row each** (charter-app#174). What the row opens is the
  // persona's view — its own tab — which is how the persona rows get a menu without a second
  // list being invented for them, and how a persona is reachable from the palette.
  //
  // **It opens the persona's own tab** — the operator's ruling of 2026-09-23, *"Its own tab"* —
  // which is charter's first built-in view, and the same verb an extension's view is opened by.
  //
  // **And a persona can be made, opened for editing and deleted from here (SI-3).** Making and
  // deleting are `charter persona create` and `remove`, through the core, so the window refuses
  // what a terminal refuses. Editing is the operator's own editor on the persona's `persona.md`:
  // a charter is prose, and charter draws no editor for it.
  const personaPlane = "purlis found no project, so there is nowhere to keep a persona.";
  offers.push(
    now.plane === undefined
      ? cannot("persona.create", "New persona…", personaPlane)
      : {
          ...can("persona.create", "New persona…", { verb: "createPersona" }),
          note: "Written as a draft in personas/<name>/persona.md, for you to finish in your editor.",
        },
  );
  for (const persona of now.personas ?? []) {
    offers.push(
      can(
        `persona.show:${persona}`,
        `Show what ${persona} is`,
        { verb: "openView", view: { from: null, view: "persona", key: persona }, title: persona },
        persona,
      ),
      {
        ...can(
          `persona.edit:${persona}`,
          `Edit ${persona}'s persona.md`,
          { verb: "editPersona", persona },
          persona,
        ),
        note: "Opens it in your editor — whatever your system opens a .md file with.",
      },
      {
        ...can(
          `persona.profile:${persona}`,
          `Set ${persona}'s profile…`,
          { verb: "setPersonaProfile", persona },
          persona,
        ),
        note: "The harness profile its chats start on: one of the project's profiles, or none.",
      },
    );
    // Its skills (#2768): the Skill studio on a chat as this persona, behind the studio's flag.
    // Every row of its page's Skills section runs it.
    if (now.skillStudio)
      offers.push({
        ...can(
          skillStudioAs(persona),
          OPEN_SKILL_STUDIO,
          {
            verb: "openView",
            view: skillStudioView(asPersona(persona)),
            title: SKILL_STUDIO_TITLE,
          },
          persona,
        ),
        note: `${persona}: every skill its chats get in any workspace, and why any other is left out.`,
      });
    // Its Needs you (#3695): what its page's "need you" row runs.
    if (now.skillStudio)
      offers.push({
        ...can(skillNeedsAs(persona), `Skills that need you as ${persona}`, {
          verb: "openView",
          view: skillStudioAt(asPersona(persona), "needs"),
          title: SKILL_STUDIO_TITLE,
        }),
        menuOnly: true,
      });
  }

  // **A new memory, in each store the window lists** (SI-9c, ADR 0065 Q9): the focused
  // workspace's journal, each persona's, and the shared store. The `+` on each memory list's
  // heading is this row, so the heading and the palette cannot disagree. Every one needs a
  // plane; a workspace's needs a workspace focused — the plane root has no journal (SI-1).
  // And the shared store's own list, which the Personas panel's "shared" row opens (Q6).
  if (now.plane !== undefined) {
    const made = (scope: MemoryScope, title: string, note: string): Offer => ({
      ...can(`memory.new:${scopeKey(scope)}`, title, { verb: "newMemory", scope }),
      note,
    });
    // **And each store's archive, in a tab of its own** (KN-4, D6): what Delete moved out of
    // it, to read and restore. The archive's button on each memory list's heading is this row.
    const archive = (scope: MemoryScope): Offer => ({
      // A verb for the row and the heading's button, which is a glyph alone; the tab it opens
      // is named for what it holds.
      ...can(`memory.archived:${scopeKey(scope)}`, `Open ${archiveWhere(scope)}`, {
        verb: "openView",
        view: archiveView(scope),
        title: archiveTitle(scope),
      }),
      note: `What was deleted from ${memoryOf(scope)}, to read and restore.`,
    });
    if (now.focused !== undefined && now.focused !== OUTSIDE) {
      const journal: MemoryScope = { kind: "workspace", name: now.focused };
      offers.push(
        made(
          journal,
          `New memory in ${now.focused}…`,
          `Recorded in ${now.focused}'s journal, as \`purlis workspace remember\` records one.`,
        ),
        archive(journal),
      );
    }
    for (const persona of now.personas ?? []) {
      const own: MemoryScope = { kind: "persona", name: persona };
      offers.push(
        made(
          own,
          `New memory for ${persona}…`,
          `Kept in personas/${persona}/memory/, as \`purlis persona remember\` keeps one.`,
        ),
        archive(own),
      );
    }
    offers.push(
      made(
        { kind: "shared" },
        "New shared memory…",
        "Kept in personas/_shared/memory/, which every persona reads.",
      ),
      archive({ kind: "shared" }),
      {
        ...can("memory.shared", "Open shared memory", {
          verb: "openView",
          view: SHARED_MEMORY_VIEW,
          title: SHARED_MEMORY_TITLE,
        }),
        note: "What every persona in this project reads, in a tab of its own.",
        plus: { group: "view", said: "Shared memory" },
      },
    );
    // **The project's dispatches, in a tab of their own** (#1452): every dispatch its chats
    // made, with who asked, which persona, the outcome and the cost. The Sessions panel's
    // heading draws this row as a button.
    offers.push({
      ...can(DISPATCHES_SHOW, "Open dispatches", {
        verb: "openView",
        view: DISPATCHES_VIEW,
        title: DISPATCHES_TITLE,
      }),
      note: "The work this project's chats handed to other chats, in a tab of its own.",
      plus: { group: "view", said: "Dispatches" },
    });
    // **Every browser, live, in a tab of its own** (#2027): the Browsers grid, with the
    // Inbox's scope switch. The Chats view's heading draws this row as a button while the
    // project has a browser.
    offers.push({
      ...can(BROWSERS_SHOW, "Open browsers", {
        verb: "openView",
        view: BROWSERS_GRID_VIEW,
        title: BROWSERS_GRID_TITLE,
      }),
      note: "Every browser, live, in a tab of its own: this project's, a workspace's or every project's.",
      plus: { group: "view", said: "Browsers" },
    });
    if (now.skillStudio)
      offers.push({
        ...can(SKILL_STUDIO_SHOW, OPEN_SKILL_STUDIO, {
          verb: "openView",
          view: SKILL_STUDIO_VIEW,
          title: SKILL_STUDIO_TITLE,
        }),
        note: "Every skill this project's chats get, and why any other is left out.",
        plus: { group: "view", said: "Skill studio" },
      });
  }

  // **Curation actions (ADR 0061)**: one row per action a workspace, a persona or the plane is
  // offered, named `Curate <subject>: <label>`, and one row that cannot run per action the core
  // left out — never dropped silently. Above the line: an action opens a chat and types a
  // prompt, and nothing runs until the operator reads it and presses Enter.
  for (const subject of now.curations?.subjects ?? []) {
    offers.push(...curationRows(subject, now.curations?.cannot ?? null));
  }

  // **The plane's vaults, one row each, and each opens that vault's own tab** (charter-app#235)
  // — the row the Vaults panel runs when one of its rows is pressed, and the one the picker
  // runs. Then the picker itself, which is how "open a vault" is found by those words when the
  // name is not known, and the way to make one. Both need a plane; the picker needs a vault.
  const vaults = now.vaults ?? [];
  for (const vault of vaults) {
    offers.push(
      can(
        `vault.open:${vault}`,
        `Open vault ${vault}`,
        { verb: "openView", view: { from: null, view: "vault", key: vault }, title: vault },
        vault,
      ),
    );
  }
  const noVaultPlane = "purlis found no project, so there are no vaults to reach.";
  offers.push(
    now.plane === undefined
      ? cannot("vault.pick", "Open vault…", noVaultPlane)
      : vaults.length === 0
        ? cannot(
            "vault.pick",
            "Open vault…",
            "This project has no vaults yet. New vault… makes one.",
          )
        : can("vault.pick", "Open vault…", { verb: "pickVault" }),
    now.plane === undefined
      ? cannot("vault.create", "New vault…", noVaultPlane)
      : {
          ...can("vault.create", "New vault…", { verb: "createVault" }),
          note: "Kept in your system's credential store unless you choose another provider.",
        },
  );
  // **The focused workspace's open todos: closing one is above the line** (SI-3). It keeps a
  // trace — the journal records it before the todo goes — so it is not a loss. It names the
  // workspace it writes to, because that is the question a row about a todo has to answer.
  if (now.focused !== undefined && now.focused !== OUTSIDE) {
    for (const todo of now.todos ?? []) {
      // **Open it as a view tab** (#1214): the row the Todos panel's row runs, filed on the
      // focused workspace's strip, whose todo it is. A second open brings that tab forward.
      offers.push({
        ...can(
          todoOpenId(todo.slug),
          `Open todo: ${todo.title}`,
          {
            verb: "openView",
            view: todoView({ workspace: now.focused, slug: todo.slug }),
            title: todo.title,
          },
          todo.title,
        ),
        note: `${now.focused}'s todo, in a tab of its own.`,
      });
      offers.push({
        ...can(
          `todo.done:${todo.slug}`,
          `Mark done: ${todo.title}`,
          { verb: "closeTodo", workspace: now.focused, slug: todo.slug },
          todo.title,
        ),
        note: `Marks it done in ${now.focused}; the workspace's journal records it, and it stays, struck through, to reopen.`,
      });
    }
    // **A done todo stays** (ADR 0106, R131): unticking its box reopens it as it was.
    for (const todo of now.doneTodos ?? []) {
      offers.push({
        ...can(
          todoReopenId(todo.slug),
          `Reopen todo: ${todo.title}`,
          { verb: "reopenTodo", workspace: now.focused, slug: todo.slug },
          todo.title,
        ),
        note: `Opens it again in ${now.focused}, as it was.`,
      });
    }
  }
  // **The project's chats' browsers** (#2022): a chat's is pinned or unpinned; a pinned one
  // whose chat has closed is the workspace's, handed to an open chat or stopped.
  // **A chat's browser timeline** (#2017): one row for each chat a browser is listed under.
  const timelines = new Set<number>();
  for (const one of now.browsers ?? []) {
    // None for a chat with no id, which keeps no timeline.
    if (one.kept || one.chatId === null || timelines.has(one.session)) continue;
    timelines.add(one.session);
    offers.push({
      ...can(
        browserTimelineId(one.session),
        `Browser timeline of ${one.chat}`,
        { verb: "openBrowserTimeline", chat: one.chatId, name: one.chat },
        one.chat,
      ),
      note: "What its agent did in its browsers, with the screenshots it took. Kept on this device until the chat closes.",
    });
  }
  for (const one of now.browsers ?? []) {
    const of = `browser ${one.name} of ${one.chat}`;
    if (!one.kept) {
      offers.push({
        ...can(
          browserPinId(one.program),
          one.pinned ? `Unpin ${of}` : `Pin ${of}`,
          { verb: "pinBrowser", program: one.program, session: one.session, pinned: !one.pinned },
          of,
        ),
        note: one.pinned
          ? "It ends with its chat again."
          : "It outlives its chat, until you stop it, Stop all ends it, or purlis quits.",
      });
      continue;
    }
    for (const to of now.listed ?? []) {
      const name = now.nameOf(to.session);
      offers.push({
        ...can(
          browserHandId(one.program, to.session),
          one.login === null
            ? `Hand ${of} to ${name}`
            : `Hand ${of}, signed in with ${one.login}, to ${name}`,
          { verb: "handBrowser", program: one.program, session: to.session },
          of,
        ),
        note: `${name}'s browser tools use it from its next browser call, on the page it shows now.`,
      });
    }
    offers.push({
      ...can(
        browserStopId(one.program),
        `Stop ${of}`,
        { verb: "stopBrowser", program: one.program },
        of,
      ),
      note: "Ends it, and everything it held.",
    });
  }

  // **Every open memory tab's own rows** (SI-9b): its heading's Edit and Delete are these, so
  // they are about THAT memory whichever place is in front. A new memory's tab has nothing yet
  // to edit or delete, and no rows.
  const memories = new Set<string>();
  for (const id of now.tabs.order) {
    for (const { content } of contentsOf(now.tabs, id)) {
      if (content.kind !== "view" || content.view.from !== null) continue;
      if (content.view.view !== MEMORY_VIEW || memories.has(content.view.key)) continue;
      const ref = memoryRefOf(content.view.key);
      if (ref === undefined || ref.slug === DRAFT) continue;
      memories.add(content.view.key);
      offers.push(
        ...memoryOffers(ref, now.tabs.byId[id]?.name ?? ref.slug, now.memoryStores, now.live),
      );
    }
  }

  // **And every open record tab's own Resume, whichever place is in front** (SI-8e). A record's
  // tab draws this row as its heading's button, so it is about THAT record: a tab left open on
  // another place's record, or on one the place in front no longer lists, still resumes it.
  // Where the place in front lists the record, its own row says more and stands in for this
  // one (`sessionOffers`, `withSessionRows`).
  const listed = new Set<string>();
  for (const id of now.tabs.order) {
    for (const { content } of contentsOf(now.tabs, id)) {
      if (content.kind !== "view" || content.view.from !== null) continue;
      if (content.view.view !== SESSION_VIEW || listed.has(content.view.key)) continue;
      listed.add(content.view.key);
      offers.push(
        resumeRow(
          content.view.key,
          sessionTitleOf(now.tabs.byId[id]?.name ?? content.view.key),
          "A new chat from this record — given its conversation back where it holds one — with the record in its briefing.",
        ),
      );
    }
  }
  // **The focused workspace's clones, three rows each** (charter-app#174, GL-1). A clone is
  // where a chat can start, one level up from a branch's folder: open a tab there, cut a new branch in
  // it, or pick it as where every new chat starts. The first is the ordinary `New tab`'s picker
  // aimed at the clone for that one tab; the second opens the New branch dialog; the third is
  // the explorer's pick. None writes anything by itself, so all three are above the line.
  for (const { repo, path } of now.clones ?? []) {
    // Its own folder's cockpit first, as a branch's is (#1152): the explorer narrowed to the
    // clone, which changes nothing, and has no Merge or Done (D-1152-3).
    offers.push(
      can(`clone.focus:${repo}`, `Focus on repo ${repo}`, { verb: "focusRepo", repo }, repo),
    );
    offers.push(
      can(`clone.chat:${repo}`, `New chat in ${repo}`, { verb: "newChatIn", path }, repo),
    );
    // The cut itself is a dialog away, so the row writes nothing either (GL-1).
    offers.push(
      can(`clone.branch:${repo}`, `New branch in ${repo}…`, { verb: "newBranch", repo }, repo),
    );
    const pick = `Start new chats in ${repo}`;
    offers.push(
      now.startsIn === path
        ? cannot(`clone.pick:${repo}`, pick, `New chats already start in ${repo}.`, repo)
        : can(`clone.pick:${repo}`, pick, { verb: "pickClone", repo, path }, repo),
    );
  }

  // **The repos the workspace names and nobody has cloned here, one row each, and one for all
  // of them** (#1215). Above the line: a clone adds a folder and touches nothing that is
  // there. A repo already being cloned says so instead of starting a second clone of itself.
  const workspace = now.focused;
  if (workspace !== undefined && workspace !== OUTSIDE) {
    const named = now.absent ?? [];
    const notNamed = now.failedNotNamed ?? [];
    const missing = [...named, ...notNamed];
    const busy = new Set(now.cloning ?? []);
    for (const repo of missing) {
      const title = `Clone ${repo}`;
      offers.push(
        busy.has(repo)
          ? cannot(cloneMissingId(repo), title, `${repo} is being cloned.`, repo)
          : {
              ...can(
                cloneMissingId(repo),
                title,
                { verb: "cloneMissing", workspace, repos: [repo] },
                repo,
              ),
              note: named.includes(repo)
                ? `${workspace} names it and it is not cloned on this machine.`
                : `Its clone into ${workspace} failed.`,
            },
      );
    }
    // **And the way to take each out of the workspace** (#1228). Below the line, in a menu: the
    // workspace stops naming it. It asks first, and a repo being cloned is not offered it —
    // that clone would land in a workspace that no longer names it.
    for (const repo of named) {
      const title = dropMembershipTitle(repo);
      offers.push(
        busy.has(repo)
          ? cannot(dropMembershipId(repo), title, `${repo} is being cloned.`, repo)
          : {
              ...can(
                dropMembershipId(repo),
                title,
                { verb: "askDropMembership", workspace, repo },
                repo,
              ),
              note: `${workspace} stops naming it. Nothing is deleted.`,
            },
      );
    }
    // **Nothing to take out where the workspace does not name it** (#4395): the row is this
    // window's alone, so it goes at once, with nothing to ask.
    for (const repo of notNamed)
      offers.push({
        ...can(
          forgetFailedCloneId(repo),
          `Dismiss ${repo}`,
          { verb: "forgetFailedClone", workspace, repo },
          repo,
        ),
        note: `${workspace} does not name it. Nothing was cloned.`,
      });
    // Listed while something is missing, like the per-repo rows: with every repo cloned there
    // is nothing for it to be about, and a greyed row in every palette query that shares its
    // letters would be noise, not a reason (D-1215-3).
    const idle = missing.filter((repo) => !busy.has(repo));
    const all = "Clone all missing repos";
    if (missing.length > 0)
      offers.push(
        idle.length === 0
          ? cannot(CLONE_ALL_ID, all, "Every missing repo is being cloned.")
          : can(CLONE_ALL_ID, all, { verb: "cloneMissing", workspace, repos: idle }),
      );
  }

  // **And every view an approved extension offers, one row each.** The personas panel's heading
  // draws the same views as buttons for a pointer; this is how a keyboard reaches them, and it
  // is the same verb. The extension's id is in the words, because what is in force is shown
  // after approval and not only at it (ADR 0041 item 5). The whole plane's view, never
  // one persona's — a persona's is opened from that persona's own tab.
  for (const view of now.views ?? []) {
    const ref: ViewRef = { from: view.extension, view: view.id, key: "" };
    offers.push({
      ...can(
        `view.open:${view.extension}/${view.id}`,
        `Open ${view.title} from ${view.extension}`,
        { verb: "openView", view: ref, title: view.title },
        view.title,
      ),
      // ⌥Enter opens it beside the focused pane (#4769).
      beside: { verb: "openViewBeside", view: ref, title: view.title },
    });
  }

  // **And every command an approved extension adds**, named with its name so where it came
  // from is on the row (charter-app#341). One that opens a view is the verb every view is opened
  // by; one that runs an action is the window's to ask about first.
  for (const command of now.commands ?? []) {
    const title = `${command.name}: ${command.title}`;
    const id = `ext.command:${command.extension}/${command.id}`;
    offers.push(
      command.does.kind === "open"
        ? {
            ...can(
              id,
              title,
              {
                verb: "openView",
                view: { from: command.extension, view: command.does.view, key: "" },
                title: command.does.title,
              },
              command.title,
            ),
            beside: {
              verb: "openViewBeside",
              view: { from: command.extension, view: command.does.view, key: "" },
              title: command.does.title,
            },
          }
        : can(
            id,
            title,
            {
              verb: "runAction",
              extension: command.extension,
              action: command.does.action,
              name: command.name,
            },
            command.title,
          ),
    );
  }

  // The chats inside the tab in front (#1487). Here, beside the other rows about what is in
  // front and above the line: none of them ends anything.
  offers.push(...tabChatRows(now));

  // **And one row per piece of the focused workspace** (charter-app#174). The explorer's rows
  // had no menu because the two rows above are about THE CHAT IN FRONT, and a piece nothing
  // is running in is not in front of anything. These name the piece, exactly as
  // `tab.close:<id>` names its tab and for the same reason: a destructive row whose target
  // the operator has to work out from somewhere else on the page is the defect, not the
  // feature. The merges are here, above the line; the removes are below with the rest.
  const pieces = now.pieces ?? [];
  const noPlane =
    now.plane === undefined ? "purlis found no project, so it cannot reach a branch." : undefined;
  for (const cut of pieces) {
    // The branch's cockpit first (FM-5): the explorer narrowed to it, which changes nothing.
    const focusOn = cut.branch ? `Focus on branch ${cut.branch}` : `Focus on folder ${cut.piece}`;
    offers.push(
      can(
        `worktree.focus:${idOf(cut)}`,
        focusOn,
        { verb: "focusBranch", cut },
        cut.branch || cut.piece,
      ),
    );
    // Reading first (RC-5): the piece's files, in the light editor. It reads and writes
    // nothing on disk until a file is picked, and then only reads.
    const browse = `Browse the files of ${cut.piece}`;
    offers.push(
      noPlane === undefined
        ? can(
            `worktree.files:${idOf(cut)}`,
            browse,
            { verb: "openView", view: pieceFilesView(cut), title: pieceFilesTitle(cut) },
            cut.piece,
          )
        : cannot(`worktree.files:${idOf(cut)}`, browse, noPlane, cut.piece),
    );
    // Of the branch, by its own name, which need not be the folder's; a folder git has on no
    // branch is named as a folder (#989). The name the row carries is the one it shows.
    const shown = cut.branch || cut.piece;
    // The branch's own folder, placed by the core (#1143): what its *Files* row offers too
    // (`fileRows` at the empty path), named here because the palette lists every branch's.
    const own = cut.branch ? `branch ${cut.branch}` : `folder ${cut.piece}`;
    for (const row of branchFolderRows(cut, own)) {
      offers.push(
        noPlane === undefined ? { ...row, name: shown } : cannot(row.id, row.title, noPlane, shown),
      );
    }
    const title = cut.branch
      ? `Merge branch ${cut.branch} into ${cut.repo}…`
      : `Merge folder ${cut.piece} into ${cut.repo}…`;
    offers.push(
      noPlane === undefined
        ? can(`worktree.merge:${idOf(cut)}`, title, { verb: "mergeWorktree", cut }, shown)
        : cannot(`worktree.merge:${idOf(cut)}`, title, noPlane, shown),
    );
    // Beside the merge, above the line: a declaration writes one line to the piece log and
    // touches neither the tree nor the branch (charter#368).
    const done = cut.branch ? `Mark branch ${cut.branch} done` : `Mark folder ${cut.piece} done`;
    offers.push(
      noPlane === undefined
        ? can(`worktree.done:${idOf(cut)}`, done, { verb: "declareWorktreeDone", cut }, shown)
        : cannot(`worktree.done:${idOf(cut)}`, done, noPlane, shown),
    );
  }

  // ----- destructive, and therefore last -----

  // A pane's close clears the pane and ends nothing, as a tab's does (#4756). On a tab's only
  // pane the tab's own close does the same, so there is one row for it and not two, as its head
  // has one × (#5318).
  const askedBy = now.askedBy ?? askedByOf(now.listed ?? []);
  if (front === undefined || !hasOnePane(now.tabs, front.id))
    offers.push(paneCloseOf(now.tabs, front?.focused, now.nameOf, askedBy, now.restoring));

  // **Close tab closes a layout and ends nothing** (#4756, spec #4750 story 18): its chats go
  // on in the sidebar, so nothing is asked and nothing is drawn in the danger colour. It used
  // to end them (charter-app#130), which is why the chat's own End… exists apart (#4753).
  for (const tab of now.tabs.order) {
    const name = tabNameOf(now.tabs.byId[tab]);
    const chats = panesOf(now.tabs, tab).length;
    // **A task's own tab has no close** (#1489, V100-38): the row its `−` runs sends the task
    // back to the Chats list, and ends nothing. The same id, so the tab's key, its menu
    // and its button all do the one thing a task's tab can do.
    const own = chatOf(now.tabs, tab);
    if (own !== undefined && askedBy(own) !== undefined) {
      offers.push({
        ...can(
          `tab.close:${tab}`,
          backTitle(now.nameOf(own)),
          { verb: "sendBack", session: own },
          name,
        ),
        note: BACK_NOTE,
      });
      continue;
    }
    const title = `Close ${name}`;
    // **A chat still restoring has no close yet** (`restoring.rs`): a tab taken away now would
    // leave the chat to start with nowhere to be drawn.
    if (panesOf(now.tabs, tab).some((one) => (now.restoring ?? []).includes(one.session))) {
      offers.push(cannot(`tab.close:${tab}`, title, RESTORING_HAS_NO_CLOSE, name));
      continue;
    }
    // **Nor does a tab a one-job program is in** (#4761): it would leave the program running
    // with no pane, no row and no End….
    if (holdsOneJob(now.tabs, tab)) {
      offers.push(cannot(`tab.close:${tab}`, title, ONE_JOB_IN_TAB, name));
      continue;
    }
    offers.push({
      ...can(`tab.close:${tab}`, title, { verb: "closeTab", tab }, name),
      ...(chats === 0 ? {} : { note: chats === 1 ? ONE_CHAT_GOES_ON : CHATS_GO_ON }),
    });
  }

  // **Close other tabs skips the pinned ones** (#4762): a pin is the operator saying a tab
  // stays. It closes each tab as that tab's own close would: their chats go on in the sidebar
  // (#4756), and the tasks in them go back to the Chats list. **On every tab's right-click**
  // (#4760, spec #4750 story 59), closing the tabs beside that one; **one row in the palette**,
  // the tab in front's (#4762): a row per tab there would be fifty more at fifty chats, all
  // saying the same verb, so the others are their menus' only.
  for (const tab of now.tabs.order) {
    const id = `tab.closeOthers:${tab}`;
    const title = "Close other tabs";
    const only = tab === now.tabs.inFront ? {} : { menuOnly: true as const };
    const closes = now.otherTabs?.(tab) ?? [];
    const restoring = (one: number) =>
      panesOf(now.tabs, one).some((pane) => (now.restoring ?? []).includes(pane.session));
    if (closes.length === 0) offers.push({ ...cannot(id, title, NO_OTHER_TAB), ...only });
    else if (closes.some(restoring))
      offers.push({ ...cannot(id, title, RESTORING_HAS_NO_CLOSE), ...only });
    else if (closes.some((one) => holdsOneJob(now.tabs, one)))
      offers.push({ ...cannot(id, title, ONE_JOB_IN_TAB), ...only });
    else offers.push({ ...can(id, title, { verb: "closeOtherTabs", tab, closes }), ...only });
  }

  // A chat ended on purpose has nothing left to stop (#5019), though the list read before its
  // end still names it.
  const endedHere = new Set(now.endedHere ?? []);
  offers.push(
    ...stopRows(
      (now.listed ?? []).filter((chat) => !endedHere.has(chat.session)),
      now.stopping ?? [],
    ),
  );
  offers.push(...taskEndRows(now.listed ?? [], now.stopping ?? []));
  offers.push(...taskRows(now.listed ?? []));
  offers.push(...tablessRows(now.listed ?? []));
  offers.push(...handedOffRows(now.listed ?? []));
  offers.push(...placeRows(now.tabs, now.listed ?? [], now.nameOf));
  offers.push(besideInFront(now.tabs, now.listed ?? [], now.nameOf));
  offers.push(...briefRows(now.listed ?? []));
  offers.push(...answerRows(now.listed ?? []));

  // Each chat's own branch folder goes from its list (#4851): below the line, with the rest.
  offers.push(...chatBranchRemoveRows(now));

  for (const cut of pieces) {
    // The folder goes and the branch stays (ADR 0072 §4), so the row names the folder.
    const title = `Remove folder ${cut.piece} in ${cut.repo}`;
    offers.push(
      noPlane === undefined
        ? {
            ...can(
              `worktree.remove:${idOf(cut)}`,
              title,
              { verb: "removeWorktree", cut, force: false },
              cut.piece,
            ),
            note: KEEPS_THE_BRANCH,
          }
        : cannot(`worktree.remove:${idOf(cut)}`, title, noPlane, cut.piece),
    );
  }

  // **The one row that is absent rather than refused.** Every other unavailable action is
  // listed with its reason, because an operator cannot ask about an option they cannot see.
  // This one is different in kind: it discards work the core has just refused to discard, and
  // it is the operator's answer to a sentence they have read. A row permanently offering to
  // force is a destructive action nobody was warned about; there is nothing to warn about
  // until the refusal exists, and then the row appears beside it.
  //
  // **And it is beside THE ROW THAT WAS REFUSED**, not beside every removal there is. With
  // one removal per piece, a discard row that appeared for all of them would be fifty offers
  // to throw work away raised by one refusal about one piece.
  for (const cut of pieces) {
    if (now.refused !== `worktree.remove:${idOf(cut)}` || noPlane !== undefined) continue;
    offers.push(
      can(
        `worktree.discard:${idOf(cut)}`,
        `Discard that work and remove ${cut.piece} anyway`,
        { verb: "removeWorktree", cut, force: true },
        cut.piece,
      ),
    );
  }

  // **The most destructive row charter has**, and therefore the last one before the two that
  // lose nothing on disk. Deleting a workspace deletes its clones, its worktrees, its memory
  // and its todos, and there is no undo anywhere.
  //
  // **It carries no `force`, and that is the whole design.** `wscmd::work_at_risk` decides
  // whether anything would be discarded, inside `workspace_remove`; this row asks, the core
  // refuses, and forcing is the operator's answer to a sentence they have read — which is
  // `worktree.discard`'s rule one scope up. A row that offered to force would be charter
  // putting "delete this and everything unpushed in it" one keystroke from a palette.
  //
  // Not for the strip of chats outside every workspace: it is not a workspace on the plane,
  // and there is nothing on disk for a delete to name.
  for (const workspace of now.workspaces) {
    if (workspace === OUTSIDE) continue;
    offers.push({
      ...can(
        `workspace.remove:${workspace}`,
        `Delete workspace ${workspace}`,
        { verb: "removeWorkspace", workspace },
        workspace,
      ),
      note: DELETES_A_WORKSPACE,
    });
  }

  // **A persona, a vault and a todo can be deleted from here too (SI-3)**, and each asks
  // first where it cannot be undone. Deleting a persona removes its directory — definition,
  // memory, refs — and the core refuses one another persona still extends or uses. Deleting a
  // vault destroys a keyring vault's secrets, and the dialog takes its name typed back first.
  // Forgetting a todo drops it with nothing journalled; `todo.done` is the row that keeps a
  // trace, and it is above the line.
  for (const persona of now.personas ?? []) {
    offers.push({
      ...can(
        `persona.remove:${persona}`,
        `Delete persona ${persona}…`,
        { verb: "removePersona", persona },
        persona,
      ),
      note: `Deletes personas/${persona}/ — its definition, memory and refs. Its vault is left alone.`,
    });
  }
  for (const vault of vaults) {
    offers.push({
      ...can(
        `vault.remove:${vault}`,
        `Delete vault ${vault}…`,
        { verb: "removeVault", vault },
        vault,
      ),
      note: "A keychain vault's secrets are destroyed and cannot be recovered. It asks first.",
    });
  }
  const todoIn = now.focused;
  if (todoIn !== undefined && todoIn !== OUTSIDE) {
    for (const todo of now.todos ?? []) {
      offers.push({
        ...can(
          `todo.forget:${todo.slug}`,
          `Forget todo ${todo.title}`,
          { verb: "forgetTodo", workspace: todoIn, slug: todo.slug },
          todo.title,
        ),
        note: `Drops it from ${todoIn} with nothing journalled. Mark it done to keep a trace.`,
      });
    }
    for (const todo of now.doneTodos ?? []) {
      offers.push({
        ...can(
          todoDeleteId(todo.slug),
          `Delete done todo ${todo.title}`,
          { verb: "forgetDoneTodo", workspace: todoIn, slug: todo.slug },
          todo.title,
        ),
        note: `Deletes it from ${todoIn}'s done todos with nothing journalled. There is no undo.`,
      });
    }
  }

  // Destructive, and therefore here: letting go of a project ends every chat in it. Nothing
  // of the project on disk goes — what is open is written into it first, and it opens again
  // with everything still in it (ADR 0033).
  //
  // **One row per project, never a "close the one in front"**, which is `tab.close:<id>`'s
  // shape one scope up. A window holding eight projects has eight things to let go of, and a
  // row that acts on whichever happens to be on screen is a destructive action whose target
  // the operator has to work out from somewhere else on the page.
  offers.push(...projects.close);

  // About the machine and not a project, so it is here with nothing open too — and low on
  // the list, because it is a row an operator runs once and a query should find the rows
  // about what is in front before it. The words are VS Code's for the same thing, which is
  // what an operator will type.
  offers.push({
    ...can("charter.installCli", "Install `purlis` command in PATH", { verb: "installCli" }),
    note: "Links the purlis this app ships into /usr/local/bin, so a terminal finds it. macOS asks for your password when that directory is not yours.",
  });

  offers.push(can("charter.quit", "Quit purlis", { verb: "quit" }));

  // **Every setting, last** (#2920): a hundred rows a person finds by typing what they want to
  // change, listed only then (`whenTyped`).
  offers.push(
    ...settingRows(
      now.plane,
      now.focused === OUTSIDE ? undefined : now.focused,
      now.skillStudio ?? false,
    ),
  );

  return readOnlyOffers(offers, now.readOnly);
}

/**
 * **What a row does that writes a committed project file** (#826, FR-24): a workspace's
 * manifest, its name, LIVE or LOCAL, a persona, the shared vault registry, a todo, a memory in
 * any store, a repo's membership — and an extension's action, which the core refuses on a
 * read-only project whatever it does. Opening a file in your editor, starting a chat and
 * everything in a clone or on this machine are not here: a read-only project still writes
 * clone state and machine stores (`docs/plane-format.md`, *Compatibility across purlis
 * versions*).
 */
export const WRITES_THE_PROJECT: ReadonlySet<Does["verb"]> = new Set<Does["verb"]>([
  "createWorkspace",
  "removeWorkspace",
  "renameWorkspace",
  "switchLive",
  "createPersona",
  "setPersonaProfile",
  "removePersona",
  "createVault",
  "removeVault",
  "closeTodo",
  "forgetTodo",
  "reopenTodo",
  "forgetDoneTodo",
  "askDropMembership",
  "newMemory",
  "editMemory",
  "archiveMemory",
  "moveMemory",
  "runAction",
]);

/**
 * `offers` on a project this purlis opens read-only: each row that writes a committed project
 * file ({@link WRITES_THE_PROJECT}) listed unavailable, with `sentence` as its reason — never
 * dropped, so the person reads why. The core refuses the write whatever the window shows; this
 * is the window saying so before the press. No sentence, no change.
 */
export function readOnlyOffers(offers: Offer[], sentence: string | undefined): Offer[] {
  if (!sentence) return offers;
  return offers.map((offer) =>
    offer.available && WRITES_THE_PROJECT.has(offer.does.verb)
      ? { ...offer, available: false, reason: sentence }
      : offer,
  );
}

/**
 * The pieces a Merge, Remove or Done is on its way for, and what it is doing to each (#1610).
 *
 * Those three run off the window's thread (#1007), so the window no longer holds a second
 * press until the first has landed. Without this, a double press of Merge, or Merge and Remove
 * together, ran both, and the second got git's own lock refusal, which says nothing useful.
 * One window is one webview, so a map in this module is the window's.
 */
const piecesBusy = new Map<string, string>();

/** What a Repos act answers in a window with no project, where no Repos view is drawn. */
const NO_REPOS_VIEW: Ran = {
  ok: false,
  refused: "Open a project first. Its repos are acted on from its own window.",
};

/** Where a Repos view act is pressed: the project, the workspace, the repo, and the row, for
 *  an act on a folder (UI.3, UI.8). A repo line's acts have no row. */
export type ReposActAt = { plane: string; workspace: string; repo: string; row?: FolderRow };

/** The folder a row stands for, where it has one. */
function cutOfRow(at: ReposActAt): Cut | undefined {
  const piece = at.row?.piece;
  if (piece === undefined || piece === null) return undefined;
  return { workspace: at.workspace, repo: at.repo, piece, branch: at.row?.branch ?? null };
}

/**
 * **Each Repos act's carrier** (M2, R-300, design §7.1's act table): the `Does` a button or menu
 * item of the Repos view runs, by the act's name, which is the verb the core's
 * `reposmodel::NeedsAct` names a row's act by (an `Act::Offer` is `<verb>:<row id>`). Each
 * answers `undefined` where the row cannot carry it: See check with no request, Push with no
 * folder. The window runs the `Does` as it runs a catalogue offer (`perform`).
 */
export const REPOS_ACTS: Readonly<Record<string, (at: ReposActAt) => Does | undefined>> = {
  // Merge: a task's own folder by the task's merge (#1511); any other by `mergeWorktree`
  // (#11264). Both ask first and refuse a change's branch (R-611).
  mergeWorktree: (at) => {
    const owner = at.row?.owner;
    if (owner?.kind === "task") return { verb: "taskBranch", id: owner.of, act: "merge" };
    const cut = cutOfRow(at);
    return cut === undefined ? undefined : { verb: "mergeWorktree", cut };
  },
  landChange: (at) => {
    const branch = at.row?.branch;
    return branch === undefined || branch === null
      ? undefined
      : { verb: "landChange", workspace: at.workspace, repo: at.repo, branch };
  },
  cloneAgain: (at) => ({ verb: "cloneMissing", workspace: at.workspace, repos: [at.repo] }),
  // Resolve and Start a chat: a chat started in the folder with a reference to it typed as its
  // first prompt, never sent (FM-9).
  resolve: (at) => startChatInRow(at),
  startChat: (at) => startChatInRow(at),
  openCheck: (at) => {
    const request = at.row?.request;
    return request === undefined || request === null
      ? undefined
      : { verb: "openCheck", workspace: at.workspace, repo: at.repo, request: request.number };
  },
  wireAgain: (at) => {
    const cut = cutOfRow(at);
    return cut === undefined ? undefined : { verb: "wireAgain", cut };
  },
  pullCommits: (at) => ({ verb: "pullCommits", workspace: at.workspace, repo: at.repo }),
  pushCommits: (at) => {
    const cut = cutOfRow(at);
    return cut === undefined ? undefined : { verb: "pushCommits", cut };
  },
  // Pinned to the commit the row showed (`last_commit`): a row that showed none offers it not.
  mergeWhenChecksPass: (at) => {
    const branch = at.row?.branch;
    const seen = at.row?.last_commit?.sha;
    return branch === undefined || branch === null || seen === undefined
      ? undefined
      : { verb: "mergeWhenChecksPass", workspace: at.workspace, repo: at.repo, branch, seen };
  },
  // The existing offer: the workspace's Repos settings (ReposView's empty state).
  addRepo: (at) => ({
    verb: "openSettingsGroup",
    group: "workspace.repos",
    plane: at.plane,
    workspace: at.workspace,
  }),
};

/** Resolve's and Start a chat's carrier: a chat in the row's folder. */
function startChatInRow(at: ReposActAt): Does | undefined {
  const cut = cutOfRow(at);
  return cut === undefined
    ? undefined
    : {
        verb: "startChatHere",
        at: { workspace: cut.workspace, repo: cut.repo, piece: cut.piece, path: "" },
      };
}

/**
 * **The acts design §7.1 maps to a command not built yet**, by the command and the ticket that
 * builds it, within the Repos view effort (#7990). Mapped now and offered on no row: each moves
 * into [`REPOS_ACTS`] with its command.
 */
export const REPOS_ACTS_NOT_YET: Readonly<Record<string, string>> = {
  tryAgain: "folder_try_again (§7.3)",
  finishRemoving: "folder_try_again on a CouldNotFinish entry (§7.3)",
  restoreFolder: "folder_restore (U6 draws it)",
  forgetIt: "folder_forget (M3)",
  newFolder: "folder_recut (U6 draws it)",
  putItBack: "folder_put_back (M4)",
  deleteIt: "set_aside_delete_question / set_aside_delete (M4)",
  reveal: "folder_reveal over revealSaid (M4)",
  startAnyway: "task_start_anyway (U9 draws it)",
  remove: "folders_preview / folders_apply (F2)",
  putAway: "folders_preview / folders_apply (phase 4)",
  clearBuildOutputs: "folders_preview / folders_apply (phase 4)",
  markDone: "folders_preview / folders_apply (phase 4)",
};

/** The `Does` of Repos act `act` at `at`, or `undefined` where nothing carries it there. */
export function reposActDoes(act: string, at: ReposActAt): Does | undefined {
  return Object.prototype.hasOwnProperty.call(REPOS_ACTS, act) ? REPOS_ACTS[act](at) : undefined;
}

/**
 * Sends one of a piece's mutating verbs unless one is already on its way for that piece.
 *
 * A second press of the same verb sends nothing and says nothing: the first press's answer is
 * the one to read. A different verb is refused with what the piece is busy with. The hold is
 * let go on every way out, landed, refused or thrown, so a refused verb can be pressed again.
 */
function onePerPiece(cut: Cut, doingNow: string, send: () => Promise<Ran>): Ran | Promise<Ran> {
  const key = JSON.stringify([cut.workspace, cut.repo, cut.piece]);
  const busy = piecesBusy.get(key);
  if (busy === doingNow) return DID;
  if (busy !== undefined) {
    return { ok: false, refused: `${cut.piece} is still ${busy}. Try again once that has landed.` };
  }
  piecesBusy.set(key, doingNow);
  let sent: Promise<Ran>;
  try {
    sent = send();
  } catch (err) {
    piecesBusy.delete(key);
    throw err;
  }
  return sent.finally(() => piecesBusy.delete(key));
}

/**
 * Carries out what a row says it does.
 *
 * **Called from an event handler and never while rendering**, which is what lets the verbs
 * it dispatches to reach the window's own live arrangement. It is also why this is a
 * function taking `Doing` rather than a closure baked into the offer: an offer is built
 * during a render and would otherwise be holding whatever the arrangement was then.
 *
 * A row that cannot run does nothing here as well as on screen. The two are separate
 * decisions on purpose — a surface that forgot to check `available` must not become the
 * place a refused action runs.
 */
export function perform(offer: Offer, doing: Doing): Ran | Promise<Ran> {
  if (!offer.available) return { ok: false, refused: offer.reason };
  const does = offer.does;
  switch (does.verb) {
    case "chat.new":
      if (does.ownTab === true) doing.newChat({ ownTab: true });
      else doing.newChat();
      return DID;
    case "tab.new":
      doing.newTab();
      return DID;
    case "newShell":
      if (does.ownTab === true) doing.newShell(does.workspace, { ownTab: true });
      else doing.newShell(...(does.workspace === undefined ? [] : [does.workspace]));
      return DID;
    case "newBrowser":
      doing.newBrowser();
      return DID;
    case "split":
      doing.split(does.direction);
      return DID;
    case "splitTab":
      doing.splitTab(does.tab, does.direction);
      return DID;
    case "closePane":
      doing.closePane();
      return DID;
    case "closeTab":
      doing.closeTab(does.tab);
      return DID;
    case "closeOtherTabs":
      doing.closeOtherTabs(does.closes);
      return DID;
    case "selectTab":
      doing.selectTab(does.tab);
      return DID;
    case "renameChat":
      doing.renameChat(does.session);
      return DID;
    case "renameTab":
      doing.renameTab(does.tab);
      return DID;
    case "linkWorkItem":
      doing.linkWorkItem(does.session);
      return DID;
    case "startFresh":
      doing.startFresh(does.session);
      return DID;
    case "restartChat":
      doing.restartChat(does.session);
      return DID;
    case "restartWithoutSandbox":
      doing.restartWithoutSandbox(does.session);
      return DID;
    case "restartInSandbox":
      doing.restartInSandbox(does.session);
      return DID;
    case "passOn":
      doing.passOn?.(does.session, does.run);
      return DID;
    case "hibernateChat":
      doing.hibernateChat?.(does.session);
      return DID;
    case "moveChat":
      doing.moveChat(does.session, does.to);
      return DID;
    case "askPersona":
      doing.askPersona(does.session, does.persona);
      return DID;
    case "useSkill":
      doing.useSkill(does.session);
      return DID;
    case "listLinks":
      doing.listLinks(does.session);
      return DID;
    case "showChatSkills":
      doing.showChatSkills(does.session);
      return DID;
    case "openStudioChat":
      doing.openStudioChat(does.session);
      return DID;
    case "unlinkWorkItem":
      return doing.unlinkWorkItem(does.session);
    case "endChat":
      return doing.endChat(does.session);
    case "pinTab":
      return doing.pinTab(does.tab, does.pinned);
    case "tileAll":
      doing.tileAll(does.tab);
      return DID;
    case "moveToWindow":
      return doing.moveToWindow(does.tab, does.pane, does.to);
    case "moveTo":
      doing.moveTo(does.source);
      return DID;
    case "zoomPane":
      doing.zoomPane();
      return DID;
    case "undoLayout":
      doing.undoLayout();
      return DID;
    case "pinWorkspace":
      return doing.pinWorkspace(does.workspace, does.pinned);
    case "moveWorkspacePin":
      return doing.moveWorkspacePin(does.workspace, does.by);
    case "pinProject":
      return doing.pinProject(does.plane, does.pinned);
    case "focusWorkspace":
      doing.focusWorkspace(does.workspace);
      return DID;
    case "createWorkspace":
      doing.createWorkspace();
      return DID;
    case "removeWorkspace":
      doing.removeWorkspace(does.workspace);
      return DID;
    case "showChat":
      doing.showChat(does.session);
      return DID;
    case "focusChat":
      doing.focusChat(does.session);
      return DID;
    case "reopenTask":
      return doing.reopenTask(does.id);
    case "reopenClosedChat":
      return doing.reopenClosedChat(does.chat);
    case "paneBack":
      doing.paneBack();
      return DID;
    case "ownTab":
      doing.ownTab(does.session);
      return DID;
    case "beside":
      doing.beside(does.session);
      return DID;
    case "sendBack":
      doing.sendBack(does.session);
      return DID;
    case "showChatTasks":
      doing.showChatTasks(does.session);
      return DID;
    case "showBrief":
      doing.showBrief(does.session);
      return DID;
    case "answerQuestion":
      doing.answerQuestion(does.session);
      return DID;
    case "ignoreNeedsYou":
      return doing.ignoreNeedsYou(does.session);
    case "cancelSmartClose":
      return doing.cancelSmartClose(does.session);
    case "dismissStopped":
      doing.dismissStopped(does.session);
      return DID;
    case "endTask":
      doing.endTask(does.session, does.way);
      return DID;
    case "stopChat":
      doing.stopChat(does.session, does.below);
      return DID;
    case "stopAllTasks":
      doing.stopAllTasks(does.session);
      return DID;
    case "openView":
      doing.openView(does.view, does.title);
      return DID;
    case "openViewBeside":
      doing.openViewBeside(does.view, does.title);
      return DID;
    case "openMemory":
      doing.openMemory(does.ref, does.title, does.keep);
      return DID;
    case "editMemory":
      doing.editMemory(does.ref, does.title);
      return DID;
    case "archiveMemory":
      return doing.archiveMemory(does.ref, does.title);
    case "moveMemory":
      return doing.moveMemory(does.ref, does.title, does.to);
    case "newMemory":
      doing.newMemory(does.scope);
      return DID;
    case "keepTab":
      doing.keepTab(does.tab);
      return DID;
    case "resumeSession":
      return doing.resumeSession(does.path);
    case "runAction":
      return doing.runAction(does.extension, does.action, does.name);
    case "pickVault":
      doing.pickVault();
      return DID;
    case "createVault":
      doing.createVault();
      return DID;
    case "removeVault":
      doing.removeVault(does.vault);
      return DID;
    case "createPersona":
      doing.createPersona();
      return DID;
    case "editPersona":
      return doing.editPersona(does.persona);
    case "setPersonaProfile":
      doing.setPersonaProfile(does.persona);
      return DID;
    case "removePersona":
      doing.removePersona(does.persona);
      return DID;
    case "closeTodo":
      return doing.closeTodo(does.workspace, does.slug);
    case "reopenTodo":
      return doing.reopenTodo(does.workspace, does.slug);
    case "forgetDoneTodo":
      return doing.forgetDoneTodo(does.workspace, does.slug);
    case "pinBrowser":
      return doing.pinBrowser(does.program, does.session, does.pinned);
    case "handBrowser":
      return doing.handBrowser(does.program, does.session);
    case "stopBrowser":
      return doing.stopBrowser(does.program);
    case "openBrowserTimeline":
      doing.openBrowserTimeline(does.chat, does.name);
      return DID;
    case "forgetTodo":
      return doing.forgetTodo(does.workspace, does.slug);
    case "removeWorktree":
      return onePerPiece(does.cut, "being removed", () =>
        doing.removeWorktree(does.cut, does.force),
      );
    case "mergeWorktree":
      return onePerPiece(does.cut, "merging", () => doing.mergeWorktree(does.cut));
    case "declareWorktreeDone":
      return onePerPiece(does.cut, "being marked done", () => doing.declareWorktreeDone(does.cut));
    case "pushCommits": {
      const push = doing.pushCommits;
      if (push === undefined) return NO_REPOS_VIEW;
      return onePerPiece(does.cut, "pushing", () => push(does.cut));
    }
    case "pullCommits":
      return doing.pullCommits?.(does.workspace, does.repo) ?? NO_REPOS_VIEW;
    case "wireAgain": {
      const wire = doing.wireAgain;
      if (wire === undefined) return NO_REPOS_VIEW;
      return onePerPiece(does.cut, "being wired", () => wire(does.cut));
    }
    case "openCheck":
      return doing.openCheck?.(does.workspace, does.repo, does.request) ?? NO_REPOS_VIEW;
    case "mergeWhenChecksPass":
      return (
        doing.mergeWhenChecksPass?.(does.workspace, does.repo, does.branch, does.seen) ??
        NO_REPOS_VIEW
      );
    case "landChange":
      return doing.landChange?.(does.workspace, does.repo, does.branch) ?? NO_REPOS_VIEW;
    case "focusRepo":
      doing.focusRepo(does.repo);
      return DID;
    case "focusBranch":
      doing.focusBranch(does.cut);
      return DID;
    case "pickClone":
      doing.pickClone(does.repo, does.path);
      return DID;
    case "newBranch":
      doing.newBranch(does.repo);
      return DID;
    case "cloneMissing":
      return doing.cloneMissing(does.workspace, does.repos);
    case "askDropMembership":
      doing.askDropMembership(does.workspace, does.repo);
      return DID;
    case "forgetFailedClone":
      doing.forgetFailedClone(does.workspace, does.repo);
      return DID;
    case "newChatIn":
      doing.newChatIn(does.path);
      return DID;
    case "startChatOnItem":
      doing.startChatOnItem(does.workspace, does.item);
      return DID;
    case "sendKey":
      return doing.sendKey(does.key);
    case "openProject":
      doing.openProject();
      return DID;
    case "createProject":
      doing.createProject();
      return DID;
    case "showExtensions":
      doing.showExtensions();
      return DID;
    case "toggleFocusMode":
      doing.toggleFocusMode?.();
      return DID;
    case "showSideView":
      doing.showSideView(does.view);
      return DID;
    case "editVision":
      doing.editVision?.(does.workspace);
      return DID;
    case "newWorkspaceEntry":
    case "renameWorkspaceEntry":
    case "trashWorkspaceEntry":
    case "importWorkspaceFiles":
      doing.askWorkspaceWrite?.(does);
      return DID;
    case "toggleRegion":
      doing.toggleRegion(does.region);
      return DID;
    case "screenReader":
      setScreenReaderMode(does.on);
      return DID;
    case "quietNow":
      setQuietNow(does.on);
      return DID;
    case "focusRegion":
      doing.focusRegion?.(does.back);
      return DID;
    case "moveView":
      doing.moveView?.(does.view, does.to);
      return DID;
    case "installCli":
      return doing.installCli();
    case "selectProject":
      doing.selectProject(does.plane);
      return DID;
    case "switchProject":
      doing.switchProject();
      return DID;
    case "closeProject":
      return doing.closeProject(does.plane);
    case "moveProject":
      return doing.moveProject(does.plane, does.to);
    case "openSettings":
      doing.openSettings(does.plane);
      return DID;
    case "openSaving":
      doing.openSaving(does.plane);
      return DID;
    case "openPoolSetup":
      doing.openPoolSetup(does.plane);
      return DID;
    case "openWorkspaceSettings":
      doing.openWorkspaceSettings(does.workspace);
      return DID;
    case "switchLive":
      doing.switchLive(does.workspace);
      return DID;
    case "renameWorkspace":
      doing.renameWorkspace(does.workspace);
      return DID;
    case "showSettingsAtFocus":
      doing.showSettingsAtFocus();
      return DID;
    case "openYourSettings":
      doing.openYourSettings();
      return DID;
    case "addDockerPool":
      startAddingAPool();
      return DID;
    case "addClusterPool":
      startAddingAPool("cluster");
      return DID;
    case "readAgain":
      doing.readAgain();
      return DID;
    case "taskBranch":
      doing.taskBranch(does.id, does.act);
      return DID;
    case "openSettingsGroup":
      // Through the window's one way into Settings (SE-22, #9997), which brings the level's tab
      // forward with the group shown and puts the keyboard in it. With no project the window
      // shows a You group where the opener is.
      showSettingsLink(
        {
          group: does.group,
          ...(does.workspace === undefined ? {} : { workspace: does.workspace }),
          ...(does.setting === undefined ? {} : { setting: does.setting }),
        },
        does.plane,
      );
      return DID;
    case "curate":
      return doing.curate(does.subject, does.action, does.label);
    case "quit":
      doing.quit();
      return DID;
    case "copyPath":
      // The branch's own folder has no path in it to name (#1143): the sentence names the folder.
      if (does.at.path === "")
        return Promise.resolve(doing.copyPath(does.at, does.absolute)).then((ran) =>
          ran.ok
            ? { ok: true, said: `Copied the absolute path of ${does.at.piece ?? does.at.repo}.` }
            : ran,
        );
      return doing.copyPath(does.at, does.absolute);
    case "revealPath":
      return doing.revealPath(does.at);
    case "saveWithTheProject":
      return doing.saveWithTheProject(does.at);
    case "pinToWorkspace":
      return doing.pinToWorkspace(does.at);
    case "openInEditor":
      return doing.openInEditor(does.at, does.line);
    case "shellInFolder":
      doing.shellInFolder(does.at);
      return DID;
    case "startChatHere":
      return doing.startChatHere(does.at);
    case "addToChat":
      doing.addToChat(does.rows);
      return DID;
    case "nothing":
      return DID;
  }
}

/**
 * **Whether a row runs with Settings still shown** (spec #9987 § What stays live): the rows that
 * change what Settings shows (Settings…, Your settings…, a project's or a workspace's settings,
 * a group's or a setting's row, and a project's row or the switcher, as the rail does), and
 * project close and move, which stay live; and Quit (#10005), whose question about drafts and a
 * running sign-in is asked over Settings, so Keep editing finds it still shown. Every other row
 * closes Settings first, then runs.
 */
export function runsUnderSettings(does: Does): boolean {
  switch (does.verb) {
    case "showSettingsAtFocus":
    case "openYourSettings":
    case "openSettings":
    case "openWorkspaceSettings":
    case "openSettingsGroup":
    case "selectProject":
    case "switchProject":
    case "closeProject":
    case "moveProject":
    case "quit":
      return true;
    default:
      return false;
  }
}

/**
 * **One row per Settings group** (#1201; SE-22's follow-ups): "Your settings: Text", "Project
 * settings: Saving", "Workspace settings: Repos". Each level's groups are named after the row
 * that opens the level (Your settings…, Project settings…, Workspace settings…), so a label two
 * levels share — Appearance, Extensions, Plugins, Dispatch — is told apart by its level, and
 * typing the group's name finds every level's.
 *
 * You's groups are the machine's and are always listed; the project in front's when there is
 * one; and the focused workspace's only, as the Workspace settings… row is about the workspace
 * the panels show. The labels are `settings/catalogue.ts`'s, held to the builders by its test.
 */
function settingsGroupRows(
  plane: string | undefined,
  workspace: string | undefined,
  skillStudio: boolean,
): Offer[] {
  const opens = (group: string, extra: { plane?: string; workspace?: string }): Does => ({
    verb: "openSettingsGroup",
    group,
    ...extra,
  });
  // The Pools group with or without a pool, as Settings lists it (the person's ruling of
  // 2026-10-30).
  const rows: Offer[] = SETTINGS_GROUPS.you.map((one) => ({
    ...can(
      `${SETTINGS_GROUP_ROW}${one.id}`,
      `Your settings: ${one.label}`,
      opens(one.id, plane === undefined ? {} : { plane }),
    ),
    note: `On this machine, at ${one.label}.`,
    also: one.also,
  }));
  if (plane === undefined) return rows;
  // The Skills group only while the Skill studio's flag is on (#4610).
  for (const one of SETTINGS_GROUPS.project.filter(
    (group) => group.id !== PROJECT_SKILLS || skillStudio,
  ))
    rows.push({
      ...can(
        `${SETTINGS_GROUP_ROW}${one.id}`,
        `Project settings: ${one.label}`,
        opens(one.id, { plane }),
      ),
      note: `The project's Settings, at ${one.label}.`,
    });
  if (workspace === undefined) return rows;
  // The Skills group only while the Skill studio's flag is on (#2767).
  for (const one of SETTINGS_GROUPS.workspace.filter(
    (group) => group.id !== WORKSPACE_SKILLS || skillStudio,
  ))
    rows.push({
      ...can(
        `${SETTINGS_GROUP_ROW}${one.id}:${workspace}`,
        `Workspace settings: ${one.label}`,
        opens(one.id, { plane, workspace }),
      ),
      note: `${workspace}: Settings at its level, at ${one.label}.`,
    });
  return rows;
}

/** What each level's rows are called, as its groups' rows are ({@link settingsGroupRows}). */
const LEVEL_ROWS: Readonly<Record<Level, string>> = {
  you: "Your settings",
  project: "Project settings",
  workspace: "Workspace settings",
  persona: "Persona settings",
};

/**
 * **One row per setting, at every level** (#2920, N27; #2814·4): "Your settings: Text › Window
 * text size", "Project settings: Saving › Mode". Each lands on the setting's field, through the
 * same link as its group's row, and says what the setting is for in the setting's own help.
 *
 * The settings are the levels' builders' over files nothing is read into (`settings/search.ts`),
 * the same list the Settings search finds in, at the same levels as the group rows: You always,
 * the project in front's, and the focused workspace's.
 */
function settingRows(
  plane: string | undefined,
  workspace: string | undefined,
  skillStudio: boolean,
): Offer[] {
  return everySetting({ plane, workspace, skillStudio }).flatMap(({ level, groups }) =>
    groups.flatMap((group) =>
      group.settings.map((setting) => ({
        ...can(
          `settings.setting:${setting.id}${level === "workspace" ? `:${workspace}` : ""}`,
          `${LEVEL_ROWS[level]}: ${group.label} › ${setting.label}`,
          {
            verb: "openSettingsGroup",
            group: group.id,
            setting: setting.id,
            ...(plane === undefined ? {} : { plane }),
            ...(level === "workspace" ? { workspace } : {}),
          } satisfies Does,
        ),
        ...(setting.help === "" ? {} : { note: setting.help }),
        // Found by its key too, as Copy key gives it, and by its group's other words (#5688).
        also: [...(inAFile(setting) ? [keyOf(setting)] : []), ...(group.also ?? [])],
        whenTyped: true as const,
      })),
    ),
  );
}

/**
 * **One row per profile page** (#1201, D-1201-4): "Project settings: Profile claude", to the
 * profile's own page beneath Harness & profiles, through the same link as a group's row. A
 * profile is the project's, so there are none with no project in front. A committed profile has
 * no page of its own; its row lands on Harness & profiles, the longest group its address starts
 * with (`profileAddress.ts`).
 */
function profilePageRows(
  plane: string | undefined,
  profiles: readonly string[] | undefined,
): Offer[] {
  if (plane === undefined) return [];
  return (profiles ?? []).map((name) => {
    const group = profilePage(name);
    return {
      ...can(`${SETTINGS_GROUP_ROW}${group}`, `Project settings: Profile ${name}`, {
        verb: "openSettingsGroup",
        group,
        plane,
      }),
      note: `The project's Settings, at the profile ${name}.`,
    };
  });
}

/**
 * A queued chat's two rows: `needs.show:<session>`, the chat to the front, and its Ignore.
 *
 * The catalogue's, and ALSO asked on its own: the catalogue is built only for the project in
 * front, and the title bar's list (charter-app#249) holds every project's queue — so a project
 * behind the one on screen reports these rows for its chats without building the other 117.
 */
export function needsYouRows(
  needsYou: readonly number[],
  nameOf: (session: number) => string,
  tabs: Tabs,
  /** The chats that reported back to each chat asking (charter-app#259), so its row says so. */
  reportsTo: (session: number) => readonly string[] = () => [],
  /** What a chat's commits were refused for (SQ-16), so its row says the latest. */
  refusedIn: (session: number) => readonly string[] = () => [],
  /** Why a chat needs you when nothing it said itself says so (#1448), so its row says the
   *  latest. */
  neededFor: (session: number) => readonly string[] = () => [],
  /** Whether a chat is one the project lists (#1447). A task chat that needs you has no tab
   *  until it is shown, and showing it opens one, so its row can run (#1448). */
  listed: (session: number) => boolean = () => false,
  /** The chats each chat started that the operator stopped (#1448), so its row says so. */
  stoppedBelow: (session: number) => readonly string[] = () => [],
): Offer[] {
  return needsYou.flatMap((session) => {
    const name = nameOf(session);
    const refused = refusedIn(session);
    const needed = neededFor(session);
    const back = backSaid(reportsTo(session), stoppedBelow(session));
    // **Why it needs you first** (#1448): a reason of its own is what the person is asked to
    // look at, and what the chats it started did is the chat's to read.
    const title =
      needed.length > 0
        ? `Show ${name}: ${needed[needed.length - 1]}`
        : back !== undefined
          ? `Show ${name}: ${back}`
          : refused.length > 0
            ? `Show ${name}: ${refused[refused.length - 1]}`
            : `Show ${name}, which needs you`;
    return [
      tabHolding(tabs, session) === undefined && !listed(session)
        ? cannot(showId(session), title, "That chat has no tab in this window.", name)
        : can(showId(session), title, { verb: "showChat", session }, name),
      // **Ignore, until the chat asks again** (charter-app#248): the item's `✕`, Delete on
      // it, and this row in the palette are one row. Always available — ignoring is about
      // the request, and a chat asking from a tab this window does not hold is still asking.
      can(
        ignoreId(session),
        `Ignore ${name} until it asks again`,
        { verb: "ignoreNeedsYou", session },
        name,
      ),
    ];
  });
}

/**
 * **The rows of a chat whose Smart close stopped without its record** (SI-8f), for the chats
 * that are not already in the queue — a chat that is has its queue rows, and its row says why.
 * Go is the queue's own `needs.show:<session>`, and Dismiss takes the entry off the list: it is
 * the window's, so nothing is asked of the core.
 */
export function stoppedRows(
  stopped: Readonly<Record<number, string>>,
  needsYou: readonly number[],
  nameOf: (session: number) => string,
  tabs: Tabs,
): Offer[] {
  return Object.keys(stopped)
    .map(Number)
    .filter((session) => !needsYou.includes(session) && tabHolding(tabs, session) !== undefined)
    .flatMap((session) => {
      const name = nameOf(session);
      return [
        can(
          showId(session),
          `Show ${name}: ${stopped[session]}`,
          { verb: "showChat", session },
          name,
        ),
        can(
          dismissId(session),
          `Dismiss ${name}: ${stopped[session]}`,
          { verb: "dismissStopped", session },
          name,
        ),
      ];
    });
}

/** The catalogue's row for the oldest chat in the queue. */
const NEEDS_NEXT = "needs.next";

/** What the queue's rows are worded from, beside the queue itself. */
export type QueueNow = Pick<
  Now,
  | "tabs"
  | "nameOf"
  | "reportsTo"
  | "refusedIn"
  | "neededFor"
  | "listed"
  | "stoppedBelow"
  | "stopped"
>;

/**
 * **The catalogue with the needs-you queue put in** (#1034).
 *
 * The queue changes whenever a chat starts or stops asking for you, and the project view used to
 * read it at its top so that the catalogue could word these rows, which redrew every pane for a
 * change only the counts and the title bar's list show. So the view builds its catalogue with no
 * queue (`needsYou: []`, no `stopped`) and these rows go in when the queue is read, as the view
 * reports to the window, off the chats' store.
 *
 * `offers` is that queue-less catalogue. Its `needs.next` row stands where the queue's rows go,
 * which is where `catalogue` pushes them: the next chat's row, every queued chat's two rows, then
 * the rows of the chats whose Smart close stopped. The result is the catalogue `catalogue` would
 * have built with the queue (`actions.queue.test.ts` holds it to that). A catalogue that was not built
 * (a project not in front has none) is handed back as it is.
 */
export function withQueue(offers: Offer[], queue: readonly number[], now: QueueNow): Offer[] {
  const at = offers.findIndex((offer) => offer.id === NEEDS_NEXT);
  if (at < 0) return offers;
  const was = offers[at];
  const [oldest] = queue;
  // The queue-less row is the one that says nothing needs you, in the words `quiet` gives it; with
  // a chat in the queue it shows that chat.
  const next: Offer =
    oldest === undefined
      ? was
      : { ...was, available: true, reason: "", does: { verb: "showChat", session: oldest } };
  const listed = now.listed ?? [];
  return [
    ...offers.slice(0, at),
    next,
    ...needsYouRows(
      queue,
      now.nameOf,
      now.tabs,
      now.reportsTo,
      now.refusedIn,
      now.neededFor,
      (session) => listed.some((chat) => chat.session === session),
      now.stoppedBelow,
    ),
    ...stoppedRows(now.stopped ?? {}, queue, now.nameOf, now.tabs),
    ...offers.slice(at + 1),
  ];
}

/**
 * **A running chat's two Stop rows** (#1448): `chat.stop:<session>`, that chat alone, and
 * `chat.stop.below:<session>`, that chat and every chat nested under it. One pair per chat the
 * Chats section lists, so a task chat with no tab has them too.
 *
 * **Each asks first** (`stopChat`), and says there what it ends. A chat that is already
 * stopping is writing what it did, or waiting for the chats below it: its row then ends it
 * without waiting, and says so.
 * **They end chats, so they are last among a menu's rows**, under its line, as `End chat` is.
 */
export function stopRows(listed: readonly ListedChat[], stopping: readonly number[]): Offer[] {
  // What is below a chat is the tasks it asked for: a handoff is a session of its own (#1492).
  const started = tasksOf(listed);
  // A session's tasks, and not the chats it handed work off to: what Stop all tasks stops.
  const tasksOfIt = new Set(
    listed.flatMap((chat) =>
      chat.mode === "task" && chat.parent !== null && chat.parent !== chat.session
        ? [chat.parent]
        : [],
    ),
  );
  // **A task is not stopped by these** (#1488): it is ended one of its own two ways
  // (`taskEndRows`), which say what the chat that asked is told.
  return listed
    .filter((chat) => chat.mode !== "task")
    .flatMap((chat) => {
      const { session, name } = chat;
      const below = `Stop chat ${name} and everything below it`;
      const all = `Stop all tasks of ${name}`;
      if (stopping.includes(session))
        return [
          {
            ...can(
              stopId(session),
              `End chat ${name} now`,
              { verb: "stopChat", session, below: false },
              name,
            ),
            note: "It is being stopped. This ends it without waiting.",
          },
          // The chats under it are still running when it was stopped alone: this stops them
          // too, each in the ordinary way.
          ...(started.has(session)
            ? [
                {
                  ...can(
                    stopBelowId(session),
                    below,
                    { verb: "stopChat", session, below: true },
                    name,
                  ),
                  note: BELOW_TOO,
                },
              ]
            : []),
          // Stop all tasks stays beside it (#1498): stopped alone, its tasks still run.
          ...(tasksOfIt.has(session)
            ? [
                {
                  ...can(stopAllId(session), all, { verb: "stopAllTasks", session }, name),
                  note: STOPS_ALL,
                },
              ]
            : []),
        ];
      return [
        {
          ...can(
            stopId(session),
            `Stop chat ${name}`,
            { verb: "stopChat", session, below: false },
            name,
          ),
          note: STOPS_IT,
        },
        started.has(session)
          ? {
              ...can(stopBelowId(session), below, { verb: "stopChat", session, below: true }, name),
              note: BELOW_TOO,
            }
          : // **A shell asks for no task** (#4761; spec #4750 story 65): kind hides, so it has
            // neither of these greyed.
            chat.shell
            ? []
            : cannot(
                stopBelowId(session),
                below,
                `${name} started no chat that is still running.`,
                name,
              ),
        // **Stop all tasks** (#1498, V100-53): beside it, and the session keeps running.
        tasksOfIt.has(session)
          ? {
              ...can(stopAllId(session), all, { verb: "stopAllTasks", session }, name),
              note: STOPS_ALL,
            }
          : chat.shell
            ? []
            : cannot(stopAllId(session), all, `${name} has no task open.`, name),
      ].flat();
    });
}

/** Whether tab `tab` shows a one-job program (#4761). */
function holdsOneJob(tabs: Tabs, tab: number): boolean {
  return contentsOf(tabs, tab).some((one) => isOneJob(one.content));
}

/** Which of the two ways a person ends a task (the core's `Way`). */
export type TaskEndWay = "report" | "now";

/** The catalogue's id for a task's Stop and get its report row (#1488). */
export function taskStopId(session: number): string {
  return `task.stop:${session}`;
}

/** The catalogue's id for a task's Close now row (#1488). */
export function taskCloseId(session: number): string {
  return `task.close:${session}`;
}

/**
 * **The two rows that end a task, by id, in the order a menu lists them** (#1488): Stop and
 * get its report, then Close now. What a task's row menu lists under its line, what the
 * breadcrumb's two buttons are, and what a tab chip's menu mounts for a task (#1487). Both end
 * a task, so a menu draws them below its line.
 */
export function taskEndIds(session: number): [string, string] {
  return [taskStopId(session), taskCloseId(session)];
}

/** What Stop and get its report does that its title cannot fit. */
export const STOPS_THE_TASK =
  "Its turn is ended and it gets one short turn to say what it did, then it ends. The chat that asked is told you stopped it, with that report.";

/** What Close now does that its title cannot fit. */
export const CLOSES_THE_TASK =
  "Its program ends at once, with no report from it. The chat that asked is told you closed it.";

/**
 * **A task's two ending rows** (#1488, V100-5): `task.stop:<session>`, Stop and get its
 * report, and `task.close:<session>`, Close now. One pair per task the Chats section lists,
 * so a task with no tab has them, the palette finds them, and the key that asks to stop a
 * task (Delete on its row) presses the first.
 *
 * **Neither is the tab's close, and neither offers a Smart close**: a task writes its record
 * before it reports, and what a close would lose here is said by the row. **Neither ends
 * anything by being pressed**: the window asks the core what ending the task would do, and
 * then asks the person, in place for an idle task and in the one modal question for a task
 * mid-turn or with tasks at work below it (`endTask`).
 *
 * **On a harness purlis types nothing into, Stop is not offered** (V100-71): its row says
 * why, and Close now is the way. Where purlis may not type for a reason of the moment (a
 * prompt, the person's keys), the row is offered and the answer says so.
 *
 * **A task already being stopped is not stopped a second time**: its first row says why, and
 * Close now ends it without waiting for its turn.
 */
export function taskEndRows(listed: readonly ListedChat[], stopping: readonly number[]): Offer[] {
  return listed
    .filter((chat) => chat.mode === "task")
    .flatMap((chat) => {
      const { session, name } = chat;
      // Each begins with the words its button on the breadcrumb's line draws.
      const stop = `Stop and get its report: task ${name}`;
      const close = `Close now: task ${name}`;
      return [
        stopping.includes(session)
          ? cannot(
              taskStopId(session),
              stop,
              `${name} is being stopped already, and has one short turn to say what it did. Close now ends it without waiting.`,
              name,
            )
          : chat.typed === false
            ? // V100-71: purlis types nothing into this harness, so there is no turn to give
              // it. Said on the row, which is not offered; Close now is.
              cannot(
                taskStopId(session),
                stop,
                `purlis does not type into ${chat.harness ?? "the program this task runs"}, so it cannot ask ${name} for a report. Close now ends it.`,
                name,
              )
            : {
                ...can(
                  taskStopId(session),
                  stop,
                  { verb: "endTask", session, way: "report" },
                  name,
                ),
                note: STOPS_THE_TASK,
              },
        {
          ...can(taskCloseId(session), close, { verb: "endTask", session, way: "now" }, name),
          note: CLOSES_THE_TASK,
        },
      ];
    });
}

/**
 * **A row for each task** (#1499, V100-49), so the palette's search finds a task as it finds a
 * tab: `chat.show:<session>`, which shows the task as its row in the Chats list does (#1486,
 * #4757). Its title says where it works and who asked, so either finds it. **Every task,
 * shown or not**: a task on screen may be in a pane it was pressed into, and has no `Switch to
 * tab` row of its own, so leaving it out would make the one the person is looking at the one
 * the palette cannot find.
 */
export function taskRows(listed: readonly ListedChat[]): Offer[] {
  return listed
    .filter((chat) => chat.mode === "task")
    .map((chat) => {
      const asker = chat.from === null ? "" : `, asked by ${chat.from}`;
      return {
        ...can(
          taskShowId(chat.session),
          `Show task ${chat.name} in ${chat.workspace}${asker}`,
          { verb: "showChat", session: chat.session },
          chat.name,
        ),
        // Found by its number (#6213), in whichever workspace it works.
        chat: chat.session,
      };
    });
}

/**
 * **A row for each chat no tab of this window holds** (#6213): `chat.show:<session>`, as a
 * task's, so a chat of any workspace of the project is found by its number, or its name, and
 * shown where it works. A task has its own row ({@link taskRows}), and a chat with a tab here
 * its `Switch to tab` row.
 */
export function tablessRows(listed: readonly ListedChat[]): Offer[] {
  return listed
    .filter((chat) => chat.mode !== "task" && !chat.tab)
    .map((chat) => ({
      ...can(
        taskShowId(chat.session),
        `Show chat ${chat.name} in ${chat.workspace}`,
        { verb: "showChat", session: chat.session },
        chat.name,
      ),
      chat: chat.session,
    }));
}

/**
 * **A row for each chat a chat's work was handed off to** (#1492, V100-69):
 * `chat.handed:<from>:<to>`, which goes to that chat as pressing its own row does. The
 * keyboard's way to where the work went: the words on the row of the chat it came from are a
 * pointer's, name only the newest, and are a tooltip on one line. The row's menu lists these
 * for its chat, the newest first, and the palette finds them by either chat's name.
 */
export function handedOffRows(listed: readonly ListedChat[]): Offer[] {
  const named = new Map(listed.map((chat) => [chat.session, chat.name]));
  return [...handedOff(listed)].flatMap(([from, went]) => {
    const by = named.get(from);
    // A chat that has closed has no row to hold a menu, and its handoffs say `from` it.
    if (by === undefined) return [];
    return went.map((chat) =>
      can(
        handedOffId(from, chat.session),
        `Go to ${chat.name} (handed off to by ${by})`,
        { verb: "showChat", session: chat.session },
        chat.name,
      ),
    );
  });
}

/** The catalogue's id for the row that goes to chat `to`, which chat `from` handed off to. */
export function handedOffId(from: number, to: number): string {
  return `${handedPrefix(from)}${to}`;
}

/** What starts the id of every Go to row of chat `from`'s, the chats its work went to. */
function handedPrefix(from: number): string {
  return `chat.handed:${from}:`;
}

/** The catalogue's id for the row that shows a task. */
export function taskShowId(session: number): string {
  return `chat.show:${session}`;
}

/** The catalogue's id for Restart chat on a chat's row in the Chats list. */
export function restartId(session: number): string {
  return `chat.restart:${session}`;
}

/** The catalogue's id for Restart chat without the sandbox… (#7612). */
export function unsandboxId(session: number): string {
  return `chat.unsandbox:${session}`;
}

/** The catalogue's id for Restart chat in the sandbox (#7612). */
/** The id of a chat's row that says whether its tasks are passed its start without the sandbox
 *  (#7612 part 2). */
export function passOnId(session: number): string {
  return `chat.passon:${session}`;
}

export function sandboxId(session: number): string {
  return `chat.sandbox:${session}`;
}

/** The catalogue's id for Hibernate chat on a chat's row (SC-4a, #7630). */
export function hibernateId(session: number): string {
  return `chat.hibernate:${session}`;
}

/** One open chat the catalogue offers a chat's rows for (#4753), by its number. */
export type ChatHere = { session: number; name: string };

/**
 * **Every open chat of the project, with a tab or without** (#4753): each pane's chat, in the
 * strip's order, then every chat of the Chats list no pane shows. A chat's rows are built for
 * each, so a chat with no tab has every row a chat with one has. Named as its tab names it
 * where it is its tab's own, else as the Chats list does.
 */
export function chatsHere(now: Pick<Now, "tabs" | "listed" | "nameOf" | "endedHere">): ChatHere[] {
  const named = new Map<number, string>();
  // A chat ended on purpose is here only while its pane still shows it (#5019): a list read
  // before its end does not bring it back.
  const ended = new Set(now.endedHere ?? []);
  for (const tab of now.tabs.order) {
    const own = chatOf(now.tabs, tab);
    for (const { session } of panesOf(now.tabs, tab)) {
      if (named.has(session)) continue;
      const listed = now.listed?.find((chat) => chat.session === session)?.name;
      named.set(
        session,
        session === own ? now.tabs.byId[tab].name : (listed ?? now.nameOf(session)),
      );
    }
  }
  for (const chat of now.listed ?? [])
    if (!named.has(chat.session) && !ended.has(chat.session)) named.set(chat.session, chat.name);
  return [...named].map(([session, name]) => ({ session, name }));
}

/** Why Start fresh cannot run on a chat nothing it read has changed under (NO-3, #4753). */
export const FRESH_UNCHANGED =
  "Nothing it read at its start has changed in the project since, so there is nothing new to start on.";

/**
 * **A chat's rows, one set per chat, keyed by its number** (#4753, spec #4750). The rows a
 * chat's pane head's ⋯, its sidebar row's ⋯ and right-click, and the palette all read
 * (`menuOn({ on: "chat" })`), so a chat with no tab has the whole list, and one in a split acts
 * on itself, never on its tab's first pane. The palette's words are the menu's with the chat's
 * name put in.
 *
 * **Kind hides, state disables** (`command-table.md`, rule 2): a row that cannot mean anything
 * for this kind of chat is not made (a shell has no Use skill, Ask, Restart, Start fresh or
 * Move to; a task has no End…), and a row that applies but cannot run now is made unavailable
 * with its reason (Start fresh while nothing it read has changed; End… while it restores).
 */
function chatRows(now: Now): Offer[] {
  const offers: Offer[] = [];
  const askedBy = now.askedBy ?? askedByOf(now.listed ?? []);
  const front = chatInFront(now.tabs);
  // **Where policy locks all dispatch there is no Ask row on any chat**, and one row that
  // cannot run says why, in the palette, where a person looks for an action that has gone.
  const askLocked = now.ask?.locked ?? null;
  if (askLocked !== null) offers.push(cannot(ASK_LOCKED_ID, "Ask a persona…", askLocked));
  const endedHere = new Set(now.endedHere ?? []);
  // The chats a pane draws, whose screens have links to list (#6332).
  const drawn = new Set(
    now.tabs.order.flatMap((tab) => panesOf(now.tabs, tab).map((one) => one.session)),
  );
  const focused = focusedChat(now.tabs);
  /**
   * **Links in this pane…** (#6332, spec #6208 D10): the links on its pane's screen, to pick
   * from by the keyboard, on its list's Open ▸ and in the palette, as Use skill… is (#4753). A
   * chat no pane draws has no screen to list. ⇧⌘L is said on the focused pane's row alone.
   */
  const linksRow = (session: number, name: string): Offer[] =>
    drawn.has(session)
      ? [
          {
            ...can(chatLinksId(session), `Links in ${name}…`, { verb: "listLinks", session }, name),
            ...(session === focused ? { keyHere: true as const } : {}),
          },
        ]
      : [];
  for (const { session, name } of chatsHere(now)) {
    // **A chat ended on purpose that its pane still shows** (#5019): the core has closed it, so
    // only what reads it is left, its Activity and its Network, and its pane's links (#6488).
    // The ended band's Resume and Clear pane are its ways out, and no End… is offered a second
    // time.
    if (endedHere.has(session)) {
      offers.push(...linksRow(session, name), ...readingRows(session, name));
      continue;
    }
    // A shell runs no harness: no tool with skills, no profile to ask a persona on.
    const harnessed = now.askable?.(session) ?? false;
    const task = askedBy(session) !== undefined;

    // **Its state now, first** (ADR 0064): a chat wrapping up offers to stop. Cancelling ends
    // nothing, so it is above the line.
    if ((now.wrappingUp ?? []).includes(session))
      offers.push({
        ...can(
          smartCloseCancelId(session),
          `Cancel smart close of ${name}`,
          { verb: "cancelSmartClose", session },
          name,
        ),
        note: "The chat stays open and running.",
      });

    // **Rename chat…** (charter-app#254, #5343): its dialog, wherever it is asked for. A tab's
    // own Rename… is the tab's row (`tab.rename`), whose dialog says when it renames the chat.
    offers.push(
      can(renameId(session), `Rename chat ${name}…`, { verb: "renameChat", session }, name),
    );

    offers.push(...linksRow(session, name));

    // **Move…** (#4764): the keyboard's drag of the chat, as its row's drag is the pointer's.
    // Every chat's, as Rename is; ⌘⇧M on its row or its pane does the same.
    offers.push({
      ...can(
        moveToChatId(session),
        `Move chat ${name}…`,
        { verb: "moveTo", source: { kind: "chat", session } },
        name,
      ),
      note: MOVE_WITH_KEYS_NOTE,
    });

    // **Use skill…** (#2775), behind the Skill studio's flag. It opens a picker and types
    // nothing until a skill is picked, so it sits above the line; the key registry's
    // `chat.useSkill` presses the focused chat's.
    if (now.skillStudio && harnessed)
      offers.push({
        ...can(usingSkillId(session), `Use skill in ${name}…`, { verb: "useSkill", session }, name),
        note: "One of its skills, typed into it for you to send.",
      });

    // **Ask {persona}…**: one row per persona the project has finished. It opens a dialog and
    // starts nothing until that is answered. A pair policy locks is a row that cannot run, with
    // policy's own sentence, off the menu ({@link askRows} lists what can run).
    if (now.ask !== undefined && askLocked === null && harnessed)
      for (const persona of now.ask.personas) {
        const title = `Ask ${persona} from ${name}…`;
        const locked = now.ask.locked_for?.find(
          (one) => one.session === session && one.persona === persona,
        );
        offers.push(
          locked !== undefined
            ? cannot(askId(session, persona), title, locked.why, name)
            : {
                ...can(
                  askId(session, persona),
                  title,
                  { verb: "askPersona", session, persona },
                  name,
                ),
                note: `A task starts as ${persona}, and its report comes back to ${name}.`,
              },
        );
      }

    // **Its work link** (V60, ADR 0088 §3). Above the line: it ends nothing, and an unlink only
    // ends the link. A chat that is not in a workspace has no row (§4).
    if (now.linkable?.(session) ?? false) {
      offers.push({
        ...can(
          workLinkId(session),
          `Link ${name} to a work item…`,
          { verb: "linkWorkItem", session },
          name,
        ),
        note: `Chat ${name}`,
      });
      const item = now.workItems?.[session];
      if (item !== undefined)
        offers.push({
          ...can(
            workUnlinkId(session),
            `Unlink ${name} from ${item}`,
            { verb: "unlinkWorkItem", session },
            name,
          ),
          note: `Chat ${name} · ${workItemSaid(item)}`,
        });
    }

    // **Its Activity** (#1495) and **its Network** (#1662), each in a tab of its own. They only
    // read, so they sit above the line.
    if (harnessed) offers.push(...footRows(now, session, name));
    // **An ended task's `↳ from`** (#5366): the core lists it no more, so no harness is asked of
    // it, but the chat that asked it is still there to go to.
    else if (now.endedAskedBy?.has(session)) {
      const asker = askerRow(now, session, name, now.endedAskedBy.get(session));
      if (asker !== undefined) offers.push(asker);
    }
    offers.push(...readingRows(session, name));

    // **Restart**: the chat's program ends and starts again on the same conversation, with the
    // project's settings as they are now. Mid-turn it waits for the turn to end, and the row
    // says so (`midTurn`); a chat that reports no state restarts at once (`noState`). A shell
    // has no conversation, and no row. A task is asked first, where the person is.
    const restartable = now.restartable?.(session) ?? false;
    if (restartable)
      offers.push({
        ...can(restartId(session), `Restart chat ${name}`, { verb: "restartChat", session }, name),
        note: RESTART_NOTE,
        midTurn: { session, title: `Restart chat ${name} when this turn ends` },
        noState: { session, note: restartNoteNoState(name) },
      });

    // **Its sandbox, switched** (#7612): a restart without it, or, for a chat that runs without
    // it, a restart in it, in the same place. Each asks first. Where a restart would switch
    // nothing the row is off and says why, in the chat's list alone: the palette has no such row.
    const toSwitch = restartable ? now.sandboxSwitch?.(session) : undefined;
    if (toSwitch !== undefined) {
      const without = toSwitch.to === "without";
      const id = without ? unsandboxId(session) : sandboxId(session);
      const title = without
        ? `Restart chat ${name} without the sandbox…`
        : `Restart chat ${name} in the sandbox`;
      offers.push(
        toSwitch.held === undefined
          ? can(
              id,
              title,
              { verb: without ? "restartWithoutSandbox" : "restartInSandbox", session },
              name,
            )
          : { ...cannot(id, title, toSwitch.held, name), menuOnly: true },
      );
    }

    // **What it passes on to its tasks** (#7612 part 2): for a chat the person runs without the
    // sandbox, whether its own persona's tasks run without it too. The one that turns it on asks
    // first; keeping them sandboxed is one press.
    const passes = now.passOn?.(session);
    if (passes !== undefined)
      offers.push(
        can(
          passOnId(session),
          passes.runs
            ? `Keep chat ${name}'s ${passes.persona} tasks sandboxed`
            : `Run chat ${name}'s ${passes.persona} tasks without the sandbox…`,
          { verb: "passOn", session, run: !passes.runs, persona: passes.persona },
          name,
        ),
      );

    // **Hibernate** (SC-4a, #7630): the chat's program ends at a turn boundary and its
    // conversation is kept; Restart chat is its Resume. Where it may not be hibernated the core
    // says why, in words, when it is pressed. A chat that may never be hibernated where it runs
    // has the row greyed, with the core's reason (#7877).
    const hibernateGreyed = now.hibernateGreyed?.(session);
    if (now.hibernatable?.(session) ?? false)
      offers.push({
        ...can(
          hibernateId(session),
          `Hibernate chat ${name}`,
          { verb: "hibernateChat", session },
          name,
        ),
        note: HIBERNATE_NOTE,
      });
    else if (hibernateGreyed !== undefined)
      offers.push(cannot(hibernateId(session), `Hibernate chat ${name}`, hibernateGreyed, name));

    // **Start fresh** (NO-3, charter#369): for a chat the project's instructions changed under
    // since it started, and greyed with its reason for any other chat with a conversation. It
    // ends the chat's program, so it is asked about first and drawn in the danger colour.
    const files = now.planeUpdated?.[session] ?? [];
    if (files.length > 0 || (now.conversational?.(session) ?? restartable)) {
      const title = `Start chat ${name} fresh`;
      if (files.length === 0) offers.push(cannot(freshId(session), title, FRESH_UNCHANGED, name));
      // **A task** (#1489, #1609): a fresh start is a new conversation, and a task's brief is
      // in the one it has. Where the core hands the brief again it runs, and says so.
      else if (task)
        offers.push(
          (now.tasksStartFresh ?? TASKS_START_FRESH)
            ? {
                ...can(freshId(session), title, { verb: "startFresh", session }, name),
                note: `Changed since it started: ${files.join(", ")}. ${TASK_FRESH_NOTE}`,
              }
            : cannot(freshId(session), title, TASK_NOT_FRESH, name),
        );
      else
        offers.push({
          ...can(freshId(session), title, { verb: "startFresh", session }, name),
          note: `Changed since it started: ${files.join(", ")}`,
        });
    }

    // **Move to runner and Move here** (#2048): one row per place the chat can move. It ends
    // nothing by itself: the move is prepared while the chat works and happens at its next
    // pause. The other chats of its workspace move with it (#3453), so the row names them.
    const others = now.movesWith?.(session) ?? [];
    const together = others.length === 0 ? "" : ` with ${namesListed(others)}`;
    for (const to of now.movesTo?.(session) ?? []) {
      const here =
        (now.clonesComeBack?.(session) ?? false) ? MOVE_HERE_WITH_CLONES_NOTE : MOVE_HERE_NOTE;
      const note = to === null ? here : MOVE_TO_RUNNER_NOTE;
      offers.push({
        ...can(
          moveId(session, to),
          to === null
            ? `Move chat ${name}${together} here`
            : `Move chat ${name}${together} to pool ${to}`,
          { verb: "moveChat", session, to },
          name,
        ),
        note: others.length === 0 ? note : `${note} ${MOVE_TOGETHER_NOTE}`,
      });
    }
    // **No pool to move to yet** (#4484, spec #4469 story 8): Pool setup, which ends with one.
    if (now.plane !== undefined && (now.movesOnceAPoolIsSetUp?.(session) ?? false))
      offers.push({
        ...can(
          poolSetupMoveId(session),
          `Move chat ${name} to a pool…`,
          { verb: "openPoolSetup", plane: now.plane },
          name,
        ),
        note: MOVE_ONCE_SET_UP_NOTE,
      });

    // **Merge its branch** (#4851, `command-table.md` row 24): for a chat working in a branch
    // folder purlis cut, whatever its kind. Merging is fast-forward only and never pushes, so it
    // is above the line; its folder's removal is below it ({@link chatBranchRemoveRows}).
    const merge = branchRow(now, session, name, branchMergeId(session), "merge", front);
    if (merge !== undefined) offers.push(merge);

    // **End…** (#4753): the chat's own row, never a tab's. It asks first (`EndingChat`: Cancel,
    // End, Smart close). A task ends by its own two rows instead, and a chat still restoring has
    // no program to end yet.
    if (!task)
      offers.push(
        (now.restoring ?? []).includes(session)
          ? cannot(endId(session), `End chat ${name}…`, RESTORING_HAS_NO_CLOSE, name)
          : {
              ...can(endId(session), `End chat ${name}…`, { verb: "endChat", session }, name),
              note: ENDS_IT,
            },
      );
  }
  return offers;
}

/**
 * **What a chat's pane foot presses, where the chat's list had no row for it** (#5204, spec #5191
 * story 37): the card of its harness, its workspace, the chat it came from, its skills and what
 * the Skill studio started it for. Each opens or goes to something and changes nothing. A chat
 * with none of a thing has no row for it, so the foot says that thing in words.
 */
function footRows(now: Now, session: number, name: string): Offer[] {
  const offers: Offer[] = [];
  const card = now.cardOf?.(session);
  if (card !== undefined)
    offers.push({
      ...can(
        chatHarnessId(session),
        `${card.label} (${name})`,
        { verb: "openView", view: harnessCardView(card.name), title: card.label },
        card.label,
      ),
      note: `What a chat on ${card.title} can and cannot do in this project, in a tab of its own.`,
    });
  const listed = now.listed?.find((chat) => chat.session === session);
  if (listed !== undefined) {
    // A chat at the plane's root lists the root's own word: its workspace there is `OUTSIDE`.
    const workspace = now.workspaces.includes(listed.workspace) ? listed.workspace : OUTSIDE;
    const title = `Focus workspace ${listed.workspace} (${name})`;
    offers.push(
      workspace === now.focused
        ? cannot(chatWorkspaceId(session), title, "It is already focused.", listed.workspace)
        : can(
            chatWorkspaceId(session),
            title,
            { verb: "focusWorkspace", workspace },
            listed.workspace,
          ),
    );
  }
  // A listed chat says its own lineage; only one the core lists no more is had from its pane.
  const parent = listed === undefined ? now.endedAskedBy?.get(session) : listed.parent;
  const asker = askerRow(now, session, name, parent);
  if (asker !== undefined) offers.push(asker);
  if (now.skillStudio)
    offers.push(
      can(
        chatSkillsId(session),
        `Show skills of ${name}`,
        { verb: "showChatSkills", session },
        name,
      ),
    );
  if (now.studioOf?.(session) !== undefined)
    offers.push(
      can(
        chatStudioId(session),
        `Open in the Skill studio (${name})`,
        { verb: "openStudioChat", session },
        name,
      ),
    );
  return offers;
}

/** **`↳ from`'s row**: the chat `session` came from, `parent`, while it is listed; none once it
 *  has closed, and the foot says it in words. */
function askerRow(
  now: Now,
  session: number,
  name: string,
  parent: number | null | undefined,
): Offer | undefined {
  const asker = now.listed?.find((chat) => chat.session === parent);
  return asker === undefined
    ? undefined
    : can(
        askerId(session),
        `Go to ${asker.name} (${name} came from it)`,
        { verb: "showChat", session: asker.session },
        asker.name,
      );
}

/** **A chat's Activity (#1495), Network (#1662) and Chat log (R-224) rows**: each opens a view in
 *  a tab of its own, and only reads. */
function readingRows(session: number, name: string): Offer[] {
  return [
    {
      ...can(
        activityId(session),
        `Activity of ${name}`,
        { verb: "openView", view: activityView(session), title: activityTitle(name) },
        name,
      ),
      note: `What ${name} and its tasks said to each other, in a tab of its own.`,
    },
    {
      ...can(
        networkId(session),
        `Network of ${name}`,
        { verb: "openView", view: chatNetworkView(session), title: chatNetworkTitle(name) },
        name,
      ),
      note: `What ${name} can reach now and what it was refused, in a tab of its own.`,
    },
    {
      ...can(
        chatLogId(session),
        `Chat log of ${name}`,
        { verb: "openView", view: chatLogView(session), title: chatLogTitle(name) },
        name,
      ),
      note: `${name}'s story: its start and its end, in a tab of its own.`,
    },
  ];
}

/** Why a chat's Branch rows cannot run where purlis has no project to reach the branch in. */
const NO_PROJECT_FOR_BRANCH = "purlis found no project, so it cannot reach a branch.";

/**
 * **The branch folder chat `session` works in, or why its Branch rows cannot run** (#4851).
 * `undefined` where it works in none, and has no Branch rows at all: a chat's folder is what
 * kind of chat it is, not a state it passes through (`command-table.md`, rule 2).
 */
function branchFolderOf(now: Now, session: number): { cut: Cut } | { why: string } | undefined {
  const at = now.worktreeOf?.(session);
  if (at === undefined) return undefined;
  if (now.plane === undefined) return { why: NO_PROJECT_FOR_BRANCH };
  return {
    cut: { workspace: at.workspace, repo: at.repo, piece: at.piece, branch: at.branch },
  };
}

/** What each of a chat's Branch rows does, and its words in the palette. */
const BRANCH_ROWS = {
  merge: {
    title: (name: string) => `Merge ${name}'s branch into its clone…`,
    does: (cut: Cut): Does => ({ verb: "mergeWorktree", cut }),
  },
  remove: {
    title: (name: string) => `Remove ${name}'s branch folder`,
    does: (cut: Cut): Does => ({ verb: "removeWorktree", cut, force: false }),
  },
  discard: {
    title: (name: string) => `Discard that work and remove ${name}'s branch folder anyway`,
    does: (cut: Cut): Does => ({ verb: "removeWorktree", cut, force: true }),
  },
} as const;

/**
 * **One of chat `session`'s Branch rows** (#4851), or `undefined` where it works in no branch
 * folder. Greyed with its reason where it cannot run, and marked {@link Offer.inFront} where its
 * chat is the one the keyboard is in.
 */
function branchRow(
  now: Now,
  session: number,
  name: string,
  id: string,
  row: keyof typeof BRANCH_ROWS,
  /** The chat the keyboard is in ({@link chatInFront}), worked out once per catalogue. */
  front: number | undefined,
): Offer | undefined {
  const folder = branchFolderOf(now, session);
  if (folder === undefined) return undefined;
  const { title, does } = BRANCH_ROWS[row];
  const offer =
    "cut" in folder
      ? can(id, title(name), does(folder.cut), name)
      : cannot(id, title(name), folder.why, name);
  return front === session ? { ...offer, inFront: true } : offer;
}

/** The chat shown in the pane that has the keyboard, if it shows one. */
function chatInFront(tabs: Tabs): number | undefined {
  const focused = focusedContent(tabs);
  return focused?.kind === "session" ? focused.session : undefined;
}

/**
 * **Remove its branch folder** (#4851, `command-table.md` row 25), for each chat working in
 * one: the folder goes and the branch stays (ADR 0072 §4). Below the line, with the rest that
 * takes something away, while its Merge is above it in {@link chatRows}: the catalogue's line
 * is what keeps Enter on a fresh palette off a removal. And **Discard and remove anyway** (row
 * 26) on the one chat whose removal the core has just refused, beside the row it refused and
 * nowhere before: absent rather than refused, for the reason `worktree.discard:<piece>` is.
 */
function chatBranchRemoveRows(now: Now): Offer[] {
  const offers: Offer[] = [];
  const front = chatInFront(now.tabs);
  const endedHere = new Set(now.endedHere ?? []);
  for (const { session, name } of chatsHere(now)) {
    if (endedHere.has(session)) continue;
    const remove = branchRow(now, session, name, branchRemoveId(session), "remove", front);
    if (remove === undefined) continue;
    offers.push({ ...remove, ...(remove.available ? { note: KEEPS_THE_BRANCH } : {}) });
    const discard = branchRow(now, session, name, branchDiscardId(session), "discard", front);
    if (now.refused === branchRemoveId(session) && discard?.available === true)
      offers.push(discard);
  }
  return offers;
}

/**
 * **Brief, for each task** (#1494, V100-45): `chat.brief:<session>`, which opens the panel
 * that shows the brief the task was sent, as it was sent. On the task's row menu in the Chats
 * list, on its tab's menu where it has a tab of its own, and in the palette. **A task only**:
 * a chat a person opened was sent nothing. It reads and changes nothing, so it is among a
 * menu's ordinary rows and never under its line.
 */
export function briefRows(listed: readonly ListedChat[]): Offer[] {
  return listed
    .filter((chat) => chat.mode === "task")
    .map((chat) => ({
      ...can(
        briefId(chat.session),
        `Brief of ${chat.name}`,
        { verb: "showBrief", session: chat.session },
        chat.name,
      ),
      note: BRIEF_SAYS,
    }));
}

/**
 * **Answer, for a task paused on a question to its asking chat** (#1496, #1551):
 * `chat.answer:<session>`, which opens a form that answers it as the person. On the task's row
 * menu in the Chats list, on its own tab's menu, and in the palette; a tab's menu offers it at
 * the end of the task's line. **Only while the task has an open question**, with its asking
 * chat or waiting on the person (#4564, spec #4551 story 30): the row is gone once it is
 * answered, and a form opened just before says so itself. It sends nothing:
 * the form's Send does, so it is among a menu's ordinary rows.
 */
export function answerRows(listed: readonly ListedChat[]): Offer[] {
  return listed
    .filter((chat) => chat.mode === "task" && (chat.question ?? null) !== null)
    .map((chat) => ({
      ...can(
        answerId(chat.session),
        `Answer ${chat.name}'s question`,
        { verb: "answerQuestion", session: chat.session },
        chat.name,
      ),
      note: ANSWER_SAYS,
    }));
}

/** The catalogue's id for a task's Answer row. */
export function answerId(session: number): string {
  return `chat.answer:${session}`;
}

/** What Answer says that its title cannot fit. */
export const ANSWER_SAYS =
  "Answer, as you, the question this task asked the chat that dispatched it. It carries on with your answer.";

/** The catalogue's id for a task's Brief row. */
export function briefId(session: number): string {
  return `chat.brief:${session}`;
}

/** What Brief shows that its title cannot fit. */
export const BRIEF_SAYS = "What this task was sent, as it was sent. Read-only.";

/** The catalogue's id for opening the task in front beside the chat that asked for it. */
export const BESIDE_ID = "chat.beside";

/** The catalogue's id for the row that opens task `session` beside the chat that asked for it
 *  (#1489): what Space on its row in the Chats list presses. */
export function besideId(session: number): string {
  return `chat.beside:${session}`;
}

/** The catalogue's id for the row that moves task `session` to a tab of its own (#1489). */
export function ownTabId(session: number): string {
  return `chat.own:${session}`;
}

/** The catalogue's id for the row that sends task `session` back out of its tab or pane. */
export function backId(session: number): string {
  return `chat.back:${session}`;
}

/**
 * **Whether a task's Start fresh runs** (#1609): the window half of lifting #1489's refusal.
 * On since the core's `Held::start_chat_fresh` hands a task its brief again (`rebrief::again`)
 * where the digest this launch kept confirms it, and refuses it otherwise, which the row's
 * question says as any refused act is.
 */
export const TASKS_START_FRESH = true;

/** What a task's Start fresh does that its title cannot fit (#1609). */
export const TASK_FRESH_NOTE =
  "A task starts again on the brief it was given, where purlis can confirm it, and still owes its report.";

/** Why a task is not started fresh: the core's own sentence (`A_TASK_IS_NOT_STARTED_FRESH`). */
export const TASK_NOT_FRESH =
  "This chat is a task, and a fresh start would drop the brief it was given. Restart chat keeps its conversation. To change what it was asked, stop it and ask again.";

/** What moving a task to its own tab does that its title cannot fit. */
export const OWN_TAB_NOTE =
  "It gets a tab on the strip with − in place of ×. − sends it back and ends nothing. Its row in the Chats list stays.";

/** What opening a task beside the chat that asked for it does that its title cannot fit. */
export const BESIDE_NOTE =
  "Splits the pane of the chat it opens beside: that chat on one side, the task on the other. Space on its row in the Chats list.";

/** What sending a task back does that its title cannot fit. */
export const BACK_NOTE = "Nothing ends. Its row in the Chats list stays.";

/** Why Space on a row of the Chats list does nothing for a chat that is not a task. */
export const ONLY_A_TASK_OPENS_BESIDE =
  "Only a task opens beside the chat that asked for it. Press Enter to show this chat.";

/**
 * **What sending a task back is called** (#1489, #5667): out of a tab of its own or a pane
 * beside a chat, back to being its row in the Chats list, which never left (`BACK_NOTE`). One
 * title wherever it is pressed: its minimise, its menus, the palette and its tab's chip.
 *
 * **It names no chat, on purpose** (#5679). Opening beside names the chat because the pane
 * opens next to that chat's. Sending back lands on the task's own row, wherever the Chats list
 * draws it: under the chat that asked while that chat is open, and at the top, marked "asked
 * by … (closed)", once it is not. The asker's name would not change what the press does. It
 * would give the title a second form that moves when the asker closes, and every place that
 * says it would need the list of open chats to choose between the two.
 */
export function backTitle(name: string): string {
  return `Send ${name} back to its row`;
}

/**
 * **Where a task is drawn, as rows** (#1489, V100-38): for each task, a row that moves it to a
 * tab of its own, one that opens it beside the chat that asked for it, and, while it has a tab
 * or a pane of its own, one that sends it back. The rows a task's menu in the Chats list, its line in its
 * tab's menu and its pane's controls all press, and what the palette lists.
 *
 * A row that cannot run stays, with its reason: a task already in its own tab, one already
 * beside it, one whose asker has no pane in this window to open it beside.
 */
export function placeRows(
  tabs: Tabs,
  listed: readonly ListedChat[],
  nameOf: (session: number) => string,
): Offer[] {
  const askedBy = askedByOf(listed);
  return listed
    .filter((chat) => chat.mode === "task")
    .flatMap((chat) => {
      const { session, name } = chat;
      const placed = placedOf(tabs, session, askedBy);
      const home = returnsTo(tabs, session, askedBy);
      const own = `Move ${name} to its own tab`;
      const beside =
        home === undefined
          ? `Open ${name} beside the chat that asked for it`
          : `Open ${name} beside ${nameOf(home.own)}`;
      const rows: Offer[] = [
        placed === "tab"
          ? cannot(ownTabId(session), own, `${name} is in a tab of its own.`, name)
          : {
              ...can(ownTabId(session), own, { verb: "ownTab", session }, name),
              note: OWN_TAB_NOTE,
            },
        home === undefined
          ? cannot(
              besideId(session),
              beside,
              `${chat.from ?? "The chat that asked for it"} has no tab in this window, so there is nothing to open ${name} beside.`,
              name,
            )
          : placed === "beside"
            ? cannot(besideId(session), beside, `${name} is open beside it.`, name)
            : {
                ...can(besideId(session), beside, { verb: "beside", session }, name),
                note: BESIDE_NOTE,
              },
      ];
      if (placed !== undefined)
        rows.push({
          ...can(backId(session), backTitle(name), { verb: "sendBack", session }, name),
          note: BACK_NOTE,
        });
      return rows;
    });
}

/**
 * **Open the task in front beside the chat that asked for it** (`chat.beside`, #1499, #1489,
 * #5679): the palette's row for the task the focused pane shows. Space on a row of the Chats
 * list presses that row's own (`besideId`), so what opens is the row the key was pressed on.
 */
function besideInFront(
  tabs: Tabs,
  listed: readonly ListedChat[],
  nameOf: (session: number) => string,
): Offer {
  const title = "Open the task in front beside the chat that asked for it";
  const askedBy = askedByOf(listed);
  const shown = focusedChat(tabs);
  if (shown === undefined || askedBy(shown) === undefined)
    return cannot(
      BESIDE_ID,
      title,
      "The chat in front is not a task. Space on a task's row in the Chats list opens it beside the chat that asked for it.",
    );
  const home = returnsTo(tabs, shown, askedBy);
  if (home === undefined)
    return cannot(
      BESIDE_ID,
      title,
      `The chat that asked for ${nameOf(shown)} has no tab in this window, so there is nothing to open it beside.`,
    );
  if (placedOf(tabs, shown, askedBy) === "beside")
    return cannot(BESIDE_ID, title, `${nameOf(shown)} is open beside ${nameOf(home.own)}.`);
  return {
    ...can(BESIDE_ID, title, { verb: "beside", session: shown }),
    note: BESIDE_NOTE,
  };
}

/** What stopping everything below does that its title cannot fit. */
export const BELOW_TOO =
  "Every task it asked for, and every task those asked for, deepest first. A chat it handed work off to is not one of them, and nothing outside them is touched.";

/** What Stop does that its title cannot fit. */
export const STOPS_IT =
  "A chat another chat started gets one short turn to write what it did, then it ends. The chat that asked is told you stopped it.";

/** **Move to new window** on tab `tab` (#4768). */
export function toNewWindowId(tab: number): string {
  return `tab.newWindow:${tab}`;
}

/** **Move to window ▸ <window>** on tab `tab` (#4768). */
export function toWindowId(tab: number, to: number): string {
  return `tab.toWindow:${tab}:${to}`;
}

/** **Move to new window** on the focused pane (#4768). */
export const PANE_TO_NEW_WINDOW = "pane.newWindow";

/** **Move to window ▸ <window>** on the focused pane (#4768). */
export function paneToWindowId(to: number): string {
  return `pane.toWindow:${to}`;
}

/** **A window of the project, as Move to window names it** (#4768): its project window, or a
 *  tab window by its number. The one place it is written; a submenu's row says it as a sentence
 *  starts ({@link windowSaid}). */
export function windowNamed(window: number): string {
  return window === 0 ? "the project window" : `tab window ${window}`;
}

/** {@link windowNamed} as a row of the Move to window submenu says it: "Project window". */
export function windowSaid(window: number): string {
  const named = windowNamed(window).replace(/^the /, "");
  return named.charAt(0).toUpperCase() + named.slice(1);
}

/** What Move to new window does, which its title cannot fit. */
const TO_WINDOW_NOTE =
  "Its panes, in a tab window of this project. Closing that window brings it back, and nothing ends.";

/** Why an empty pane has no Move to window row (#4768). */
const EMPTY_PANE_STAYS = "An empty pane has nothing to move.";

/** Why a tab of only empty panes has no Move to window row (#4768). */
const EMPTY_TAB_STAYS = "An empty tab has nothing to move.";

/** A chat's Merge its branch row (#4851). */
export function branchMergeId(session: number): string {
  return `chat.branch.merge:${session}`;
}

/** A chat's Remove its branch folder row (#4851). */
export function branchRemoveId(session: number): string {
  return `chat.branch.remove:${session}`;
}

/** A chat's Discard and remove anyway, once its removal was refused (#4851). */
export function branchDiscardId(session: number): string {
  return `chat.branch.discard:${session}`;
}

/** The catalogue's id for a chat's Stop row (#1448). */
export function stopId(session: number): string {
  return `chat.stop:${session}`;
}

/** The catalogue's id for a chat's Stop-and-everything-below row (#1448). */
export function stopBelowId(session: number): string {
  return `chat.stop.below:${session}`;
}

/** The catalogue's id for a session's Stop all tasks row (#1498). */
export function stopAllId(session: number): string {
  return `chat.stop.tasks:${session}`;
}

/** What Stop all tasks does that its title cannot fit. */
export const STOPS_ALL =
  "Every task it asked for that is still at work, and every task those asked for, deepest first. Each gets one short turn to say what it did, and is told of as stopped by you. The chat itself keeps running.";

/** The catalogue's id for a stopped smart close's Dismiss row (SI-8f). */
export function dismissId(session: number): string {
  return `needs.dismiss:${session}`;
}

/** What starts the id of every Move row of the memory `key` (#1190). */
const movePrefix = (key: string) => `memory.move:${key}:`;

/**
 * The catalogue's id for moving the memory `key` into the store `to` (#1190, D-1190-1):
 * `memory.move:<key>:<store>`, the store as {@link scopeKey} names it. A memory's key and a
 * store's are both slashes and names, never a colon, so the last colon is where the store
 * starts and the prefix up to it is this memory's alone.
 */
export function memoryMoveId(key: string, to: MemoryScope): string {
  return `${movePrefix(key)}${scopeKey(to)}`;
}

/**
 * One memory's rows (SI-9b, ADR 0065 Q12): Open, Edit and Delete, named for its store and slug
 * (`memory.<verb>:<key>`), and a Move into each of `stores` but its own (#1190). The catalogue
 * carries them for every open memory tab; a list of memories adds them for its own rows, whose
 * titles it has — a persona's tab, and SI-9c's workspace and shared lists.
 *
 * **A Move row says who reads the store it moves into** where the project publishes that store:
 * a persona's, shared memory, or the journal of one of the `live` workspaces
 * (`memoryMoves.publishedSaid`, worded with the tab's Move help). It asks nothing more than the
 * tab's Move asks: a pick of the store, then the move, with Undo after.
 */
export function memoryOffers(
  ref: MemoryRef,
  title: string,
  stores: readonly MemoryScope[] = [],
  /** The project's LIVE workspaces, whose journals it publishes (#1190). */
  live: readonly string[] = [],
): Offer[] {
  const key = memoryKey(ref);
  const here = scopeKey(ref.scope);
  const moves = stores
    .filter((to) => scopeKey(to) !== here)
    .map((to): Offer => {
      const row = can(
        memoryMoveId(key, to),
        `Move memory to ${memoryOf(to)}: ${title}`,
        { verb: "moveMemory", ref, title, to },
        title,
      );
      const said = publishedSaid(to, live);
      return said === undefined ? row : { ...row, note: said };
    });
  return [
    can(
      `memory.open:${key}`,
      `Open memory: ${title}`,
      { verb: "openMemory", ref, title, keep: false },
      title,
    ),
    can(`memory.edit:${key}`, `Edit memory: ${title}`, { verb: "editMemory", ref, title }, title),
    {
      ...can(
        `memory.delete:${key}`,
        `Delete memory: ${title}`,
        { verb: "archiveMemory", ref, title },
        title,
      ),
      note: "Moves it to the store's archive. Undo puts it back.",
    },
    ...moves,
  ];
}

/**
 * The memory `key`'s Move rows, in the catalogue's order: what a row's "Move to ▸" submenu
 * draws (#1190). A scan, as {@link curateRows} is and for its reason: which stores a project has
 * is not a list of ids known ahead, and the submenu is drawn only while its menu is open.
 */
export function moveRows(key: string, offers: Catalogued): Offer[] {
  const prefix = movePrefix(key);
  const rows: Offer[] = [];
  for (const [id, offer] of offers) if (id.startsWith(prefix)) rows.push(offer);
  return rows;
}

/** The memory a row opens — its key, out of the row's `memory.open:<key>` — or `undefined`. */
export function memoryKeyRun(runs: string | null | undefined): string | undefined {
  const prefix = "memory.open:";
  return runs?.startsWith(prefix) ? runs.slice(prefix.length) : undefined;
}

/**
 * **A memory list's own rows** (SI-9b, SI-9c): Open, Edit and Delete for each memory row in
 * `blocks`, named for its store and slug and titled with its row's words. The catalogue has no
 * list of every memory in the plane, and needs none: the list that draws the row supplies its
 * rows — a persona's tab, the shared list, a workspace's Memory section, all through this.
 */
export function listedMemoryOffers(
  blocks: readonly PanelBlock[],
  /** The project's stores, for each row's Move rows (#1190): none while they are unread. */
  stores: readonly MemoryScope[] = [],
  /** The project's LIVE workspaces, for what a Move row into one's journal says (#1190). */
  live: readonly string[] = [],
  /** Why the project is read-only (#826): its Edit, Delete and Move rows are off with it. */
  readOnly?: string,
): Catalogued {
  return catalogued(
    readOnlyOffers(
      blocks.flatMap((block) =>
        block.kind !== "list"
          ? []
          : block.rows.flatMap((row) => {
              const ref = memoryRefOf(memoryKeyRun(row.runs) ?? "");
              return ref === undefined ? [] : memoryOffers(ref, row.text, stores, live);
            }),
      ),
      readOnly,
    ),
  );
}

/**
 * What a double-click on a row runs: the row a single click runs, **kept** where it opens a
 * preview (SI-9b, ADR 0065 Q1), and the same row otherwise — a row with no preview is its own
 * double-click.
 */
export function toKeep(offer: Offer): Offer {
  return offer.does.verb === "openMemory" && !offer.does.keep
    ? { ...offer, does: { ...offer.does, keep: true } }
    : offer;
}

/** How a chat's work item is shown: in its tab's tooltip, its pane's corner and its rows (V60). */
export function workItemSaid(key: string): string {
  return `Work item: ${key}`;
}

/** The catalogue's id for Cancel smart close of chat `session` (ADR 0064). */
export function smartCloseCancelId(session: number): string {
  return `chat.smartclose.cancel:${session}`;
}

/** The catalogue's id for a queued chat's Go row, for a surface drawing that row. */
export function showId(session: number): string {
  return `needs.show:${session}`;
}

/** The catalogue's id for a queued chat's Ignore row, for a surface drawing that row. */
export function ignoreId(session: number): string {
  return `needs.ignore:${session}`;
}

/**
 * What the queue's row says when nothing has asked for the operator.
 *
 * "Nothing needs you." is a claim about every chat on the plane, and a harness that cannot
 * report a question asked mid-turn makes it one charter cannot stand behind (charter-app#52,
 * measured on codex-cli 0.147.0). So it is said only when every open chat can say what it is
 * doing; otherwise the row says what is actually known, which is less.
 */
function nothingSaidSoFar(quiet: readonly string[]): string {
  if (quiet.length === 0) return "Nothing needs you.";
  const who =
    quiet.length === 1
      ? `${quiet[0]} can be waiting on you without saying so`
      : `${quiet.length} chats can be waiting on you without saying so`;
  return `Nothing has said it needs you — and ${who}.`;
}

/**
 * **The close of one pane of the tab in front** (`pane.close`), decided for that pane: the
 * catalogue's row is the focused pane's, and a pane's own corner draws its own (#1486).
 *
 * **Close pane clears the pane and ends nothing** (#4756), as a tab's close does: its chat, a
 * task it shows, or the view it holds goes on or goes, and nothing is asked.
 *
 * **A task's own pane is sent back** (#1489): the same id, a minimise, which ends nothing.
 */
export function paneCloseOf(
  tabs: Tabs,
  pane: number | undefined,
  nameOf: (session: number) => string,
  /** Who asked whom (`tabChats.askedByOf`): a task's own pane is sent back, never closed. */
  askedBy: AskedBy = () => undefined,
  /** The chats a launch has still to start (`restoring.rs`): none has a close yet. */
  restoring: readonly number[] = [],
): Offer {
  const front = tabs.inFront === undefined ? undefined : tabs.byId[tabs.inFront];
  const content =
    front === undefined
      ? undefined
      : contentsOf(tabs, front.id).find((one) => one.pane === pane)?.content;
  if (content?.kind === "view") return can("pane.close", "Close this view", { verb: "closePane" });
  // **A one-job program's pane has no close** (#4761; spec #4750 story 78): it goes when its
  // program exits, and a close would leave the program running with no pane to draw it.
  if (isOneJob(content)) return cannot("pane.close", PANE_CLOSE, ONE_JOB_STAYS);
  // An empty pane holds nothing (#4755): closing it only takes it away.
  if (content?.kind === "empty") return can("pane.close", PANE_CLOSE, { verb: "closePane" });
  if (front === undefined || content === undefined || pane === undefined)
    return cannot("pane.close", PANE_CLOSE, "No chat is in front, so there is no pane to close.");
  // **A task's own pane has a minimise and no close** (#1489): beside its session, or the one
  // pane of its own tab. It sends the task back, and ends nothing. Also while that pane shows
  // a task of the task: what goes back is the pane's own chat, with everything below it.
  if (askedBy(content.session) !== undefined)
    return {
      ...can(
        "pane.close",
        backTitle(nameOf(content.session)),
        { verb: "sendBack", session: content.session },
        nameOf(content.session),
      ),
      note: BACK_NOTE,
    };
  if (restoring.includes(content.session))
    return cannot("pane.close", PANE_CLOSE, RESTORING_HAS_NO_CLOSE);
  // **Close pane clears the pane and ends nothing** (#4756, spec #4750 story 17): its chat, and
  // a task it shows, go on in the sidebar.
  return { ...can("pane.close", PANE_CLOSE, { verb: "closePane" }), note: ONE_CHAT_GOES_ON };
}

/** Close pane's words (#4756), on the pane head's `×`, its menu and the palette. */
export const PANE_CLOSE = "Close this pane";

/** The two rows' ids, which their keys press (`taskKeys.TASK_KEY_ROW`). */
export const TAB_TASKS_ID = "tasks.menu";
export const PANE_BACK_ID = "pane.back";

/**
 * **The focused chat's tasks, and its pane's previous chat** (#4767, ruled on #4699; before it
 * #1487 and #4757): rows, so the palette lists them and says their keys, and ⌘⇧J and ⌘⇧H press
 * these rows and nothing of their own (`taskKeys.ts`). A tab's next and previous chat went with
 * the tab a chat no longer has.
 *
 * The tasks are those of the chat the focused pane shows, whichever chat that is: its tasks
 * running or finished. They open a menu of that chat's own tasks and nothing else's, and the
 * one picked is shown in the focused pane, as a press shows a chat (#5058).
 */
function tabChatRows(now: Now): Offer[] {
  const mac = onAMac();
  const titles = {
    tasks: "Show the focused chat's tasks",
    back: "Back to the chat this pane showed before",
  };
  const front = now.tabs.inFront === undefined ? undefined : now.tabs.byId[now.tabs.inFront];
  const shown = front === undefined ? undefined : focusedChat(now.tabs);
  if (front === undefined || shown === undefined) {
    const focused =
      front === undefined
        ? undefined
        : contentsOf(now.tabs, front.id).find((one) => one.pane === front.focused)?.content;
    const why =
      front === undefined
        ? "No chat is in front."
        : focused?.kind === "empty"
          ? "The pane in focus shows nothing, so it has no tasks."
          : "The pane in focus shows a view, not a chat, so it has no tasks.";
    return [
      cannot(TAB_TASKS_ID, titles.tasks, why),
      // ⌘⇧H still goes back from a pane a chat left empty (#4757): it remembers that chat.
      front !== undefined && focused?.kind === "empty"
        ? backRow(now, front, titles.back, mac)
        : cannot(PANE_BACK_ID, titles.back, why),
    ];
  }
  const asked = (now.listed ?? []).some((chat) => chat.mode === "task" && chat.parent === shown);
  const hasTasks = asked || (now.finished?.get(shown)?.length ?? 0) > 0;
  const name = now.nameOf(shown);
  return [
    hasTasks
      ? {
          ...can(TAB_TASKS_ID, titles.tasks, { verb: "showChatTasks", session: shown }),
          note: `The tasks ${name} asked for, to show in this pane. ${taskKeySaid("menu", mac)}.`,
        }
      : cannot(TAB_TASKS_ID, titles.tasks, `${name} has no tasks.`),
    backRow(now, front, titles.back, mac),
  ];
}

/**
 * **⌘⇧H's row** (#4757; spec story 86): the focused pane goes back to the chat it showed
 * before, and swaps back on a second press; where that chat is on screen in another pane, that
 * pane comes forward. Nothing ends. Greyed, saying why, where the pane showed nothing else or
 * that chat has ended.
 */
function backRow(now: Now, front: Tab, title: string, mac: boolean): Offer {
  const before = front.previous?.[front.focused];
  if (before === undefined)
    return cannot(PANE_BACK_ID, title, "This pane has shown no other chat yet.");
  const listed = now.listed?.some((chat) => chat.session === before) ?? false;
  if (!listed)
    return cannot(
      PANE_BACK_ID,
      title,
      `${now.nameOf(before)} has ended, so there is nothing to go back to.`,
    );
  return {
    ...can(PANE_BACK_ID, title, { verb: "paneBack" }),
    note: `Shows ${now.nameOf(before)} again. The chat on screen goes on. ${taskKeySaid("back", mac)}.`,
  };
}

/** The tab holding a session, or nothing when no tab does. */
function tabHolding(tabs: Tabs, session: number): number | undefined {
  return tabs.order.find((id) => panesOf(tabs, id).some((pane) => pane.session === session));
}

/** The rows the palette lists: the catalogue less the rows only a menu draws ({@link Offer}'s
 *  `menuOnly`). */
export function inPalette(offers: readonly Offer[]): Offer[] {
  return offers.filter((offer) => offer.menuOnly !== true);
}

/**
 * Whether a row survives what has been typed — a case-insensitive substring of what is
 * READABLE, which is the title and charter's own part of the id.
 *
 * **Never the reason.** That is charter's own sentence about why a row cannot run, and
 * matching it would make typing `plane` list every row that merely mentions one — a filter
 * answering a question nobody asked. `frame/palette.py` states it the same way about notes.
 *
 * **And the id only up to its colon.** Everything after it is a name — a tab's number, a
 * workspace's name, a session — which reaches the list through the TITLE, where the operator
 * can see it. Matching the whole id would make `7` list tab 17 and `alpha` list nothing it
 * does not already.
 *
 * JavaScript has no `casefold`, so this is `toLowerCase` on both sides: `ß` will not find
 * `ss`. Both sides get the same treatment, so a row is never unfindable by its own text.
 */
export function matches(query: string, offer: Offer): boolean {
  if (isTheChat(query, offer)) return true;
  const want = query.toLowerCase();
  const verb = offer.id.split(":")[0].toLowerCase();
  return offer.title.toLowerCase().includes(want) || verb.includes(want) || isAlso(want, offer);
}

/** Whether `query` asks for a chat by its number, `641` or `#641`, and this row goes to it. */
function isTheChat(query: string, offer: Offer): boolean {
  const number = chatNumberIn(query);
  return number !== undefined && offer.chat === number;
}

/** Whether `want`, lower-cased, is in one of the row's other words ({@link Offer.also}). */
function isAlso(want: string, offer: Offer): boolean {
  return (offer.also ?? []).some((word) => word.toLowerCase().includes(want));
}

/**
 * Whether the query found CHARTER'S OWN WORDS on this row, rather than only a name it
 * happens to carry.
 *
 * The title with the row's `name` taken out of it, plus charter's part of the id. `Switch to
 * tab release.3` answers no to `re` and yes to `switch`; `Search in files` has no name in it
 * and answers yes to `re`. A row with no name is always its own words.
 */
function byItsWords(query: string, offer: Offer): boolean {
  const want = query.toLowerCase();
  if (offer.id.split(":")[0].toLowerCase().includes(want)) return true;
  const words = offer.name ? offer.title.split(offer.name).join(" ") : offer.title;
  return words.toLowerCase().includes(want) || isAlso(want, offer);
}

/**
 * Whether this row is about the window AS IT STANDS, rather than about a thing it names.
 *
 * **It is the colon, and that is the same structural fact `matches` and `byItsWords` already
 * read.** An id with no colon is a verb with no object — `worktree.remove`, `pane.close`,
 * `chat.new`, `charter.quit` — and every one of those acts on what is in front of the
 * operator right now. An id with one names something else in the plane: a tab, a workspace, a
 * piece. This is not a tie-break invented for the ranking; it is the third use of the
 * distinction `Offer.id` is documented as carrying.
 *
 * **charter-app#174 is why it is used here.** Giving every piece of the focused workspace a
 * merge row put fifty rows of charter's own vocabulary between `re` and `Remove this chat's
 * worktree` — 4th of 62 to 54th of 164, measured. Every one of those fifty is a real row and
 * none of them is about the chat the operator is looking at. The rows in the way were not
 * somebody's chat names this time, which made it a different defect from #48 with the same
 * shape on screen; the operator does not get to care about the difference.
 */
function aboutWhatIsInFront(offer: Offer): boolean {
  return !offer.id.includes(":") || offer.inFront === true;
}

/**
 * The rows left after what has been typed, in the order they are shown.
 *
 * **Three stable groups, in this order, and inside each one the catalogue's own order:**
 *
 * 1. **The name you typed in FULL**, which is the row Enter runs.
 * 2. **A row your words found**, and inside that, **a row about what is in front before a row
 *    about something it names** (`aboutWhatIsInFront`).
 * 3. **A row that merely has those letters in somebody's name.**
 *
 * Still no score and still no cap: nothing is weighted, nothing moves relative to anything
 * else inside its group, and the same query always gives the same order. That matters at the
 * scale ADR 0026 writes the limits for, and both of the inner rules were bought with a
 * measurement:
 *
 * - **Group 2 before group 3 is charter-app#48.** At fifty chats `re` listed `Switch to tab
 *   release.3` and forty other names above `Remove this chat's worktree`.
 * - **The split inside group 2 is charter-app#174.** Giving every piece of the focused
 *   workspace its own merge row put fifty rows of charter's own vocabulary in front of the
 *   same target — 4th of 62 to 54th of 164, measured on the shape `actions.test.ts` builds.
 *   Those fifty are real rows about real worktrees and none of them is the one the operator
 *   is looking at. A regression with a respectable cause is still a regression, and #48's
 *   rule alone could not see this one: every row involved passes `byItsWords`.
 *
 * **It is ranking rather than filtering, and the measurement is why.** The tmux frame's
 * answer was to keep workspaces out of the browsable list; at fifty chats the rows burying
 * the verb are the TABS, which the frame kept, so dropping the workspaces would not have
 * moved the number it was meant to fix. The same holds one layer down: dropping the piece
 * rows would take a surface away to fix an ordering.
 */
export function narrow(query: string, offers: readonly Offer[]): Offer[] {
  const want = query.trim();
  if (want === "") return offers.filter((offer) => offer.whenTyped !== true);
  const kept = offers.filter((offer) => matches(want, offer));
  // **A chat asked for by its number comes before everything** (#6213): `641` is the chat a
  // coordinator named, never the title that happens to hold those digits.
  const numbered = kept.filter((offer) => isTheChat(want, offer));
  const whole = want.toLowerCase();
  const exact = kept.filter(
    (offer) => !numbered.includes(offer) && offer.title.toLowerCase() === whole,
  );
  const rest = kept.filter((offer) => !numbered.includes(offer) && !exact.includes(offer));
  const found = rest.filter((offer) => byItsWords(want, offer));
  return [
    ...numbered,
    ...exact,
    ...found.filter(aboutWhatIsInFront),
    ...found.filter((offer) => !aboutWhatIsInFront(offer)),
    // Not split again: group 3 is by definition the rows the query found only inside a NAME,
    // so every row in it has one — and a row with a name has a colon.
    ...rest.filter((offer) => !byItsWords(want, offer)),
  ];
}

/**
 * The row Enter is aimed at: the first one that CAN run, or `-1` when none can.
 *
 * Aiming at the first row full stop would put Enter on a refused row whenever one sorts
 * first — the operator presses it, nothing happens, and the palette looks broken rather than
 * honest. The reason is on the row either way.
 */
export function aim(rows: readonly Offer[]): number {
  return rows.findIndex((row) => row.available);
}

// ----------------------------------------------------------------------------------------
// the context menus
// ----------------------------------------------------------------------------------------

/**
 * The thing a context menu was opened ON.
 *
 * A menu is about one item, and this is the item. It never carries what the rows would DO —
 * only enough to name them — because what they do is the catalogue's answer and a menu that
 * carried its own copy would be the second answer this module exists to not have.
 */
export type MenuOn =
  /**
   * **One chat, by its number** (#4753): its one ordered list, which its pane head's ⋯, its
   * sidebar row's ⋯ and right-click, and the palette all show. A chat with no tab has it whole.
   */
  | { on: "chat"; session: number }
  /** **One tab, by its number**: the tab's own rows and no chat's (#4753, spec #4750). A tab
   *  holds a layout, and a chat's rows are the chat's, so a split tab never acts on the wrong
   *  chat. */
  | { on: "tab"; tab: number }
  | { on: "workspace"; workspace: string }
  /** The plane root's tab (SI-1): not a workspace, so a menu of its own. */
  | { on: "root" }
  | { on: "project"; plane: string }
  /** One worktree of the focused workspace, as the explorer's rows name it — the clone and
   *  the piece. Not a `Cut`: the workspace is the focused one on every surface that draws
   *  these, so carrying it would be a third copy of an answer the window already has. */
  | { on: "worktree"; repo: string; piece: string }
  | { on: "persona"; persona: string }
  /** One of the plane's vaults, by name — the Vaults panel's rows (SI-3). */
  | { on: "vault"; vault: string }
  /** One of the project's chats' browsers, by its program (#2022): a row under its chat, or
   *  under Pinned browsers once its chat has closed, with the chats it may be handed to. */
  | {
      on: "browser";
      program: string;
      handTo: readonly number[];
      /** The open chat it is of, whose browser timeline its menu opens (#2017). */
      session?: number;
    }
  /** One of the focused workspace's open todos, by slug — the Todos panel's rows (SI-3). The
   *  workspace is the focused one on the one surface that draws them. */
  | { on: "todo"; slug: string }
  /** One of the focused workspace's done todos, by slug (ADR 0106): the Todos view's struck
   *  rows. */
  | { on: "doneTodo"; slug: string }
  /** One session record, by its plane-relative path — the Sessions panel's rows (SI-8d). */
  | { on: "session"; path: string }
  /** One memory, by its tab's key (`memories.memoryKey`) — a persona's memory rows (SI-9b). */
  | { on: "memory"; key: string }
  /** One clone of the focused workspace, by name — the explorer's clone heading and the bottom
   *  bar's repo row. The path is the catalogue's, so the menu does not carry it. */
  | { on: "clone"; repo: string }
  /** One repo the focused workspace names that is not cloned here — the explorer's "Not
   *  cloned here" rows and the bottom bar's (#1215). */
  | { on: "absent"; repo: string }
  /** One file or folder row of a branch's tree — the explorer's and the file tab's (FM-10):
   *  what it is as the tree drew it, and why it does not open when the tree said. */
  | FileOn
  /** The panes — the centre of the window, where a chat is. Not about any one pane: a split
   *  acts on the pane that has the keyboard, which is what the bar's buttons act on too. `tab`
   *  is the tab the panes are of, whose Tile all the menu lists (#4760, #4765): none where the
   *  window has no tab in front, and then no Tile all. */
  | { on: "pane"; tab?: number }
  /** A refused read of the focused workspace, on the Changes view's line that says it
   *  (#1244; the bottom region's until #1676). */
  | { on: "refusal" }
  /** A finished task's row in the chats list, by its dispatch's id (#1534). */
  | { on: "finished"; id: string }
  /** A view's icon on an activity bar (#1740), and where it can move to: its side's other
   *  place, which the layout model names. Nothing for a view that never moves, the Inbox. */
  | { on: "view"; view: ViewId; to?: ViewPlace };

/**
 * Which rows a context menu on that item lists, **by catalogue id and in order**.
 *
 * This is the whole of a menu's content, and it is a list of NAMES. Nothing here knows what a
 * row says, whether it can run or what it does; [`menuRows`] looks each one up in the
 * catalogue the palette and the bar are already reading. That is the rule this module opens
 * with, applied to a third surface: an action is written down once, and a menu, a palette row
 * and a button cannot disagree about it because there is nothing for them to disagree with.
 *
 * **Destructive rows are `below`, and they are drawn under a separator.** The catalogue's own
 * rule is that they go last so that Enter in the palette is never one keystroke from ending a
 * chat; a menu pops up under the pointer, so the same rule matters more here, not less.
 *
 * **An id this catalogue does not have is simply not in the menu** — see [`menuRows`]. It is
 * how a row that is deleted from the catalogue takes its menu entry with it. The plane root,
 * which is not a workspace, has a menu of its own (`root`) rather than a workspace's with holes.
 */
export function menuOn(what: MenuOn): { above: string[]; below: string[] } {
  switch (what.on) {
    case "file":
      return { above: fileRows(what).map((row) => row.id), below: [] };
    case "view":
      return { above: viewRows(what).map((row) => row.id), below: [] };
    case "chat": {
      const at = what.session;
      return {
        // **The list's order** (`command-table.md`, rule 3): the rows for its state now, then
        // the chat, what it opens, how it runs, and last what ends it. An id the catalogue
        // does not have for this chat (a kind it cannot apply to) is not in the menu.
        above: [
          answerId(at),
          smartCloseCancelId(at),
          dismissId(at),
          renameId(at),
          usingSkillId(at),
          // Where policy locks all dispatch: the one Ask row, which cannot run and says why.
          ASK_LOCKED_ID,
          workLinkId(at),
          workUnlinkId(at),
          // Where a task is drawn (#1489): a tab of its own, beside its session, or back.
          ownTabId(at),
          besideId(at),
          backId(at),
          // Where it is drawn, by the keys (#4764).
          moveToChatId(at),
          briefId(at),
          // What its pane foot presses (#5204), then what it said and reached.
          chatHarnessId(at),
          chatWorkspaceId(at),
          askerId(at),
          chatSkillsId(at),
          chatStudioId(at),
          // The links on its pane's screen (#6332), before what it reached.
          chatLinksId(at),
          activityId(at),
          networkId(at),
          chatLogId(at),
          ignoreId(at),
        ],
        below: [
          restartId(at),
          // Its sandbox, switched (#7612): one of the two, by what the chat runs in now.
          unsandboxId(at),
          sandboxId(at),
          // What it passes on to its tasks (#7612 part 2), beside how it runs.
          passOnId(at),
          freshId(at),
          // **Hibernate** (#7630): the first of the ways to stop it, under Stop ▸ as `menuModel`
          // dresses it, which keeps the list ten rows at most (#7877); greyed with its reason on
          // a chat that may never be hibernated where it runs.
          hibernateId(at),
          stopId(at),
          stopBelowId(at),
          stopAllId(at),
          // **Branch** (#4851): after how it runs and before what ends it (rule 3). Merging
          // takes nothing away, but it folds into one Branch ▸ with the removal.
          branchMergeId(at),
          branchRemoveId(at),
          branchDiscardId(at),
          endId(at),
          ...taskEndIds(at),
        ],
      };
    }
    case "tab":
      // **A tab's own rows and nothing else** (#4760, `command-table.md` "Tabs"): no chat's, and
      // no Switch to, which the tab's press does. Close other tabs is on every tab's own menu;
      // the palette lists the tab in front's alone (#4762).
      return {
        above: [
          tabRenameId(what.tab),
          `tab.pin:${what.tab}`,
          // A lone view's splits (#5318): no other tab has these rows.
          `tab.split.right:${what.tab}`,
          `tab.split.down:${what.tab}`,
          tileAllId(what.tab),
          moveToTabId(what.tab),
          `tab.keep:${what.tab}`,
          // Move to window ▸ follows it, one row per window (`menuModel`, `toWindowRows`).
          toNewWindowId(what.tab),
        ],
        below: [`tab.closeOthers:${what.tab}`, `tab.close:${what.tab}`],
      };
    case "workspace":
      return {
        above: [
          `workspace.focus:${what.workspace}`,
          `shell.new:${what.workspace}`,
          `workspace.pin:${what.workspace}`,
          `${PIN_LEFT}${what.workspace}`,
          `${PIN_RIGHT}${what.workspace}`,
          `workspace.settings:${what.workspace}`,
          `workspace.live:${what.workspace}`,
          `workspace.rename:${what.workspace}`,
          "workspace.create",
        ],
        below: [`workspace.remove:${what.workspace}`],
      };
    case "root":
      return {
        above: [
          `workspace.focus:${OUTSIDE}`,
          "root.chat",
          `shell.new:${OUTSIDE}`,
          "workspace.create",
        ],
        below: [],
      };
    case "project":
      return {
        above: [
          `project.select:${what.plane}`,
          `project.pin:${what.plane}`,
          `project.settings:${what.plane}`,
          `project.saving:${what.plane}`,
          `project.window:${what.plane}`,
          `project.main:${what.plane}`,
          "project.create",
          "project.open",
        ],
        below: [`project.close:${what.plane}`],
      };
    case "worktree": {
      const at = `${what.repo}/${what.piece}`;
      return {
        above: [
          `worktree.focus:${at}`,
          `worktree.files:${at}`,
          `worktree.copypath:${at}`,
          `worktree.reveal:${at}`,
          `worktree.shell:${at}`,
          `worktree.merge:${at}`,
        ],
        // The discard row is listed and is almost never found: it exists only while a removal
        // of THIS piece has been refused and not answered. That is the whole reason a menu
        // lists ids rather than rows — nothing here has to know when it exists.
        below: [`worktree.remove:${at}`, `worktree.discard:${at}`],
      };
    }
    case "persona":
      // What charter can do to a persona from this window (SI-3): show it, hand its
      // definition to the operator's editor, make another, and delete it.
      //
      // **Curation is a group of its own**: the "Curate ▸" submenu (ADR 0061), which
      // `Menus.tsx` draws from `curateSubjectOf` and `curateRows` rather than from this list.
      return {
        above: [
          `persona.show:${what.persona}`,
          `persona.edit:${what.persona}`,
          `persona.profile:${what.persona}`,
          "persona.create",
        ],
        below: [`persona.remove:${what.persona}`],
      };
    case "browser":
      return {
        above: [
          browserPinId(what.program),
          ...what.handTo.map((session) => browserHandId(what.program, session)),
          ...(what.session === undefined ? [] : [browserTimelineId(what.session)]),
        ],
        below: [browserStopId(what.program)],
      };
    case "vault":
      return {
        above: [`vault.open:${what.vault}`, "vault.create"],
        below: [`vault.remove:${what.vault}`],
      };
    case "todo":
      return {
        above: [todoOpenId(what.slug), `todo.done:${what.slug}`],
        below: [`todo.forget:${what.slug}`],
      };
    case "doneTodo":
      return { above: [todoReopenId(what.slug)], below: [todoDeleteId(what.slug)] };
    case "session":
      return { above: [`session.open:${what.path}`, `session.resume:${what.path}`], below: [] };
    case "memory":
      // Open and Edit, and under the line Delete (ADR 0065 Q12). It is an archive with an Undo,
      // so a menu draws it last and uncoloured (`menuModel.ts`).
      return {
        above: [`memory.open:${what.key}`, `memory.edit:${what.key}`],
        below: [`memory.delete:${what.key}`],
      };
    case "clone":
      // Where a chat can start, and a new branch beside it: a clone is the operator's own
      // checkout, and nothing in this window writes to its working tree. New branch adds a
      // branch and a folder of its own next to it (charter-app#174, GL-1).
      return {
        // And Read again, found only while a read stands refused (#1244): a tree purlis could not
        // read is said on the repo's own row, which this menu is on.
        above: [
          `clone.focus:${what.repo}`,
          `clone.chat:${what.repo}`,
          `clone.branch:${what.repo}`,
          `clone.pick:${what.repo}`,
          READ_AGAIN,
        ],
        below: [],
      };
    case "refusal":
      return { above: [READ_AGAIN], below: [] };
    case "finished":
      // Merge above; Discard, which removes the folder, below the line.
      return { above: [taskMergeId(what.id)], below: [taskDiscardId(what.id)] };
    case "absent":
      // Clone above; taking the repo out of the workspace below the line (#1228), or putting
      // away a failed clone it does not name (#4395).
      return {
        above: [cloneMissingId(what.repo)],
        below: [dropMembershipId(what.repo), forgetFailedCloneId(what.repo)],
      };
    case "pane":
      // **The pane's rows** (#4760, `command-table.md` "Panes"): New tab and New shell are the
      // window's, on the strip's `+` and the palette, and no pane's.
      return {
        above: [
          "pane.split.right",
          "pane.split.down",
          // **Tile all** (spec #4750, decision 6): the tab's own row, the one its right-click
          // and the palette list (#4765).
          ...(what.tab === undefined ? [] : [tileAllId(what.tab)]),
          // Move to window ▸ follows it, one row per window (`menuModel`, `toWindowRows`).
          PANE_TO_NEW_WINDOW,
          PASS_THROUGH_ID,
        ],
        below: ["pane.close"],
      };
  }
}

/**
 * The curation subject a context menu on that item offers a "Curate ▸" submenu for, in the
 * core's spelling, or none. A function of its own rather than a third list in [`menuOn`]: a
 * submenu is a group of rows the catalogue decides the length of, and `menuOn` is a list of
 * names it can know in advance.
 */
export function curateSubjectOf(what: MenuOn): string | undefined {
  switch (what.on) {
    case "workspace":
      return what.workspace === OUTSIDE ? undefined : `workspace:${what.workspace}`;
    case "persona":
      return `persona:${what.persona}`;
    // The plane root's tab is the plane's own place on the strip (SI-1), so the plane is
    // curated from it.
    case "root":
      return "plane";
    default:
      return undefined;
  }
}

/**
 * A subject's "Curate ▸" submenu, in the order it is drawn: charter's own actions, then a group
 * per declaring persona in the core's order, then every action the core left out.
 *
 * **A scan of the catalogue, and only when the submenu is drawn** — which is when its menu is open.
 * `Menus.tsx` calls it from inside the menu family's `menu`, which the family draws only while the
 * menu is up, so a strip of fifty tabs does not pay it per render.
 */
export function curateRows(
  subject: string,
  offers: Catalogued,
): { charter: Offer[]; personas: { persona: string; rows: Offer[] }[]; leftOut: Offer[] } {
  const prefix = curateId(subject);
  const charter: Offer[] = [];
  const personas: { persona: string; rows: Offer[] }[] = [];
  const leftOut: Offer[] = [];
  for (const [id, offer] of offers) {
    if (!id.startsWith(prefix)) continue;
    if (offer.group === LEFT_OUT || (offer.group === undefined && id.startsWith(`${prefix}!`))) {
      leftOut.push(offer);
    } else if (offer.group === undefined) {
      charter.push(offer);
    } else {
      const last = personas.at(-1);
      if (last?.persona === offer.group) last.rows.push(offer);
      else personas.push({ persona: offer.group, rows: [offer] });
    }
  }
  return { charter, personas, leftOut };
}

/** The row that says why no persona can be asked, where policy locks all dispatch. */
export const ASK_LOCKED_ID = "chat.ask";

/** What starts the id of every **Ask {persona}…** row of one tab. */
const askPrefix = (session: number) => `chat.ask:${session}:`;

/** The id of the row that asks `persona` from chat `session`. */
export const askId = (session: number, persona: string) => `${askPrefix(session)}${persona}`;

/**
 * The **Ask {persona}…** rows of one chat's list, in the catalogue's order: one per persona the
 * project has finished that this chat may ask, and none where dispatch is locked or the chat is
 * a shell.
 *
 * A scan, as {@link curateRows} is and for its reason: which personas a project has is not
 * something a list of ids can name ahead of time. It is made by a menu that is open, never by
 * every row of a list per render.
 */
export function askRows(session: number, offers: Catalogued): Offer[] {
  return scanned(askPrefix(session), offers);
}

/**
 * The **Move to ▸** rows of one chat's list (#2048, #4753): one per place it can move, by the
 * same scan, since which pools a chat may move to is not known ahead of time either.
 */
export function moveChatRows(session: number, offers: Catalogued): Offer[] {
  return scanned(chatMovePrefix(session), offers);
}

/**
 * The **Move to window ▸** rows of tab `tab`'s menu, or of the panes' where `tab` is none
 * (#4768): one per other window of the project, by the same scan, since which windows a project
 * has is not known ahead of time.
 */
export function toWindowRows(tab: number | undefined, offers: Catalogued): Offer[] {
  return scanned(tab === undefined ? "pane.toWindow:" : `tab.toWindow:${tab}:`, offers);
}

/** The ids of chat `session`'s Go to rows, the chats its work was handed to, newest first. */
function handedTo(session: number, offers: Catalogued): string[] {
  return [...offers.keys()].filter((id) => id.startsWith(handedPrefix(session)));
}

/** The rows whose ids start `prefix`, in the catalogue's order. **A row that cannot run is one
 *  of them**, drawn greyed with its reason (`command-table.md`, rule 2: state disables): an Ask
 *  policy locks says who locked it on the chat's list as in the palette (#4753). */
function scanned(prefix: string, offers: Catalogued): Offer[] {
  const rows: Offer[] = [];
  for (const [id, offer] of offers) if (id.startsWith(prefix)) rows.push(offer);
  return rows;
}

/**
 * The catalogue with its rows reachable by id: what a menu, a strip and a button look one up
 * in.
 *
 * **Built once for the window, not once per surface that asks.** `menuRows` scanned the array,
 * and a scan is per menu per render: at ADR 0026's limits the chat strip draws fifty menus of
 * three ids each, over a catalogue that #174 grew from 183 rows to 291. Measured for one
 * render of that strip, min of ten batches with each arm in its own process:
 *
 * | one strip render | offers touched | scanning  | through this map |
 * |------------------|----------------|-----------|------------------|
 * | 183 rows         | 13,375         | 0.047 ms  | 0.017 ms         |
 * | 291 rows         | 16,275         | 0.049 ms  | 0.017 ms         |
 *
 * **31 µs is not a speed anybody feels, and that is not the argument.** CLAUDE.md says
 * optimise only against the spec's limits, and charter-app#133 measured a similar scan at
 * 22 µs and changed nothing. What is different here is the shape rather than the size: a scan
 * costs what the catalogue is long, and #174 is the change that made it longer — a third more
 * comparisons for the same fifty menus. This does not move when the list does. It is also
 * less code than the closure it replaces, which is the priority above speed.
 *
 * **It is not a memo and it is not a cache.** It is a value derived from `offers` and held
 * exactly where `offers` is held (`PlaneView`, `App`), so a surface handed one cannot be
 * holding a stale copy of a catalogue — the same reason an offer cannot: neither holds a copy
 * of anything. `Map` keeps insertion order, so nothing read back out of it is in a different
 * order from the array.
 */
export type Catalogued = ReadonlyMap<string, Offer>;

/** The catalogue, indexed. */
export function catalogued(offers: readonly Offer[]): Catalogued {
  return new Map(offers.map((offer) => [offer.id, offer]));
}

/**
 * **Whether a row says which tab or pane is in front** (FS-W2, #7910): the tab strip's and the
 * panes' own rows, a chat's *Links in this pane…* (its key works in the pane in front alone,
 * #6488), a chat's Branch rows (about the chat in front, #4851), the tab's Tasks and Focus mode.
 * A press on a tab moves these rows, and no other (`actions.test.ts` holds it).
 *
 * A view that draws none of them, such as the Changes view, the panels and the explorer, reads
 * the catalogue without them (`besideRows`, `PlaneView.tsx`) and is not drawn again for a tab.
 */
function ofTheFront(id: string): boolean {
  return (
    id.startsWith("tab.") ||
    id.startsWith("pane.") ||
    id.startsWith("chat.links:") ||
    id.startsWith("chat.branch.") ||
    id === TAB_TASKS_ID ||
    id === FOCUS_MODE_ID
  );
}

/** Every row but the ones {@link ofTheFront}: what a view beside the tabs reads. */
export const besideTheFront = (id: string): boolean => !ofTheFront(id);

/**
 * The rows a context menu on that item draws: the catalogue's own offers, in menu order.
 *
 * **A row the catalogue does not have is dropped rather than invented**, which is `Doer`'s
 * rule for the bar's buttons and is the property that makes one catalogue enough. A menu on
 * the strip of chats outside every workspace has no pin row because the catalogue has no
 * `workspace.pin:outside/every/workspace`; nothing here had to be told about that case. It is
 * also how a worktree's `Discard that work…` row is in every worktree menu and is drawn in
 * none of them until the core has refused that piece's removal.
 *
 * **A row that cannot run is kept, with its reason**, exactly as the palette keeps it: an
 * operator cannot ask about an option they cannot see, and "It is already in front." on a
 * greyed row is an answer where a missing row is a mystery.
 */
export function menuRows(what: MenuOn, offers: Catalogued): { above: Offer[]; below: Offer[] } {
  // A file row's menu is its own short list, built for the row it was opened on: a branch
  // holds more files than any catalogue could list in advance (FM-10).
  if (what.on === "file") return { above: fileRows(what), below: [] };
  if (what.on === "view") return { above: viewRows(what), below: [] };
  const found = (ids: readonly string[]) =>
    ids.map((id) => offers.get(id)).filter((row) => row !== undefined);
  const { above, below } = menuOn(what);
  // **A chat's Go to rows** (#1492): one per chat its work was handed off to, the newest first,
  // as the catalogue lists them. Found in it, so every surface of the chat's list has them
  // without knowing who it handed to: its pane's ⋯ as its sidebar row (#4753).
  if (what.on === "chat") {
    const at = above.indexOf(ownTabId(what.session));
    above.splice(at, 0, ...handedTo(what.session, offers));
  }
  // **A row that sends a task back ends nothing, so it is above the line** (#1489): a task's
  // own tab keeps the close's id for its minimise, and the close's id is listed below.
  const under = found(below);
  return {
    above: [...found(above), ...under.filter((row) => row.does.verb === "sendBack")],
    below: under.filter((row) => row.does.verb !== "sendBack"),
  };
}

// ----------------------------------------------------------------------------------------
// a view's icon (#1740)
// ----------------------------------------------------------------------------------------

/**
 * **What a view's icon offers: its move, and nothing else** (#1740, P-3, P-4). Built for the
 * icon it was opened on, as a file row's are: where the view can go is the arrangement's, which
 * the catalogue does not read. `SAID.toPanel` on a sidebar's view, `SAID.toSidebar` on a
 * half's; none for a view that never moves, so the Inbox's icon has no menu.
 */
export function viewRows(what: Extract<MenuOn, { on: "view" }>): Offer[] {
  if (what.to === undefined) return [];
  return [
    can(`view.move:${what.view}`, what.to === "panel" ? SAID.toPanel : SAID.toSidebar, {
      verb: "moveView",
      view: what.view,
      to: what.to,
    }),
  ];
}

// ----------------------------------------------------------------------------------------
// a branch's file rows (FM-10)
// ----------------------------------------------------------------------------------------

/** A file or folder row a menu was opened on. */
export type FileOn = {
  on: "file";
  at: BranchPath;
  /** What the tree drew it as: a folder, a file, or a link it never follows. */
  kind: "folder" | "file" | "link";
  /** Why the file does not open, in the core's sentence, when the tree said: an ignored file,
   *  a link out of the branch, a file the branch deleted. */
  refused?: string;
  /** The line last read in the file's preview, where it was read in this window (#1143,
   *  `editor/lastRead.ts`): where *Open in your editor* opens it. Line 1 when it was not. */
  line?: number;
  /** The rows picked in the tree (#1151), in the order it draws them: *Add to a chat's context*
   *  on one of them hands them all, as the picked rows' own button does. */
  picked?: readonly FileRef[];
  /** In a workspace's own files (#5375), whether purlis keeps it: then no write is offered. */
  managed?: boolean;
  /** The chats writing it right now (FM-6), by name: a rename or delete of it asks first. */
  touchedBy?: readonly string[];
  /** In a LIVE workspace's own folder (#5377), an entry at its top that is kept on this machine
   *  only and that purlis does not keep: it offers Save with the project. */
  saveable?: boolean;
};

/** A write on the person's own workspace files, as a row carries it (#5376). */
export type WorkspaceWrite =
  /** New file… or New folder… in the folder at `at` (`""` for the workspace's own). */
  | { verb: "newWorkspaceEntry"; at: BranchPath; folder: boolean }
  /** Import files… into the folder at `at`, through the system's file picker. */
  | { verb: "importWorkspaceFiles"; at: BranchPath }
  | {
      verb: "renameWorkspaceEntry";
      at: BranchPath;
      folder: boolean;
      touchedBy: readonly string[];
    }
  /** Delete…, to the system's Trash after one confirmation. */
  | {
      verb: "trashWorkspaceEntry";
      at: BranchPath;
      folder: boolean;
      touchedBy: readonly string[];
    };

/**
 * **Every verb that writes the person's own workspace files** (#5376), and nothing else: ADR
 * 0081's amendment of 2026-11-05 allows these on the workspace's own files and no other row.
 * {@link FILE_VERBS} stays every other file row's whole list.
 */
export const WORKSPACE_WRITE_VERBS = [
  "newWorkspaceEntry",
  "importWorkspaceFiles",
  "renameWorkspaceEntry",
  "trashWorkspaceEntry",
] as const;

/** Whether `what` is a row of the person's own workspace files: in a workspace's folder (no
 *  repo, no branch), none purlis keeps, and no link, which nothing writes through. */
function personsOwn(what: FileOn): boolean {
  const { at } = what;
  return (
    at.workspace !== "" &&
    at.repo === "" &&
    at.piece === null &&
    what.managed !== true &&
    what.kind !== "link"
  );
}

/** The writes a row of the person's own workspace files offers (#5376): into a folder, a new
 *  file, a new folder or an import; on any entry but the folder itself, a rename and a delete. */
function workspaceWriteRows(what: FileOn, key: string): Offer[] {
  if (!personsOwn(what)) return [];
  const { at } = what;
  const folder = what.kind === "folder";
  const touchedBy = what.touchedBy ?? [];
  const into = folder
    ? [
        can(`file.newfile:${key}`, SAID.newFile, { verb: "newWorkspaceEntry", at, folder: false }),
        can(`file.newfolder:${key}`, SAID.newFolder, {
          verb: "newWorkspaceEntry",
          at,
          folder: true,
        }),
        can(`file.import:${key}`, SAID.importFiles, { verb: "importWorkspaceFiles", at }),
      ]
    : [];
  if (at.path === "") return into;
  return [
    ...into,
    can(`file.rename:${key}`, SAID.rename, {
      verb: "renameWorkspaceEntry",
      at,
      folder,
      touchedBy,
    }),
    can(`file.trash:${key}`, SAID.deleteAsks, {
      verb: "trashWorkspaceEntry",
      at,
      folder,
      touchedBy,
    }),
  ];
}

/**
 * Every verb a file or folder row offers, and nothing else (FM-10, V86 F8), but the writes on
 * the person's own workspace files ({@link WORKSPACE_WRITE_VERBS}, #5376).
 *
 * **Each changes nothing in the branch**: charter never creates, renames, moves or deletes a
 * file in a repo or a branch's folder (ADR 0081), so it never races an agent writing the same
 * tree. A copy, a reveal, your
 * editor and a shell are where a person changes files, and each is theirs. A test holds this
 * list to exactly these verbs, so a row that writes cannot be added to it quietly.
 */
export const FILE_VERBS = [
  "copyPath",
  "revealPath",
  "openInEditor",
  "shellInFolder",
  "startChatHere",
  "addToChat",
] as const;

/** The file manager's own name where the window runs. */
function fileManagerOf(platform: string): string {
  if (platform.startsWith("Mac")) return "Finder";
  if (platform.startsWith("Win")) return "File Explorer";
  return "Files";
}

/** What Reveal is called where the window runs: the file manager's own name. */
export function revealSaid(platform: string): string {
  return `Reveal in ${fileManagerOf(platform)}`;
}

/** The file manager on this platform: what Reveal, and a skill's Open in, are said with. */
export const FILE_MANAGER = fileManagerOf(
  typeof navigator === "undefined" ? "" : navigator.platform,
);

/** Reveal's words on this platform, said on its row. */
export const REVEAL_SAID = `Reveal in ${FILE_MANAGER}`;

/**
 * The rows of a branch's own folder (#1143), on its branch row and in the palette: its absolute
 * path copied, revealed, and a shell tab in it — each at the empty path, which the core places
 * as the branch's folder itself (`files::place_branch_folder`). No Copy relative path: the
 * folder's path relative to itself says nothing (D-1143-1). `what` names it, "branch fix/login"
 * or "folder fix-it".
 */
function branchFolderRows(cut: Cut, what: string): Offer[] {
  const at: BranchPath = { workspace: cut.workspace, repo: cut.repo, piece: cut.piece, path: "" };
  const id = idOf(cut);
  return [
    can(`worktree.copypath:${id}`, `Copy the absolute path of ${what}`, {
      verb: "copyPath",
      at,
      absolute: true,
    }),
    can(`worktree.reveal:${id}`, `Reveal ${what} in ${FILE_MANAGER}`, { verb: "revealPath", at }),
    can(`worktree.shell:${id}`, `Open a shell in ${what}`, { verb: "shellInFolder", at }),
  ];
}

/** The picked rows `what` is one of, where two or more are picked; nothing otherwise. */
function pickedWith(what: FileOn): readonly FileRef[] | undefined {
  const { picked, at } = what;
  if (picked === undefined || picked.length < 2) return undefined;
  const same = (one: FileRef) =>
    one.at.workspace === at.workspace &&
    one.at.repo === at.repo &&
    one.at.piece === at.piece &&
    one.at.path === at.path;
  return picked.some(same) ? picked : undefined;
}

/** Why a link's row copies only its relative path. */
export const NO_LINK_FOLLOWED =
  "purlis follows no link: it reveals and places only the branch's own files and folders.";

/**
 * The rows a file or folder's menu draws, in order (FM-10): copy its path, relative or
 * absolute; reveal it; your editor for a file or a shell tab for a folder; and a chat started
 * on the branch with the row already referenced (FM-9).
 *
 * **Built for the one row the menu was opened on**, never listed in the catalogue: a branch has
 * more files than any list could hold, and the menu is drawn only while it is open. Data like
 * every other offer — a `Does` that `perform` carries out — so the surfaces stay views of it.
 */
export function fileRows(what: FileOn): Offer[] {
  const { at, kind } = what;
  const key = `${at.workspace}/${at.repo}/${at.piece ?? ""}:${at.path}`;
  // The branch's own folder, its *Files* row (#1143): placed whole, with no relative path to
  // copy (D-1143-1) and no chat started on a reference to the whole branch (D-1143-2).
  if (at.path === "")
    return [
      can(`file.copyabsolute:${key}`, SAID.copyAbsolutePath, {
        verb: "copyPath",
        at,
        absolute: true,
      }),
      can(`file.reveal:${key}`, REVEAL_SAID, { verb: "revealPath", at }),
      can(`file.shell:${key}`, SAID.shellHere, { verb: "shellInFolder", at }),
      ...workspaceWriteRows(what, key),
    ];
  const placed = (id: string, title: string, does: Does): Offer =>
    kind === "link" ? cannot(id, title, NO_LINK_FOLLOWED) : can(id, title, does);
  const rows: Offer[] = [
    can(`file.copy:${key}`, SAID.copyRelativePath, { verb: "copyPath", at, absolute: false }),
    placed(`file.copyabsolute:${key}`, SAID.copyAbsolutePath, {
      verb: "copyPath",
      at,
      absolute: true,
    }),
    placed(`file.reveal:${key}`, REVEAL_SAID, { verb: "revealPath", at }),
  ];
  if (kind === "folder") {
    rows.push(can(`file.shell:${key}`, SAID.shellHere, { verb: "shellInFolder", at }));
  } else {
    // At the line its preview was last read at (#1143, D-1143-2), and line 1 when it was not.
    const line = what.line ?? 1;
    rows.push(
      what.refused !== undefined
        ? cannot(`file.editor:${key}`, SAID.openInEditor, what.refused)
        : line === 1
          ? can(`file.editor:${key}`, SAID.openInEditor, { verb: "openInEditor", at, line })
          : {
              ...can(`file.editor:${key}`, SAID.openInEditor, {
                verb: "openInEditor",
                at,
                line,
              }),
              note: `At line ${line}, where its preview was last read.`,
            },
    );
  }
  rows.push(placed(`file.chat:${key}`, SAID.startAChatHere, { verb: "startChatHere", at }));
  // Into a chat that is open already (#1151): the preview's *Add to a chat's context*, from the
  // row, so the keyboard reaches it with the menu key. A link is refused as every placed row is.
  // On a row among two or more picked, every picked row, as one paste (D-1151-1); a row outside
  // the picks hands itself alone, as a file manager's menu acts on the row it was opened on.
  const together = pickedWith(what);
  rows.push(
    together === undefined
      ? placed(`file.addtochat:${key}`, SAID.addToChat, {
          verb: "addToChat",
          rows: [{ at, folder: kind === "folder" }],
        })
      : placed(`file.addtochat:${key}`, `Add ${together.length} picked to a chat's context`, {
          verb: "addToChat",
          rows: together,
        }),
  );
  // The person's own workspace files are also written here (#5376), after every row above.
  rows.push(...workspaceWriteRows(what, key));
  // A LIVE workspace's own entry (#5377): the one row that shares it, and only on its press. It
  // writes the project's `.gitignore`, never the branch, so it is no verb of FILE_VERBS.
  if (what.saveable === true)
    rows.push(
      can(`file.savewithproject:${key}`, SAID.saveWithTheProject, {
        verb: "saveWithTheProject",
        at,
      }),
    );
  // **An `.html` page's Pin to workspace** (#5953, ADR 0122 §1): last, for it asks first and
  // names the workspace. A page outside the workspace's `artifacts/` is copied in by it, so a
  // branch's page is offered it too; the plane root's is no workspace's to pin to.
  if (kind !== "folder" && isPage(at.path)) {
    const row = pinToWorkspaceRow(at);
    rows.push(kind === "link" ? cannot(row.id, row.title, NO_LINK_FOLLOWED) : row);
  }
  return rows;
}

/** Whether a file is a page purlis can pin, by its name: `.html` or `.htm`. */
export function isPage(path: string): boolean {
  return /\.html?$/i.test(path);
}

/**
 * **An `.html` page's Pin to workspace row** (#5953): what its row's menu and its preview's button
 * both carry. The plane root's page is no workspace's to pin to, and says so.
 */
export function pinToWorkspaceRow(at: BranchPath): Offer {
  const id = `file.pintoworkspace:${at.workspace}/${at.repo}/${at.piece ?? ""}:${at.path}`;
  return at.workspace === ""
    ? cannot(id, SAID.pinToWorkspace, PLANE_ROOT_PAGE)
    : can(id, SAID.pinToWorkspace, { verb: "pinToWorkspace", at });
}

/** Why a page of the plane root offers no Pin to workspace. */
const PLANE_ROOT_PAGE =
  "A page is pinned to a workspace. Open it from that workspace's files to pin it there.";

/** ***Read it* on a closed chat's card** (#6214): its kept last screen, read-only, in a view tab
 *  named by the card's title. */
export function readItOffer(card: ChatCard): Offer {
  const title = chatScreenTitle(card);
  return can(`chat.read:${card.chat}`, title, {
    verb: "openView",
    view: chatScreenView(card),
    title,
  });
}

/** **A pane's `chat 641` link, ⌘-clicked** (#6217): the chat open under `session`, shown in its
 *  tab or the workspace it is in. */
export function showLinkedChatOffer(session: number): Offer {
  return can(`chat.link:${session}`, `Show chat #${session}`, { verb: "focusChat", session });
}

/** ***Reopen* on a closed chat's card** (#6214): its task's conversation started again as an
 *  ordinary chat, as Reopen on its finished row does; or, for a card drawn from its chat's
 *  record, that chat started again on its conversation (#6485). Unavailable with the card's
 *  own words where it cannot. */
export function reopenOffer(card: ChatCard): Offer {
  const title = `Reopen ${card.title}`;
  const why = cannotReopen(card);
  if (why !== undefined) return cannot(`chat.reopen:${card.chat}`, title, why);
  if (card.task === null)
    return can(`chat.reopen:${card.chat}`, title, { verb: "reopenClosedChat", chat: card.chat });
  return can(`chat.reopen:${card.task.id}`, title, { verb: "reopenTask", id: card.task.id });
}
