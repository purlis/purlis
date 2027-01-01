// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { ALLOWED_LIST, OPEN_ALLOWED_LIST } from "./settings/links";
import { showSettingsLink } from "./settings/show";
import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { LoaderCircle } from "lucide-react";
import { type Offered, type PlaneId, type Shown } from "./bindings";
import { QuietNotices, type Elsewhere } from "./InboxElsewhere";
import { useNow } from "./InboxRow";
import {
  INBOX_SCOPES,
  keepInboxScope,
  scopeDrawn,
  useInboxScope,
  type ScopeCounts,
} from "./inboxScope";
import {
  ASKS_SCOPES,
  asksScopeDrawn,
  asksScopeOf,
  asksWiderWaiting,
  forgetAsksScope,
  inChatOf,
  pickAsksScope,
  scopeCounts,
  scopeHolds,
  scopeHoldsAbout,
  type AsksSets,
  useAsksScope,
} from "./asksScope";
import type { AskedBy } from "./tabs";
import { quietSaid } from "./NeedsYou";
import {
  Notice,
  NoticeList,
  type NoticesClear,
  type NoticesDot,
  type NoticesFindable,
} from "./Notice";
import {
  DISMISS_ALL,
  DISMISS_ALL_TIP,
  DismissUndo,
  holdOrCarryOut,
  useDismissHold,
  type DismissHold,
} from "./dismissHold";
import { PersonaMark } from "./PersonaMark";
import {
  askKey,
  type Listed,
  dismissSaid,
  MOST_ANSWERED,
  noteSeen,
  ageOf,
  useAnswered,
  useAnsweredWhenGone,
} from "./inboxRules";
import { draftsOf, DraftsContext, withDrafts } from "./askDrafts";
import { listedFrom, type UpdateFrom } from "./inboxUpdates";
import { useAllowedLately } from "./allowedLately";
import { NoticeWayGuard, useNoticeSettle } from "./noticeSettle";
import { useProjectShown } from "./projectShown";
import { ScopeSwitch } from "./ScopeSwitch";
import { Button } from "./ui/button/Button";
import { PanelSectionTitle } from "./ui/panel/Panel";
import { RESULTS } from "./ActionResultNotice";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { List, ListRowSection } from "./ui/list/List";
import { chatsOf, SnoozeAll, type Snoozing } from "./AsksSnooze";
import { CoolingLine, RulesIMade } from "./AskRules";
import { HeldActAsks } from "./HeldActAsks";
import { ChatMenuButton } from "./Menus";
import type { Catalogued, Offer } from "./actions";

import { chainSaid, NothingDone } from "./inboxRowParts";
import { inOrder, type Standing } from "./asksOrder";
import { withSame } from "./asksSame";
import { SameAsk, samePlaces, sameRowKey } from "./SameAskRow";
import {
  ASKS_LIST,
  buttonFor,
  endTriage,
  leadOf,
  nextRow,
  returnFromTriage,
  rowOf,
  triageKeyOf,
  triageRows,
  triaging,
} from "./asksTriage";
import { pressed, TRIAGE_KEY_IDS } from "./keys/registry";
import { onAMac } from "./mac";
import { capMarks } from "./combiningMarks";
import {
  ASKS,
  Ask,
  Empty,
  EmptyScope,
  NO_CHAT_FOCUSED,
  placeIds,
  SCOPE_LABEL,
  shapeOf,
  tasksSaid,
  type AllChatsFilter,
} from "./InboxAsks";
import { heldBy, UpdateList, type UpdateRow, type Updates, updatePlaces } from "./InboxUpdatesList";
import { SeenRowsOf, type SeenRows } from "./seenRows";
export { chainSaid } from "./inboxRowParts";
export { grants, NOTICE_MOVED_JUST_NOW } from "./noticeSettle";

// The views' rows live in their own modules; what they exported is still read from here.
export {
  ALLOW_OR_KEEP,
  ALLOWED_LATELY,
  ASKS,
  ASK_FOLD_LINES,
  hiddenSaid,
  landOnGroup,
  landOnGroupIn,
  linesSaid,
  MOST_LINES,
  MOVED_JUST_NOW,
  CLOSED_QUESTION,
  GONE_REPLY,
  COPIED,
  NOT_COPIED,
  MOVED_ON,
  NOT_CHECKED,
  NO_CHAT_FOCUSED,
  REPLY_HINT,
  SCOPE_LABEL,
  NO_MESSAGE,
  NOTHING_WAITS,
  workingSaid,
  type AllChatsFilter,
} from "./InboxAsks";
export {
  heldUpdate,
  type UpdateAnswer,
  type UpdateRow,
  UPDATES,
  type Updates,
} from "./InboxUpdatesList";

/** What an Inbox says before its project's asks were read. */
export const NOT_READ_YET = "Reading what waits on you…";

/** What Updates' two lists are called, on its switch and where one is empty (#5646). */
export const FROM_LABEL = "Show updates from";
export const FROM_LISTS: readonly { scope: UpdateFrom; says: string; name: string }[] = [
  { scope: "mine", says: "Mine", name: "Mine, from your chats" },
  { scope: "project", says: "Project", name: "Project, from the project" },
];
export const NOTHING_FROM: Record<UpdateFrom, string> = {
  mine: "Nothing new from your chats",
  project: "Nothing new from the project",
};

/** What Updates' scope switch is called (#5646). */
export const UPDATES_SCOPE_LABEL = "Show updates in";

/** What an empty Notices view says (#5645): nothing stands wrong in this project. */
export const NOTHING_STANDS = "No Notices";

/** What the Notices icon's dot says (#5645): a Notice listed says something needs fixing. */
export const NEEDS_FIXING = "A Notice needs fixing";

/** What the Notices icon's amber dot says (#6004): a Notice listed asks a decision. */
export const NEEDS_A_DECISION_DOT = "A Notice needs a decision";

/** What the Notices' section is called (#1695). */
export const NOTICES = "Notices";

/**
 * **The Inbox** (#1692, spec #1688): everything in this project that waits on the person, at the
 * top of the right side's activity bar, the "for you" side (ADR 0038 as amended 2026-10-10).
 *
 * **One list, from the asks registry** (#1690): grouped by the chat that asks, ordered by facts
 * (`asksOrder.ts`, #6006: Expiring, then blocks others, then the longest wait), each group under
 * its chain (`steward 12 › #3046 drill › log watch`, I-9).
 * An ask is gone from here the moment its source stops waiting, wherever it was answered (I-8).
 *
 * **Answered in place, through the ask's own path** (I-3): the registry names the command its
 * source's Notice answers with, and a button here sends exactly that (`asks.answerTaken`).
 * Nothing new is opened, and an answer here clears its Notice on the chat's pane, because both
 * are drawn from the same source:
 *
 * - **a permission** prompt and a choice of several: each option the harness offered is a button;
 * - **a sandbox host**: Allow at each level policy leaves open, and Keep blocked; an Allow owes
 *   the chat its restart, as the block Notice's does, unless its proxy took it live (`onAnswered`);
 * - **a dispatch grant** is its own Notice, drawn here whole (`DispatchGrantNotice`): the brief,
 *   what the target works with and the boxes its digest is bound to are read before any Allow,
 *   and it reads the very list the pane's copy reads, so answering one clears the other;
 * - **a question** a chat's turn ended on gets a reply box, sent as the person's message;
 * - **a prompt in a harness's own terminal** says so, and is answered there.
 *
 * Every ask has **Go to chat**, which for a task opens it in the pane it returns to (`onGo`).
 *
 * **The keyboard** (I-11; #3123's grid rows): ↑ and ↓ move between the asks, ← and → through
 * an ask's buttons, Enter presses the focused button, as it does anywhere, and Escape leaves for
 * the chat in front. **No key of a single letter does anything**, so a stray keystroke never
 * answers an ask. The keyboard comes in on the first ask itself, never on a button, except in
 * **keyboard triage** (⌘⇧I, ADR 0121 decision 9, `asksTriage.ts`): there it lands on each ask's
 * lead (its Answer, or an answer that grants nothing), goes on to the next as each is answered,
 * has ⌘⌥L, ⌘⌥G, ⌘⌥S and ⌘⌥X for later, go to chat, snooze and stop, and Escape goes back where
 * the keyboard was before ⌘⇧I.
 *
 * **What an ask says is data** (I-1, #1690): a chain a chat named, a command line, a host are
 * drawn as text, and the only controls are the fixed words of the answers it offers.
 *
 * **Chips at the top pick whose asks are listed** (ADR 0121, amended 2026-11-12; `asksScope.ts`):
 * Chat, the focused chat and every chat it dispatched; Workspace, the workspace in front on the
 * strip, not drawn where the project has one; Project, all of this project's. Each says its
 * count above 0, and Asks opens on Chat every time: a pick holds until Asks closes. Another
 * project's asks are answered in its own Asks, never listed here. A scope with nothing in it
 * offers the nearest wider one with something waiting, one press to widen. Notices and updates
 * under the chips follow them (decision 9): one about a chat in every scope that holds its chat,
 * one about no chat only under Project. The Panel's Notices view and Updates, which draw no
 * chips, are not narrowed.
 *
 * **A row reads in three ranks** (qw359, `InboxRow.tsx`): what needs you, strongest; where it
 * is (project · workspace · persona), quieter; its kind and how long it has waited, smallest
 * and last. Its kind is a mark and words together, never a colour alone.
 *
 * **Empty, it says so** (I-12; ADR 0121 decision 23) — "Nothing waits on you · 2 chats working",
 * each part a way to the chats (`onAllChats`) — and lists what was answered here lately,
 * read-only: when, which chat, what it asked and the answer.
 *
 * **The project's Notices follow the asks** (#1695, I-4): what stood under the tab strip and what
 * the Alerts drawer listed, each a Notice with its ways out (`notices`), the most important
 * first (`NoticeList`). They wait on nothing the person must decide, so they come after the
 * asks; they stand until they are dealt with, so they come before what merely happened.
 *
 * **What the asks registry cannot see follows the asks** (#1695, `InboxElsewhere`): a chat
 * waiting in another window's project is a group of its own, and a chat that cannot say it is
 * waiting is a Notice. The ✋'s list named both until it was retired.
 *
 * **Updates follow, newest first** (#1693, I-6): a task that finished or failed, a
 * doctor finding, a chat that came back, a sandbox change, a dispatch refused while nobody was
 * there, a Smart close that stopped. Each has Dismiss, and Go to chat where it is about one; a
 * refused dispatch has its own three answers. **Mark all read and Dismiss all act on updates
 * alone** (I-10): an ask is never answered in bulk, so neither button is drawn among them.
 *
 * **Memoised** (FS-W3, #7911): what it is handed to draw inside it (`notices`, `project`,
 * `quietTop`) is made once by the window and held while its props stand, so a draw of the window
 * that moves nothing a part reads, such as a change to the project's settings, draws none of its
 * parts.
 */
export const Inbox = memo(function Inbox({
  part,
  plane,
  asks: read,
  onGo,
  onLeave,
  onAnswered,
  onIgnore,
  whyOf,
  asked,
  personaOf,
  updates,
  project: fromTheProject,
  notices,
  reading,
  windowLines,
  onNotices,
  onDot,
  onNoticeCauses,
  findable,
  seen,
  onNoticeAnswer,
  elsewhere,
  here,
  workspaceOf,
  workspaceNamed,
  snoozing,
  cooling,
  onStop,
  offers,
  onPress,
  hold,
  quietTop,
  onAllChats,
  chat,
  askedBy,
  oneWorkspace,
  shown: asksOpen,
}: {
  /**
   * **Which view of the right bar this draws** (ADR 0119, #5644, #5645): `asks`, the asks
   * grouped by chat with the scope switch and what waits in other windows; `updates`, the
   * updates; or `notices`, the project's Notices, the window's own lines and Results, in the
   * Panel's right half. Left out, all three, one after the other, as one list.
   */
  part?: "asks" | "updates" | "notices";
  plane: PlaneId;
  /** The project's asks, as the registry derived them last; nothing before the first read. */
  asks: readonly Shown[] | undefined;
  /** The chat that asked, in front: a task in the pane it returns to. */
  onGo: (session: number) => void;
  /** Escape: the keyboard goes back to the chat in front. */
  onLeave: () => void;
  /** An answer from here applied: what the source's Notice does after it is done here too.
   *  `live`: the chat took it at once, so nothing restarts for it (#1666). */
  onAnswered?: (ask: Shown, option: Offered, live: boolean) => void;
  /**
   * The queue's own Ignore for a chat waiting on a reply or in its terminal
   * (`needs.ignore:<session>`): put away until it asks again. Never offered on a decision.
   */
  onIgnore?: (session: number) => void;
  /**
   * Why a chat in the queue waits, where it is not that it asked anything (#1448): a report
   * with nowhere to go. Said in place of "Waiting on your reply", and such a chat gets no reply
   * box, since nothing it asked is answered by typing (#1700). A task that failed and a Smart
   * close that stopped are updates (#1693).
   */
  whyOf?: (session: number) => string | undefined;
  /**
   * Whether chat `session` itself is waiting on the person's reply (its state is `waiting`):
   * such a chat gets the reply box even where it also has a reason to be in the queue (#1700).
   */
  asked?: (session: number) => boolean;
  /** The persona chat `session` runs as, where it runs as one: its mark leads the group (#1449),
   *  as it led the chat's row in the hand's list. */
  personaOf?: (session: number) => string | null | undefined;
  /** The project's updates, drawn after the asks (#1693); none before they were read. */
  updates?: Updates;
  /**
   * **What teammates changed in the project** (#5646, ADR 0119): the teammate Notices (its
   * hosts, its presets, its dispatch grants), listed under Updates' Project and never counted.
   */
  project?: ReactNode;
  /** The project's Notices (#1695): every `Notice` drawn in it is listed here, in its order. */
  notices?: ReactNode;
  /** What is still being read that may list a Notice here, in words, one line each (#5325). */
  reading?: readonly string[];
  /** How many Notices the list holds that the status line counts (`countsInStatusBar`). */
  onNotices?: (count: number) => void;
  /** The Notices icon's dot (#5645, #6004): red for something broken, amber for a decision. */
  onDot?: (dot: NoticesDot) => void;
  /** Hears the causes of the Notices it lists (#6002): what of them is New. */
  onNoticeCauses?: (causes: readonly string[]) => void;
  /** **The Notices made findable** (Q182, Q183): a search box, filters by kind, groups with
   *  counts and Dismissed (N), over the project's dismissals. In the Notices view alone. */
  findable?: NoticesFindable;
  /** The project's seen record (`seen.ts`), which its rows read to draw what is New (#6002). */
  seen?: SeenRows;
  /** A Notice answering the person's own press arrived (`ANSWERS`, D-1695-3). */
  onNoticeAnswer?: () => void;
  /** What waits where this project's registry cannot see (#1695): chats in other windows'
   *  projects, and chats that cannot say they wait. */
  elsewhere?: Elsewhere;
  /** **The window's own lines** (D-LB-1, #1695): what the window says about itself, listed at
   *  the top of the Notices while this project is in front. The window draws its one list
   *  into the element `at` is handed, and says how many it lists. */
  windowLines?: WindowLines;
  /**
   * **The workspace in front on the strip** (qw359), by the key {@link workspaceOf} answers
   * with: This workspace lists the asks of the chats filed there, and follows the strip. The
   * plane root has a key of its own, so there it lists the asks of no workspace. Without it
   * and `workspaceOf`, no workspace scope is offered.
   */
  here?: string;
  /** Where chat `session` is filed, by the strip's own key. */
  workspaceOf?: (session: number) => string | undefined;
  /** What the strip calls the workspace with that key: its name, or the plane root's words. */
  workspaceNamed?: (key: string) => string;
  /** **Snooze all** (#5647): the asks it put away, and how to snooze and bring them back.
   *  Without it, Asks offers no Snooze all. */
  snoozing?: Snoozing;
  /** **The asks a cool-off holds quietly** (#6010), and when the first comes back by itself.
   *  Without it, Asks says nothing of a cool-off. */
  cooling?: { asks: readonly Shown[]; until: number | null };
  /** **Stop on an ask's row** (ADR 0121 decision 21, #6013): its chat stopped, as its row in the
   *  Chats list stops it. Without it, the row's Stop is off. */
  onStop?: (session: number) => void;
  /** **The catalogue, and what runs its rows** (#7612): a sandbox ask's … opens its chat's own
   *  list from it. Without them, no row has one. */
  offers?: Catalogued;
  onPress?: (offer: Offer) => void;
  /** **Dismiss and Dismiss all wait for their Undo here** (#5650): Updates' lines and the
   *  Notices taken away at once, each one's own Dismiss carried out when the Undo goes. Without
   *  it, a Dismiss is carried out at once and no Undo stands. */
  hold?: DismissHold;
  /** **Quiet, at the top of Asks** (#6017): the "Quiet now" switch and, once a Quiet ended,
   *  its summary (`QuietSummary`). Drawn only in Asks. */
  quietTop?: ReactNode;
  /**
   * **Where the empty Asks' parts lead** (ADR 0121 decision 23): the chats, `all` or those
   * `working`. Without it, the empty sentence is words alone.
   */
  onAllChats?: (filter: AllChatsFilter) => void;
  /**
   * **The focused chat** (ADR 0121, amended 2026-11-12, decision 2): the one Chat lists, with
   * every chat it dispatched, and how many tasks it holds, which Chat's tooltip says. Without
   * it, Chat is greyed and Asks lists the next scope offered.
   */
  chat?: { session: number; name: string; tasks: number };
  /** Which chat a task is a task of (`tabs.ts`), by which Chat's set is walked. */
  askedBy?: AskedBy;
  /** Whether the project has one workspace: then Workspace, which would list what Project
   *  lists, is not drawn. */
  oneWorkspace?: boolean;
  /** Whether Asks is open on screen. Once it closes, it opens on Chat again. */
  shown?: boolean;
}) {
  const drawsAsks = part === undefined || part === "asks";
  const drawsUpdates = part === undefined || part === "updates";
  const drawsNotices = part === undefined || part === "notices";
  /** **What is half written in this list's reply boxes** (#11265), held outside their rows. */
  const drafts = draftsOf(plane);
  const held = useSyncExternalStore(drafts.subscribe, drafts.held);
  /** The asks read, and beside them the ones gone from them whose boxes hold words. */
  const parted =
    read === undefined
      ? undefined
      : withDrafts(read, held, drafts.nthOf, [
          ...(snoozing?.snoozed ?? []),
          ...(cooling?.asks ?? []),
        ]);
  const asks = parted?.live;
  const kept = drawsAsks ? (parted?.kept ?? []) : [];
  // Gone stays gone, whatever a later read lists.
  const keptKeys = kept.map(askKey).join("\n");
  useLayoutEffect(() => {
    if (keptKeys !== "") drafts.gone(new Set(keptKeys.split("\n")));
  }, [drafts, keptKeys]);
  // The kept ones too, or one forgets when it was first seen and moves as if it were new.
  if (asks !== undefined && drawsAsks) noteSeen(plane, [...asks, ...kept]);
  /** How many lines the window lists in this Inbox, and where it draws them. */
  const windowLinesCount = windowLines?.count ?? 0;
  // **Only while this project is in front** (`projectShown.tsx`). The window has one list and
  // draws it in the place it was last handed; a project kept behind another keeps what it drew,
  // so it gives its place up as it leaves the front and hands it over again as it comes back.
  const shown = useProjectShown();
  const placeWindowLines = shown ? windowLines?.at : undefined;
  // The results the window keeps (#3344), under the Notices, in the same place-giving way.
  const placeResults = shown ? windowLines?.resultsAt : undefined;
  const resultsCount = windowLines?.results ?? 0;
  const quiet = elsewhere?.quiet ?? [];
  /** **Updates' scope** (#5646): kept for the project, as it was; Asks' is its own. */
  const picked = useInboxScope(plane);
  /**
   * **An ask's Ignore waits for its Undo** (story 54), as a Dismiss does: the ask goes at once
   * and the queue's Ignore is pressed only when the Undo goes, or the view does.
   */
  const ignoring = useDismissHold();
  const unheld = asks?.filter((ask) => !ignoring.held.has(askKey(ask)));
  /**
   * **Whose asks Asks lists** (ADR 0121, amended 2026-11-12): Chat, Workspace where the window
   * says which is in front and the project has more than one, and Project, each counted. The
   * pick holds until Asks closes (`asksScope.ts`).
   */
  const asksPicked = useAsksScope(plane);
  /** Which chats each scope holds, by session: Chat's set, and the workspace in front's. */
  const chatSets: AsksSets<number> = {
    inChat: inChatOf(chat?.session, askedBy ?? (() => undefined)),
    ...(here !== undefined && workspaceOf !== undefined && oneWorkspace !== true
      ? { inHere: (session: number) => workspaceOf(session) === here }
      : {}),
  };
  const { inHere } = chatSets;
  const sets: AsksSets<Shown> = {
    inChat: (ask) => chatSets.inChat(ask.session),
    ...(inHere === undefined ? {} : { inHere: (ask: Shown) => inHere(ask.session) }),
  };
  const counts = scopeCounts(unheld ?? [], sets);
  /** Chat is offered where the window says who dispatched whom; listed where a chat has focus. */
  const chatOffered = askedBy !== undefined;
  const focused = chatOffered && chat !== undefined;
  const chips = ASKS_SCOPES.filter(
    (one) => counts[one.scope] !== undefined && (one.scope !== "chat" || chatOffered),
  );
  const scope = asksScopeDrawn(asksPicked, counts, focused);
  /**
   * **Notices and updates under the chips follow them** (ADR 0121, amended 2026-11-12, decision
   * 9): one about a chat of this project is listed in every scope that holds its chat, as its asks
   * are; one about no chat (a persona's tools, the doctor, a stale clone, purlis's own) or about
   * another project's chat, only under Project. With no chips drawn nothing narrows, and the
   * Panel's Notices view draws none.
   */
  const chipsDrawn = drawsAsks && chips.length > 1 && counts.project > 0;
  const aboutListed = scopeHoldsAbout(chipsDrawn ? scope : "project", chatSets);
  /** Whether a line about chat `session` of this project (0 or none: no chat) is listed. */
  const listedUnderChips = (session: number | null | undefined): boolean =>
    aboutListed(session === null || session === 0 ? undefined : session);
  /** The chats that cannot say they wait listed here: another project's is about no chat of
   *  this one. */
  const quietListed = quiet.filter((one) =>
    listedUnderChips(one.plane === plane ? one.session : undefined),
  );
  // **Closed, it opens on Chat next time** (decision 4).
  useEffect(() => {
    if (drawsAsks && asksOpen === false) forgetAsksScope(plane);
  }, [asksOpen, drawsAsks, plane]);
  /**
   * **Updates' two lists** (#5646, ADR 0119): Mine, what the person's own chats and tasks did,
   * which it opens on; or Project, what is the project's. Narrowed by the scope switch as the
   * asks are, where the window says which workspace is in front: this workspace's are the lines
   * of the chats filed there. The whole Inbox (no `part`) lists every update, as it did.
   */
  const [from, setFrom] = useState<UpdateFrom>("mine");
  const ofList =
    part === "updates"
      ? (updates?.rows ?? []).filter((row) => listedFrom(row.update) === from)
      : (updates?.rows ?? []);
  const updateInHere = (row: UpdateRow) =>
    row.update.session !== null && workspaceOf?.(row.update.session) === here;
  const updateCounts: ScopeCounts = {
    project: ofList.length,
    ...(here !== undefined && workspaceOf !== undefined
      ? { workspace: ofList.filter(updateInHere).length }
      : {}),
  };
  const updateScope = scopeDrawn(picked, updateCounts);
  /** How many teammate Notices Project lists now, and what Dismiss all does to them. */
  const [teammates, setTeammates] = useState(0);
  const [teammatesClear, setTeammatesClear] = useState<NoticesClear>();
  const shownRows =
    updates?.rows === undefined
      ? undefined
      : part !== "updates"
        ? // Under the chips, the whole Inbox's follow them (decision 9).
          updates.rows.filter((row) => listedUnderChips(row.update.session))
        : updateScope === "workspace"
          ? ofList.filter(updateInHere)
          : ofList;
  const updatesShown: Updates | undefined =
    updates === undefined
      ? undefined
      : part !== "updates"
        ? { ...updates, rows: shownRows }
        : heldBy(hold, updates, shownRows, from === "project" ? teammatesClear : undefined);
  const inScope = (unheld ?? []).filter(scopeHolds(scope, sets));
  // A held forge act (#7685) is counted with the asks, and drawn by its own card below, with its
  // two presses (`HeldActAsks`): never a row of its own as well. The scope narrows its cards as
  // it narrows the rows, so what Asks draws is what it counts.
  // A kept box is counted nowhere, since it waits on no answer. So it is listed in every scope:
  // no count would lead the person to it.
  const listed = [...inScope.filter((ask) => ask.answer.via !== "held-act"), ...kept];
  const heldActsListed = inScope.flatMap((ask) =>
    ask.answer.via === "held-act" ? [ask.answer.ask] : [],
  );
  /** This project's name, as its tab says it: every row is tagged with it and its workspace (ADR
   *  0121 decision 5, #6006). */
  const project = elsewhere?.waitingHere?.find((one) => one.plane === plane)?.project;
  const whereOf = (session: number): string => {
    // Session 0 is no chat's (a change purlis holds, a sign-in): it is filed nowhere (#5240).
    const filed = session === 0 ? undefined : workspaceOf?.(session);
    return [
      project,
      filed === undefined ? undefined : (workspaceNamed?.(filed) ?? filed),
      personaOf?.(session),
    ]
      .filter((part): part is string => typeof part === "string" && part !== "")
      .join(" · ");
  };
  const now = useNow();
  /** The nearest wider scope with something waiting: an empty scope's way out. */
  const wider = asksWiderWaiting(scope, counts, focused);
  /** The way out pressed from the keyboard, which goes to the first ask it lists. */
  const widen = () => {
    if (wider === undefined) return;
    const keyboard = listAt.current?.contains(document.activeElement) === true;
    pickAsksScope(plane, wider.scope);
    // The list family draws the rows a commit later, as a landing finds them (`landOnGroup`).
    if (keyboard)
      requestAnimationFrame(() =>
        listAt.current?.querySelector<HTMLElement>('[role="row"][data-key]')?.focus(),
      );
  };
  // **Ordered by facts** (ADR 0121 decision 5, #6006): Expiring, then blocks others, then the
  // longest wait, one chat's asks together (`asksOrder.ts`).
  const groups = inOrder(listed, (ask) => ageOf(plane, ask), now);
  const recent = useAnswered(plane);
  /** What answers said that the person must read, each under the scopes that hold the chat that
   *  asked. */
  const saidListed = recent.filter(
    (one) => one.said !== undefined && listedUnderChips(one.session),
  );
  // Read only while nothing waits, where the empty Inbox lists them (D-1700-7).
  const allowedLately = useAllowedLately(
    plane,
    drawsAsks && asks !== undefined && asks.length === 0,
  );
  /** A way out of a Notice drawn here was pressed on an ask: answered here once it goes. */
  const touch = useAnsweredWhenGone(plane, asks);
  /** Each chat's rows: a chat's held dispatches are one Notice, which asks about the first
   *  and says how many wait behind it. */
  const rows = groups.map((group) => {
    const placed = group.placed.filter(
      ({ ask }, at) =>
        ask.source !== "dispatch" ||
        group.placed.findIndex((one) => one.ask.source === "dispatch") === at,
    );
    return { ...group, placed, asks: placed.map(({ ask }) => ask) };
  });
  const ignore =
    onIgnore === undefined
      ? undefined
      : (ask: Shown) => ignoring.hold([askKey(ask)], () => onIgnore(ask.session));
  /** What the Undo of an Ignore says: whose ask went. */
  const ignoredSaid = () =>
    `Ignored ${(asks ?? [])
      .filter((ask) => ignoring.held.has(askKey(ask)))
      .map((ask) => chainSaid(ask.chain))
      .join(", ")}.`;
  const shapeOfAsk = (ask: Listed) => {
    const shape = shapeOf(ask, whyOf, onIgnore, asked);
    // A kept box draws its box and nothing that answers, ignores or opens it (#11265).
    return ask.gone !== true
      ? shape
      : {
          ...shape,
          reply: ask.source === "question",
          answerable: ask.source === "task-question",
          answers: false,
          decision: false,
          form: false,
          ignore: false,
        };
  };
  /** **The asks whose Answer is open** (#5651), by key: their forms are drawn, and stops. */
  const [answering, setAnswering] = useState<ReadonlySet<string>>(() => new Set());
  const answerOpen = (key: string, open: boolean) =>
    setAnswering((was) => {
      const next = new Set(was);
      if (open) next.add(key);
      else next.delete(key);
      return next;
    });
  const shapes = new Map(
    rows.flatMap((group) => group.asks).map((ask) => [askKey(ask), shapeOfAsk(ask)]),
  );
  // **What is drawn above each row, in order** (#1693, #1695): an ask's links and answers, a
  // chat elsewhere's, an update's. A row stands under what is above it, and an Allow on it waits
  // to settle whenever that changes (`useSettledPlace`), whatever draws the rows.
  // Not read yet, this project draws no ask: what waits elsewhere is still listed (qw359).
  /**
   * **Identical requests from several chats are one row** (ADR 0121 decision 6, #6009), where
   * each is a decision answered on its row: the group stands where its most urgent member did
   * (`asksSame.ts`).
   */
  const sameRows = withSame(rows, (ask) => {
    const shape = shapes.get(askKey(ask));
    return shape?.decision === true ? shape.offers : [];
  });
  const askRows = drawsAsks && asks !== undefined ? sameRows : [];
  /** Whether an ask's form is drawn: its Answer is open, or it is a kept box. */
  const isOpen = (ask: Listed) => ask.gone === true || answering.has(askKey(ask));
  const askPlaces = (ask: Shown) => {
    const shape = shapes.get(askKey(ask)) ?? shapeOfAsk(ask);
    const key = askKey(ask);
    const drawn = placeIds(key, shape, shape.answers ? shape.offers : [], isOpen(ask));
    // A box that becomes a kept one grows by its reason and buttons, and moves what is below.
    return (ask as Listed).gone ? [...drawn, `${key}:kept`] : drawn;
  };
  const places = [
    ...askRows.flatMap((row) =>
      row.kind === "chat"
        ? row.group.asks.flatMap(askPlaces)
        : [
            ...samePlaces(row.same),
            ...(answering.has(sameRowKey(row.same))
              ? row.same.placed.flatMap(({ ask }) => askPlaces(ask))
              : []),
          ],
    ),
    ...(drawsUpdates ? updatePlaces(updatesShown) : []),
  ];
  /** Whether Asks lists any row. */
  const anyAsk = askRows.length > 0;

  const leave = (event: KeyboardEvent<HTMLDivElement>) => {
    if (drawsAsks && triageKey(event)) return;
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    // **Leaving triage goes back where the keyboard was before ⌘⇧I** (#6016); else, or where
    // that has gone, to the chat in front.
    if (drawsAsks && triaging() && returnFromTriage()) return;
    onLeave();
  };

  /**
   * **Triage's keys on an ask's row** (ADR 0121 decision 9, #6016; `asksTriage.ts`): later moves
   * the keyboard to the next ask's lead; go to chat, snooze and stop press the row's own button,
   * so a key is refused where a click would be. Answers whether the key was one of them.
   */
  const triageKey = (event: KeyboardEvent<HTMLDivElement>): boolean => {
    const hit = pressed(event.nativeEvent, TRIAGE_KEY_IDS, { runnable: false });
    const key = hit === undefined ? undefined : triageKeyOf(event.nativeEvent, onAMac());
    const row = rowOf(event.target as Element);
    const list = listAt.current;
    if (key === undefined || row === null || list === null) return false;
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return true;
    if (key === "later") {
      const next = nextRow(list, row);
      if (next !== undefined) leadOf(next).focus();
      return true;
    }
    const button = buttonFor(row, key);
    if (button === null || button.hasAttribute("disabled")) return true;
    // Go to chat leaves Asks for the chat, and triage ends there.
    if (key === "go") endTriage();
    button.click();
    return true;
  };

  /**
   * **The keyboard stays in the list after an answer** (#1700): an ask answered here leaves
   * the list, and the button the keyboard was on goes with it. Focus on an element that goes is
   * focus on the page, where the next key does nothing, so it comes back to the first row: the
   * row itself, never one of its answers.
   * Only then: an element the keyboard left for the page while it is still drawn (a press on
   * nothing) is the person's own move, and the list never takes the keyboard back for it.
   */
  const listAt = useRef<HTMLDivElement>(null);
  const lastOn = useRef<Element | null>(null);
  /** Whether the list was last pressed by the pointer, and by no key since (#11224). */
  const byPointer = useRef(false);
  /** Where among the rows triage can land on the keyboard last was (#6016). */
  const lastRow = useRef(-1);
  /** **In triage, on to the next ask's lead** (ADR 0121 decision 9, #6016): the row that stood
   *  after the one answered stands where it stood, and past the last, the first comes round.
   *  Asks empty, the keyboard goes back where it was before ⌘⇧I. */
  const onToNext = (list: HTMLElement) => {
    const rows = triageRows(list);
    if (rows.length === 0) {
      if (!returnFromTriage()) onLeave();
      return;
    }
    const at = lastRow.current >= 0 && lastRow.current < rows.length ? lastRow.current : 0;
    leadOf(rows[at]).focus();
  };
  /** Where the keyboard goes once the element it was on has gone: nowhere while it stands. */
  const afterGone = () => {
    const was = lastOn.current;
    if (was === null || was.isConnected) return;
    lastOn.current = null;
    const list = listAt.current;
    if (list === null) return;
    const on = document.activeElement;
    // The list family may have put the keyboard on a row of its own choosing: in triage, a row
    // is no lead, so it goes on as from the page.
    const onARow = on !== null && list.contains(on) && rowOf(on) === on;
    if (on !== null && on !== document.body && !(drawsAsks && triaging() && onARow)) return;
    if (drawsAsks && triaging()) {
      onToNext(list);
      return;
    }
    // **The list never scrolls under the hand** (#11224): after an answer by the pointer, a scroll
    // to the first row would bring another ask's answer under it. After a key, the row with the
    // keyboard is brought into sight.
    list
      .querySelector<HTMLElement>('[role="row"][data-key]')
      ?.focus({ preventScroll: byPointer.current });
  };
  /** The latest {@link afterGone}, for the watch below, which outlives a render. */
  const goneLater = useRef(afterGone);
  useLayoutEffect(() => {
    goneLater.current = afterGone;
    afterGone();
  });
  /**
   * **The last row answered** (#6346): the list family takes a row out a commit after this
   * one, and where none stands after it, it gives the keyboard to nothing, so neither the commit
   * above nor `onFocus` sees it fall to the page. The list's own changes are watched for that,
   * a frame later, once the list family has put the keyboard where it puts it.
   */
  useEffect(() => {
    const list = listAt.current;
    if (list === null) return;
    const watch = new MutationObserver(() => requestAnimationFrame(() => goneLater.current()));
    watch.observe(list, { childList: true, subtree: true });
    return () => watch.disconnect();
  }, []);

  const [noticed, setNoticed] = useState(0);
  /** What Dismiss all on the Notices does now (#5650): none while no Notice has a Dismiss. */
  const [noticesClear, setNoticesClear] = useState<NoticesClear>();
  const {
    at: noticesAt,
    allows: noticesAllow,
    said: noticesSaid,
  } = useNoticeSettle<HTMLElement>("moves");
  const counted = useCallback(
    (count: number, listed: number, dot: NoticesDot) => {
      // The section is drawn while it lists anything, counted or not: a doctor finding alone
      // is still a Notice to read here.
      setNoticed(listed);
      onNotices?.(count);
      onDot?.(dot);
    },
    [onNotices, onDot],
  );

  /** **One ask's row** (#5649), under its chat or under the identical requests it joins (#6009). */
  const askRow = (ask: Shown, why: Standing) => (
    <Ask
      standing={why}
      key={askKey(ask)}
      plane={plane}
      ask={ask}
      dispatches={(asks ?? []).filter(
        (one) => one.session === ask.session && one.source === "dispatch",
      )}
      shape={shapes.get(askKey(ask)) ?? shapeOfAsk(ask)}
      open={isOpen(ask)}
      onOpen={(open) => answerOpen(askKey(ask), open)}
      where={whereOf(ask.session)}
      now={now}
      onGo={() => onGo(ask.session)}
      onAnswered={onAnswered}
      onIgnore={ignore === undefined ? undefined : () => ignore(ask)}
      onSnooze={
        snoozing === undefined || (ask as Listed).gone
          ? undefined
          : () =>
              void snoozing.snooze(
                chatsOf((asks ?? []).filter((one) => one.session === ask.session)),
                null,
              )
      }
      onStop={onStop === undefined || (ask as Listed).gone ? undefined : () => onStop(ask.session)}
      more={
        offers !== undefined && onPress !== undefined && ask.source.startsWith("sandbox-") ? (
          <ChatMenuButton session={ask.session} offers={offers} onPress={onPress} />
        ) : undefined
      }
      onTouched={(answer) => touch(ask, answer)}
      above={places.slice(0, places.indexOf(askKey(ask))).join("\n")}
    />
  );

  const drawn = (
    // A part is named by its view's tab panel (#3330), so only the whole list names itself.
    <section
      className="inbox"
      data-view={part ?? "inbox"}
      aria-label={part === undefined ? "Inbox" : undefined}
    >
      {/* Quiet first (#6017): its switch, and the summary of the Quiet that ended. */}
      {drawsAsks && quietTop}
      {/* **The chips** (ADR 0121, amended 2026-11-12), drawn while any scope lists something,
          as the Chats view's switch is: nothing to narrow otherwise, and an empty Asks is its one
          sentence. Each says its count above 0 only; Chat is greyed, with why, with no chat
          focused. */}
      {chipsDrawn && (
        <div className="inbox-scope">
          <ScopeSwitch
            label={SCOPE_LABEL}
            scopes={chips.map((one) => {
              const count = counts[one.scope] ?? 0;
              return {
                ...one,
                count: count > 0 ? count : undefined,
                name: count > 0 ? `${one.says}, ${count} waiting on you` : one.says,
                ...(one.scope !== "chat"
                  ? {}
                  : chat === undefined
                    ? { disabled: true, tip: NO_CHAT_FOCUSED }
                    : { tip: tasksSaid(chat.name, chat.tasks) }),
              };
            })}
            scope={scope}
            onPick={(to) => pickAsksScope(plane, to)}
            countAs="round"
          />
        </div>
      )}
      {/* **Updates' scope, and its two lists** (#5646): the scope switch as Asks draws it, then
          Mine or Project, Mine first. */}
      {part === "updates" &&
        Object.keys(updateCounts).length > 1 &&
        Object.values(updateCounts).some((count) => count > 0) && (
          <div className="inbox-scope">
            <ScopeSwitch
              label={UPDATES_SCOPE_LABEL}
              scopes={INBOX_SCOPES.flatMap((one) => {
                const count = updateCounts[one.scope];
                return count === undefined
                  ? []
                  : [
                      {
                        ...one,
                        count,
                        name: `${one.says}, ${count} ${count === 1 ? "update" : "updates"}`,
                      },
                    ];
              })}
              scope={updateScope}
              onPick={(to) => keepInboxScope(plane, to)}
            />
          </div>
        )}
      {part === "updates" && (
        <div className="inbox-scope">
          <ScopeSwitch label={FROM_LABEL} scopes={FROM_LISTS} scope={from} onPick={setFrom} />
        </div>
      )}
      {drawsAsks && snoozing !== undefined && asks !== undefined && (
        <SnoozeAll listed={listed.filter((ask) => !(ask as Listed).gone)} snoozing={snoozing} />
      )}
      {/* **Ask less** (#6010): Rules I made, and the asks a cool-off holds. */}
      {drawsAsks && (
        <div className="inbox-snooze">
          <RulesIMade />
          {cooling !== undefined && (
            <CoolingLine plane={plane} cooling={cooling.asks} until={cooling.until} />
          )}
        </div>
      )}
      {/* **Held forge acts** (one login F2): a tag, release, CI-file push or fork a chat asked for. */}
      {drawsAsks && <HeldActAsks plane={plane} listed={heldActsListed} />}
      {drawsAsks && <DismissUndo hold={ignoring} cause="ask-ignored" said={ignoredSaid} />}
      {/* What was just dismissed, while its Undo stands (#5650). */}
      {(part === "updates" || part === "notices") && <DismissUndo hold={hold} />}
      {/* **Asks and Updates are the list family's** (#3123, ruling B): ↑ and ↓ move between the
          rows, ← and → through a row's own links and answers, a reply box keeps its own keys,
          and typing finds no row (`ui/list/rowKeys.ts`). Each is one Tab stop. */}
      <div
        className="inbox-list"
        ref={listAt}
        // As each begins, before a button in the list takes it for its own.
        onPointerDownCapture={() => {
          byPointer.current = true;
        }}
        onKeyDownCapture={() => {
          byPointer.current = false;
        }}
        onKeyDown={leave}
        onFocus={(event) => {
          // The list family gives a row the keyboard a commit after the row it was in went:
          // in triage, it goes on from there to the next ask's lead (#6016).
          const was = lastOn.current;
          if (
            drawsAsks &&
            triaging() &&
            was !== null &&
            !was.isConnected &&
            rowOf(event.target) === event.target &&
            listAt.current !== null
          ) {
            lastOn.current = null;
            onToNext(listAt.current);
            return;
          }
          lastOn.current = event.target;
          const row = rowOf(event.target);
          if (row !== null && listAt.current !== null)
            lastRow.current = triageRows(listAt.current).indexOf(row);
        }}
        onBlur={(event) => {
          // Leaving for somewhere else lets go; an element taken away is still remembered.
          if (event.relatedTarget !== null && !listAt.current?.contains(event.relatedTarget))
            lastOn.current = null;
          // Leaving Asks ends triage (#6016): the person went somewhere of their own.
          if (
            drawsAsks &&
            event.relatedTarget instanceof Element &&
            event.relatedTarget.closest(ASKS_LIST) === null
          )
            endTriage();
        }}
      >
        {/* **What an answer said that the person must read** (#5890): Keep blocked on a vault
            the chat's persona already holds does not stop its runs, and says where to. Above
            whatever waits, until dismissed, since the row it was pressed on has gone. Drawn with the
            asks and narrowed by the chips (ADR 0121, amended 2026-11-12, decision 9): one about a
            chat is listed in every scope that holds its chat, one about no chat only under
            Project, which lists every one, so none is lost. */}
        {drawsAsks && saidListed.length > 0 && (
          <NoticeList>
            {saidListed.map((one) =>
              one.said === undefined ? null : (
                <Notice
                  key={`${one.at}:${chainSaid(one.chain)}:${one.says}`}
                  cause={`answer-said:${one.at}:${chainSaid(one.chain)}:${one.says}`}
                  // As the refused vault's own Notice says the same sentence: news.
                  tone="news"
                  // Where the sentence sends the person to the Allowed list, a press goes
                  // there (#5939); Dismiss stays beside it.
                  link={
                    one.allowedList === true
                      ? {
                          label: OPEN_ALLOWED_LIST,
                          onPress: () =>
                            showSettingsLink(
                              ALLOWED_LIST,
                              plane,
                              one.session === undefined ? undefined : { plane, chat: one.session },
                            ),
                        }
                      : undefined
                  }
                  onDismiss={() => dismissSaid(plane, one)}
                >
                  <strong>{chainSaid(one.chain)}</strong>
                  {": "}
                  {capMarks(one.said).text}
                </Notice>
              ),
            )}
          </NoticeList>
        )}
        {!drawsAsks ? null : asks === undefined ? (
          // Not read yet is not empty; what the window already knows waits wider is offered.
          <EmptyScope said={NOT_READ_YET} wider={wider} onWiden={widen} />
        ) : rows.length === 0 && heldActsListed.length === 0 ? (
          wider === undefined ? (
            <Empty
              recent={recent.slice(0, MOST_ANSWERED)}
              allowed={allowedLately}
              quiet={quiet.length > 0 ? quietSaid(quiet) : undefined}
              onAllChats={onAllChats}
            />
          ) : (
            <EmptyScope
              said={`Nothing is waiting on you in ${asksScopeOf(scope)}.`}
              wider={wider}
              onWiden={widen}
            />
          )
        ) : null}
        {drawsAsks && anyAsk && (
          <List aria-label={ASKS} className="inbox-rows" disallowTypeAhead>
            {askRows.map((row) => {
              if (row.kind === "same") {
                const key = sameRowKey(row.same);
                const open = answering.has(key);
                return (
                  <ListRowSection
                    key={key}
                    id={`chats:${key}`}
                    className="inbox-chat inbox-same-chats"
                    title={
                      <span className="inbox-chain ui-text-secondary ui-text-strong">
                        {row.same.placed.map(({ ask }) => chainSaid(ask.chain)).join(", ")}
                      </span>
                    }
                    named
                    // Its chats by session, as a landing finds them.
                    data-sessions={row.same.placed.map(({ ask }) => ask.session).join(" ")}
                  >
                    <SameAsk
                      plane={plane}
                      same={row.same}
                      open={open}
                      onOpen={(to) => answerOpen(key, to)}
                      above={places.slice(0, places.indexOf(key)).join("\n")}
                      now={now}
                      onAnswered={onAnswered}
                    />
                    {open && row.same.placed.map(({ ask, why }) => askRow(ask, why))}
                  </ListRowSection>
                );
              }
              const group = row.group;
              return (
                <ListRowSection
                  key={group.session}
                  id={`chat:${group.session}`}
                  className="inbox-chat"
                  title={
                    <span className="inbox-chain ui-text-secondary ui-text-strong">
                      {(() => {
                        const persona = personaOf?.(group.session);
                        return persona ? <PersonaMark persona={persona} /> : null;
                      })()}
                      {chainSaid(group.chain)}
                    </span>
                  }
                  named
                  data-session={group.session}
                >
                  {group.placed.map(({ ask, why }) => askRow(ask, why))}
                </ListRowSection>
              );
            })}
          </List>
        )}
        {/* **A chat that cannot say it waits is the ✋'s** (#1695, FROM_THE_HAND): in Asks,
              where the hand lands, after what waits elsewhere (#5644). Never counted on the
              status line, so the Notices' count is the same wherever it is listed. */}
        {part === "asks" && elsewhere !== undefined && quietListed.length > 0 && (
          <NoticeList>
            <QuietNotices plane={plane} quiet={quietListed} onPress={elsewhere.onPress} />
          </NoticeList>
        )}
        {drawsNotices &&
          (notices !== undefined ||
            (part === undefined && quietListed.length > 0) ||
            windowLines !== undefined) && (
            <section
              className="inbox-notices"
              aria-label={NOTICES}
              hidden={
                noticed === 0 &&
                windowLinesCount === 0 &&
                resultsCount === 0 &&
                (findable === undefined || part !== "notices" || findable.dismissed.size === 0) &&
                (reading === undefined || reading.length === 0)
              }
              ref={noticesAt}
            >
              <div className="inbox-updates-head">
                <PanelSectionTitle level={3} className="inbox-chain">
                  {NOTICES}
                </PanelSectionTitle>
                {/* **Dismiss all** (#5650): each listed Notice's own Dismiss, the Notices
                      without one left standing; an Undo stands where the view holds it. */}
                {part === "notices" && noticesClear !== undefined && (
                  <Button
                    size="sm"
                    variant="ghost"
                    tooltip={DISMISS_ALL_TIP}
                    onPress={() => {
                      const { keys, out } = noticesClear.take();
                      holdOrCarryOut(hold, keys, out);
                    }}
                    className="inbox-go"
                  >
                    {DISMISS_ALL}
                  </Button>
                )}
              </div>
              <NothingDone said={noticesSaid} />
              {/* What may yet list a Notice here, each with its own mark (#5325): not read yet
                  is not nothing to say. */}
              {reading?.map((said) => (
                <p key={said} className="pending" aria-busy="true">
                  <LoaderCircle className="node-icon spinning" aria-hidden="true" />
                  {said}
                </p>
              ))}
              {/* The window's own lines, listed first: the window draws its one list here. */}
              {placeWindowLines !== undefined && (
                <div className="inbox-window-lines" ref={placeWindowLines} />
              )}
              <NoticeWayGuard value={noticesAllow}>
                <NoticeList
                  onCount={counted}
                  onCauses={onNoticeCauses}
                  onAnswer={onNoticeAnswer}
                  hold={part === "notices" ? hold : undefined}
                  onClear={setNoticesClear}
                  findable={part === "notices" ? findable : undefined}
                >
                  {aboutListed(undefined) ? notices : null}
                  {elsewhere !== undefined && part === undefined && (
                    <QuietNotices plane={plane} quiet={quietListed} onPress={elsewhere.onPress} />
                  )}
                </NoticeList>
              </NoticeWayGuard>
              {/* **Results** (#3344): what the person's actions answered, newest first, each the
              notice that stood at the top of the content, with the same ways on. */}
              {placeResults !== undefined && (
                <section aria-label={RESULTS} hidden={resultsCount === 0}>
                  <PanelSectionTitle level={3} className="inbox-chain">
                    {RESULTS}
                  </PanelSectionTitle>
                  <div className="inbox-results" ref={placeResults} />
                </section>
              )}
            </section>
          )}
        {/* The teammate Notices, under Project alone (#5646): never counted, so no `onCount`
              reaches the status line. */}
        {drawsUpdates && updatesShown !== undefined && (
          <UpdateList updates={updatesShown} places={places}>
            {part === "updates" && from === "project" && fromTheProject !== undefined && (
              <NoticeList
                onCount={(_, listed) => setTeammates(listed)}
                hold={hold}
                onClear={setTeammatesClear}
              >
                {fromTheProject}
              </NoticeList>
            )}
          </UpdateList>
        )}
        {part === "updates" &&
          (updatesShown?.rows ?? []).length === 0 &&
          (from === "mine" || fromTheProject === undefined || teammates === 0) && (
            <EmptyState headline={NOTHING_FROM[from]} />
          )}
        {part === "notices" &&
          noticed === 0 &&
          windowLinesCount === 0 &&
          resultsCount === 0 &&
          (reading === undefined || reading.length === 0) && (
            <EmptyState headline={NOTHING_STANDS} />
          )}
      </div>
    </section>
  );
  // **What its rows read of what is New** (#6002): the project's seen record, where it is given.
  return (
    <DraftsContext.Provider value={drafts}>
      {seen === undefined ? drawn : <SeenRowsOf.Provider value={seen}>{drawn}</SeenRowsOf.Provider>}
    </DraftsContext.Provider>
  );
});

/** Where the window's own lines are drawn in a project's Inbox, and how many there are. */
export type WindowLines = {
  /** Handed the element the window's list is drawn into, and `null` once it goes. */
  at: (element: HTMLDivElement | null) => void;
  /** How many lines the window lists now. */
  count: number;
  /** Handed the element the window's kept results are drawn into, under the Notices (#3344). */
  resultsAt?: (element: HTMLDivElement | null) => void;
  /** How many results the window keeps for this project. */
  results?: number;
};
