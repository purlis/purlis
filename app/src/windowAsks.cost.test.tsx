// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, rootOf, settled, type Asked } from "./projectSwitch.testkit";
import { SETTLE_MS as ASKS_SETTLE_MS } from "./asks";
import { AFTER_GIT_MOVED_MS } from "./afterGitMoved";
import { AFTER_A_MOVE_MS } from "./ChatGauge";
import { keepTheirOrder } from "./commandOrder";
import { READ_AGAIN_MS } from "./finishRows";
import { panes } from "./countedPane.testkit";
import { countReactsCommits } from "./reactCommits.testkit";
import { stripNamed } from "./test-strips";
import { followTheLanes } from "./reads";

// As `main.tsx` wires them: the lanes, then the store's following of them (`reads.ts`), so a
// read asked by several parts at once is counted as the one ask the core is sent.
keepTheirOrder();
followTheLanes();

/**
 * **What the window listens for, and what it asks the core for the things that happen to it
 * most** (FS-G1b, #7895, epic #7889): the Tauri listeners it holds, by event name, and the
 * commands it sends for a focus, for each kind of `plane-changed`, for a turn ending off screen
 * and on screen, for a pane mounted and for a chat started.
 *
 * The slow log of 2026-11-27 found the trivial per-chat reads all inside stalls, made where a
 * pane mounts and some fifteen notices each make a `listen` and a read of their own, and each
 * `plane-changed` counted some forty times before the filters ran. These are the counts the
 * W-tickets lower (W1, #7909: one listener per event per window): each command by its name, a
 * listen and an unlisten by their event's, never a total, so one ask fewer is seen to be.
 *
 * At G1a's fixed load (`windowDraws.cost.test.tsx`), one project of 50 chats over two
 * workspaces, each chat in a tab of its own holding one pane, and the same counts at 10 chats:
 * what the window holds and asks is per window, never per chat. No beat runs and the window's
 * clock is held, so nothing but the one thing measured asks. Held by counts, the same on every
 * machine (ADR 0086).
 *
 * **A count that goes down is a W-ticket's win**: lower the table here in the same pull request,
 * and say which ask went and why. One that goes up is a regression.
 */

countReactsCommits();

vi.mock("./SessionPane", async () => ({
  SessionPane: (await import("./countedPane.testkit")).CountedPane,
}));

// The window's beats do not run, and none has passed: a beat landing inside a measured moment
// asks what it reads.
vi.mock("./whileShown", async (actual) => ({
  ...(await actual<typeof import("./whileShown")>()),
  everyWhileShown: () => () => {},
  aBeatSince: () => false,
}));

// The window's clocks are held still, so no read is caught up for the time a slow runner took.
beforeEach(() => {
  const now = performance.now();
  vi.spyOn(performance, "now").mockReturnValue(now);
  const today = Date.now();
  vi.spyOn(Date, "now").mockReturnValue(today);
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

/** Each kind of `plane-changed` the core sends, by its answer; `null` is a change the core
 *  could not place, which concerns every reader. `panels` is every workspace's. */
const KINDS = [
  "sidebar",
  "panels",
  "rootPanels",
  "instructions",
  "curations",
  "settings",
  "git",
  "views",
  null,
] as const;

const kindName = (kind: (typeof KINDS)[number]) => kind ?? "not known";

/** How many times each command was sent, by name; a listen or an unlisten by its event's. */
type Asks = Record<string, number>;

function asksIn(asked: readonly Asked[]): Asks {
  const out: Asks = {};
  for (const one of asked) {
    const name = one.event === undefined ? one.cmd : `${one.cmd} ${one.event}`;
    out[name] = (out[name] ?? 0) + 1;
  }
  return out;
}

/**
 * **The events a window asked the core to listen for more than once**, by how many times: none,
 * since the window holds one listener per event however many of its parts listen (`here.ts`, W1,
 * #7909).
 */
const listenedMoreThanOnce = (listens: Asks): Asks =>
  Object.fromEntries(Object.entries(listens).filter(([, times]) => times !== 1));

/** What a window holds and asks, each by its name. */
type Measured = {
  /** How many times it asked the core to listen, by event, as it loaded. */
  listensOnLoad: Asks;
  /** The Tauri listeners it holds, by event, once it has settled. */
  listeners: Asks;
  /** What it asks as it is focused again. */
  focus: Asks;
  /** What it asks for each kind of `plane-changed`, by the kind's name. */
  planeChanged: Record<string, Asks>;
  /** What it asks as a chat's turn ends in a workspace not in front: a background chat's. */
  turnEndOffScreen: Asks;
  /** What it asks as the turn of the chat in its pane ends: the chat on screen. */
  turnEndOnScreen: Asks;
  /** The chats each finishes read named (`finished_turns`), for each turn's end. */
  finishesNamed: { offScreen: (readonly number[])[]; onScreen: (readonly number[])[] };
  /**
   * The chats each finishes read named while chats wait on the person mid-turn and others end
   * (#8092): as the waiting chats move, then as each other chat's turn ends.
   */
  finishesNamedWhileOthersWait: {
    waits: (readonly number[])[];
    ends: (readonly number[])[][];
  };
  /** What it asks as its pane is given another chat. */
  paneMount: Asks;
  /** What it asks as the person starts a chat. */
  chatStart: Asks;
};

/**
 * **What the window holds and asks now: the baseline** (2026-11-28, on main at 028585af1e; the
 * listeners, a pane given a chat and a chat started lowered by W1, #7909; `sandbox_state` by
 * W0, #7908). Measured as `main.tsx` wires the window, its reads in the window's one store
 * (`reads.ts`, W4a, #7912), which moved none of these: each moment's `sandbox_state`, and the
 * older sandbox's two reads, were one ask already. Its store is what holds them there: with a key
 * of each reader's own, a focus asks `sandbox_state` five times.
 *
 * - **Listeners:** 87, one for each of 87 events: the window's one listener per event
 *   (`here.ts`, W1). `your-theme-chosen` (#10262) re-reads your theme when another window
 *   chooses it; `repos-glance` (#10747) says the project's low disks, for the title bar's notice,
 *   to a window that does not hold the Repos view. `phones-changed` says when a phone gives a new
 *   key that waits for a press (`PhoneNewKeyNotice.tsx`, ADR 0136 as amended 2026-12-26). Before
 *   W1, 219: `plane-changed` was held 24 times, `chat-events` 7,
 *   `asks-changed` 5, and two events once for each chat open and once more (51 each at 50
 *   chats).
 * - **A focus:** 14 asks, among them the asks, the saving rows, the alerts and the sandbox's
 *   standing, `sandbox_state` once. Before W0, 16: four sandbox notices each asked it at once,
 *   now one ask they share (`reads.ts`).
 * - **`plane-changed`:** each kind reads what holds its answer. `settings` costs 16 asks
 *   (`extensions_on` twice; `sandbox_state` once, four times before W0); `git` 5, the last
 *   4.5 s after it; a change the core could not place 29, every reader's (32 before W0).
 *   Nothing on screen holds `rootPanels`.
 * - **A turn's end:** off screen, a chat of the workspace not in front, 6 asks: the finishes once
 *   (`finishRows.ts`), its new finish row kept in the Inbox (`note_inbox_updates`), the asks, the
 *   signings, the window's word to the others and the chats' states for a paired phone
 *   (`phone_chat_states`, #10130). On screen, the chat in the pane, 8: the same
 *   six and the gauge twice, at once and a moment later (`ChatGauge.tsx`). The finishes read
 *   names only the chat that ended (C3, #7903); before it, every chat the window knew of, 50 at
 *   50 chats. The core answers each read with the named chats' finishes, a new one for the chat
 *   that ended, so a read the window took for short would show here as the chat named again.
 * - **A pane given another chat** (a press on its tab): 12 asks. The terminal is kept and the
 *   chat's notices are mounted anew, by the chat (`ChatNotices`, #1486): each notice's read once,
 *   in the window's store (`reads.ts`, W4b, #7913), no listen, and the gauge twice. Before W4b,
 *   13: the hibernated band and the hibernated screen under it each read `chat_hibernated`, now
 *   one key they share. Before W1, 33: each notice's ten listens and ten unlistens too, which the
 *   window's one listener per event keeps through the notices' remount.
 * - **A chat started** from a split: 38 asks, the picker's reads, the start, the step it is on
 *   (`start_chat_step`, asked at once as Start is pressed, #7865), and two panes' notices, the new chat's and the first chat's, which the split mounts again beside it. Before
 *   W4b, 39: `chat_hibernated` twice for each pane. Before W1, 70: the 30 more were the notices'
 *   20 listens and 10 unlistens. The two panes' `signing_waiting`, shared since H6, is one ask:
 *   counted twice until W0 measured the window with its reads shared.
 */
const BASELINE: Omit<Measured, "listensOnLoad"> = {
  listeners: {
    "artifact-pins-moved": 1,
    "asks-changed": 1,
    "asks-notified": 1,
    "branch-changed": 1,
    "browser-ask-ended": 1,
    "chat-browsers-ended": 1,
    "chat-browsers-listed": 1,
    "chat-events": 1,
    "chat-hibernation-changed": 1,
    "chat-input-refused": 1,
    "chat-lost-with-the-host": 1,
    "chat-mcp-failed": 1,
    "chat-move": 1,
    "chat-project-settings-changed": 1,
    "chat-restored": 1,
    "chat-sandbox-blocked": 1,
    "chat-stop": 1,
    "chat-vault-refused": 1,
    "chats-reconnecting": 1,
    "cluster-pool-added": 1,
    "dispatch-arrival": 1,
    "dispatch-away-changed": 1,
    "dispatch-grant-needed": 1,
    "editor-tab-opened": 1,
    "engine-download": 1,
    "engine-sandbox-needed": 1,
    "extension-heard": 1,
    "files-changed": 1,
    "files-unwatched": 1,
    "forge-sign-in-ended": 1,
    "forge-sign-in-trouble": 1,
    "fresh-runners-kept": 1,
    "handoff-arrived": 1,
    "harness-by-hand": 1,
    "inbox-update-kept": 1,
    "kill-switch": 1,
    "layout-moved": 1,
    "layout-reported": 1,
    "note-cleared": 1,
    "notes-asked": 1,
    "notes-handed": 1,
    "open-plane": 1,
    "phones-changed": 1,
    "plane-changed": 1,
    "plane-closed": 1,
    "pool-disk": 1,
    "pool-mints-without-asking": 1,
    "pool-network-checked": 1,
    "pool-no-room": 1,
    "pool-pin-changed": 1,
    "pool-setup-ready": 1,
    "pool-setup-started": 1,
    "pool-sign-in-confirm": 1,
    "pool-sign-ins-wanted": 1,
    "pool-tried": 1,
    "queued-merges-unread": 1,
    "prerequisites-changed": 1,
    "press-here": 1,
    "project-ready": 1,
    "projects-arrived": 1,
    "quiet-changed": 1,
    "quit-asked": 1,
    "report-drafts-changed": 1,
    "repos-glance": 1,
    // The Explorer's set-aside lines follow the Repos model (A4.3, R-641): one listener for
    // every Explorer of the project, until X1 mounts Repos.
    "repos-model-changed": 1,
    "restarts-owed": 1,
    "run-offer": 1,
    "sandbox-policy-changed": 1,
    "session-bus://answers": 1,
    // The session host is of another build than the window (#10478).
    "session-host-another-build": 1,
    "session-host-failing": 1,
    "session-host-not-in-the-background": 1,
    "settings-asked": 1,
    // A tab window's ⌘, or settings link, shown here by the holder (#10012).
    "settings-asked-here": 1,
    "smart-close": 1,
    "task-quiet": 1,
    "theme-drafts-close-handed": 1,
    "theme-folders-changed": 1,
    "tls-pool-added": 1,
    "unsaved-claim": 1,
    "unsaved-mirror": 1,
    "unsaved-moving": 1,
    "update://checked": 1,
    "update://failed": 1,
    "update://installed": 1,
    "vaults-to-move": 1,
    "window-hello": 1,
    "window-said": 1,
    "windows-changed": 1,
    "your-theme-chosen": 1,
  },
  focus: {
    alerts_everywhere: 1,
    asks_waiting: 1,
    // The shown pane's, once: `purlis pool left-behind --remove` tells the app nothing (#8581).
    chat_lost_with_the_host: 1,
    chats_level_why: 1,
    chats_on_older_sandbox: 1,
    clones_to_vouch: 1,
    draw_native_window: 1,
    harness_cards: 1,
    // The window tells the forge poller what it shows, once each time it gains the focus, so the
    // window the person is in says last (W3b, #735; `useMergeFocus`, `mergeFocus.ts`). It is a
    // window `focus` listener of the DOM's, not a Tauri one: the listeners above do not move.
    merge_watch_focus: 1,
    plane_fetch: 1,
    plane_saving: 1,
    // No `project_policy_state`: the policy is read on the prerequisites event, never on a focus
    // (#7720, ADR 0130 §1).
    sandbox_state: 1,
    stale_clones: 1,
    workspace_saving: 1,
  },
  planeChanged: {
    sidebar: {
      dispatch_arrival: 1,
      finished_tasks: 1,
      persona_marks: 1,
      plane_sidebar: 1,
    },
    panels: {
      workspace_panels: 1,
    },
    // Nothing reads `rootPanels` at this load: its reader follows it only while the plane root is
    // in front (`usePlaneRootPanels`, `PlaneView.tsx`), and here a workspace is. Kept, so a reader
    // that comes is seen.
    rootPanels: {},
    instructions: {
      chats_plane_updated: 1,
    },
    curations: {
      ask_persona_offer: 1,
      curation_offers: 1,
    },
    settings: {
      ask_persona_offer: 1,
      asks_waiting: 1,
      chats_level_why: 1,
      chats_on_older_sandbox: 1,
      extension_facts: 1,
      extension_views: 1,
      extensions_on: 2,
      harness_cards: 1,
      project_icons_drawn: 1,
      project_lives_here: 1,
      project_policy_state: 1,
      project_read_only: 1,
      project_theme_drawn: 1,
      sandbox_state: 1,
      theme_in_force: 1,
    },
    git: {
      alerts_everywhere: 1,
      clones_to_vouch: 1,
      plane_saving: 1,
      stale_clones: 1,
      workspace_saving: 1,
    },
    views: {
      artifact_pins: 1,
    },
    "not known": {
      alerts_everywhere: 1,
      artifact_pins: 1,
      ask_persona_offer: 1,
      asks_waiting: 1,
      chats_level_why: 1,
      chats_on_older_sandbox: 1,
      chats_plane_updated: 1,
      clones_to_vouch: 1,
      curation_offers: 1,
      dispatch_arrival: 1,
      extension_facts: 1,
      extension_views: 1,
      extensions_on: 2,
      finished_tasks: 1,
      harness_cards: 1,
      persona_marks: 1,
      plane_saving: 1,
      plane_sidebar: 1,
      project_icons_drawn: 1,
      project_lives_here: 1,
      project_policy_state: 1,
      project_read_only: 1,
      project_theme_drawn: 1,
      sandbox_state: 1,
      stale_clones: 1,
      theme_in_force: 1,
      workspace_panels: 1,
      workspace_saving: 1,
    },
  },
  turnEndOffScreen: {
    asks_waiting: 1,
    finished_turns: 1,
    note_inbox_updates: 1,
    // The chat's state moved, so the page tells what a paired phone is told of each chat, once
    // (`phone_chat_states`, #10130). It is sent only when a chat's state or its time moves.
    phone_chat_states: 1,
    signing_waiting: 1,
    "plugin:event|emit window-said": 1,
  },
  // Only the chat whose turn ended (C3, #7903). Before it, every chat the window knew of: 50 at
  // 50 chats and 10 at 10, both turn ends.
  finishesNamed: { offScreen: [[2]], onScreen: [[1]] },
  // Chats 4, 5 and 6 ask the person mid-turn, which logs no finish, so each read of them comes
  // back short (`finishRows.ts`, #8092): they are named as they move, at the timed read again a
  // moment later, and at the next read, chat 7's end. Past that their ends count as read
  // through, and chat 8's end names chat 8 alone: two more namings each, and none after.
  finishesNamedWhileOthersWait: {
    waits: [
      [4, 5, 6],
      [4, 5, 6],
    ],
    ends: [[[4, 5, 6, 7]], [[8]]],
  },
  turnEndOnScreen: {
    asks_waiting: 1,
    chat_usage: 2,
    finished_turns: 1,
    note_inbox_updates: 1,
    // The chat's state moved, so the page tells what a paired phone is told of each chat, once
    // (`phone_chat_states`, #10130). It is sent only when a chat's state or its time moves.
    phone_chat_states: 1,
    signing_waiting: 1,
    "plugin:event|emit window-said": 1,
  },
  paneMount: {
    chat_hibernated: 1,
    chat_lost_with_the_host: 1,
    chat_skills_missing: 1,
    chat_usage: 2,
    dispatch_arrival: 1,
    mcp_failures: 1,
    persona_grants_held: 1,
    signing_waiting: 1,
    task_quiet: 1,
    tasks_sharing_a_folder: 1,
    window_layout: 1,
  },
  chatStart: {
    asks_waiting: 1,
    chat_hibernated: 2,
    chat_lost_with_the_host: 2,
    chat_order: 1,
    chat_skills_missing: 2,
    chat_usage: 4,
    dispatch_arrival: 1,
    dispatch_grants_needed: 1,
    finished_tasks: 1,
    harness_setup_found: 1,
    held_acts_waiting: 1,
    mcp_failures: 2,
    persona_grants_held: 2,
    plane_sidebar: 1,
    pool_setup_in_the_picker: 1,
    project_settings: 1,
    rules_made: 1,
    signing_waiting: 1,
    start_chat: 1,
    start_chat_step: 1,
    start_details: 1,
    start_options_first: 1,
    start_runs_on: 1,
    task_quiet: 2,
    tasks_sharing_a_folder: 2,
    vault_refusals: 1,
    window_layout: 1,
    "plugin:event|emit window-said": 1,
  },
};

const WORKSPACES = 2;

/**
 * **The longest a moment's own asks wait to be sent**, each longer than the one `settled` looks
 * for: a chat's move, a settings change or a focus has the asks read again after a burst
 * (`asks.ts`); a pane given a chat reads its gauge again a moment later (`ChatGauge.tsx`); and git
 * moving has the saving rows, the alerts and the stale clones read each at its own turn
 * (`afterGitMoved.ts`, H8), the last of them after the others.
 */
const FOLLOWED_FOR = {
  asks: ASKS_SETTLE_MS,
  pane: AFTER_A_MOVE_MS,
  git: AFTER_GIT_MOVED_MS.staleClones,
} as const;

/**
 * Past the wait `after` which the moment's last ask is sent, and until all it asked has been
 * answered: each moment owns the asks it starts, and none lands in the next.
 */
async function askedAll(asked: Asked[], after: number): Promise<void> {
  await act(async () => {
    await new Promise((done) => setTimeout(done, after + ASKS_SETTLE_MS * 4));
  });
  await settled(asked);
}

/** What a window holding `chats` chats listens for, and asks for each of its moments. */
async function asksFor(chats: number): Promise<Measured> {
  const plane = rootOf(0);
  /** The turns each chat has ended, as the event log holds them: one finish each. */
  const ends = new Map<number, number[]>();
  const { asked, listeners, planeChanged, chatMoved } = await aWindow(
    { projects: 1, chats, workspaces: WORKSPACES },
    {
      // What `finished_turns` answers: each named chat's finishes, so a read that comes back
      // with none new for the chat that ended is one the window asks again (`finishRows.ts`).
      finished_turns: ({ sessions }) => ({
        turns: (sessions as number[]).flatMap((session) =>
          (ends.get(session) ?? []).map((at) => ({
            session,
            key: `turn-${session}-${at}`,
            at,
            failed: false,
            blocked: 0,
            blocks: [],
          })),
        ),
        locks: "0",
      }),
    },
  );
  const tabs = within(stripNamed("Tabs")).getAllByRole("tab");
  // The load is there: a tab for each chat of the workspace in front, and one pane on screen.
  expect(tabs).toHaveLength(chats / WORKSPACES);
  expect(screen.getAllByTestId("pane")).toHaveLength(1);
  expect(tabs[1]).toHaveAttribute("aria-selected", "false");
  // Session 2 is in the workspace not in front, a background chat; session 1 is the pane's.
  const move = (session: number, state: string, at: number) => {
    // The host writes the line that ended the turn as the window is told of it.
    if (state === "done") ends.set(session, [...(ends.get(session) ?? []), at]);
    chatMoved({
      plane,
      session,
      state,
      needs_you: false,
      queue: [],
      sequence: 1_000 + at,
      moved_at: 1_000 + at,
      reports: [],
      refusals: [],
    });
  };
  // The window knows each chat's state, as it does once the core has told it them: every other
  // chat at the end of its turn, as most of a window's are, so the window has read their finishes
  // once as it heard them. Sessions 1 and 2 are heard of once before, working, so what is counted
  // is their turn ending; and the window's own pane, moved with it, has read its gauge again.
  for (let session = chats; session > 2; session--) act(() => move(session, "done", 0));
  act(() => move(2, "working", 0));
  act(() => move(1, "working", 1));
  await askedAll(asked, FOLLOWED_FOR.pane);
  const held = listeners();
  const listensOnLoad = asksIn(asked.filter((one) => one.cmd === "plugin:event|listen"));

  /** The asks the moment started, every one of them answered, the last `after` it. */
  const measuredAsked = async (
    moment: () => Promise<void> | void,
    after: number = FOLLOWED_FOR.asks,
  ): Promise<Asked[]> => {
    const from = asked.length;
    await moment();
    await askedAll(asked, after);
    return asked.slice(from);
  };
  const measured = async (moment: () => Promise<void> | void, after?: number): Promise<Asks> =>
    asksIn(await measuredAsked(moment, after));
  /** The chats each finishes read of `asks` named. */
  const finishesNamedIn = (asks: readonly Asked[]) =>
    asks.filter((one) => one.cmd === "finished_turns").map((one) => one.sessions ?? []);

  const focus = await measured(() => act(() => void fireEvent.focus(window)));

  // Git moved, or what moved is not known and git may have.
  const movesGit = (kind: (typeof KINDS)[number]) => kind === "git" || kind === null;
  const planeChangedAsks: Record<string, Asks> = {};
  for (const kind of KINDS)
    planeChangedAsks[kindName(kind)] = await measured(
      () => planeChanged(plane, kind),
      movesGit(kind) ? FOLLOWED_FOR.git : FOLLOWED_FOR.asks,
    );

  const offScreen = await measuredAsked(() => act(() => move(2, "done", 2)));
  const turnEndOffScreen = asksIn(offScreen);
  // The pane's chat: its gauge reads at once and again a moment later (`ChatGauge.tsx`).
  const onScreen = await measuredAsked(() => act(() => move(1, "done", 3)), FOLLOWED_FOR.pane);
  const turnEndOnScreen = asksIn(onScreen);

  // Chats 4, 5 and 6 of the workspace not in front work, then ask the person mid-turn at once:
  // an end the log writes no finish for. Each moment waits past the timed read again, so what
  // it names is the same on every machine.
  const waitingChats = [4, 5, 6];
  act(() => waitingChats.forEach((session) => move(session, "working", 4)));
  await askedAll(asked, FOLLOWED_FOR.asks);
  const again = READ_AGAIN_MS * 2;
  const waits = await measuredAsked(
    () => act(() => waitingChats.forEach((session) => move(session, "waiting", 5))),
    again,
  );
  const othersEnd: (readonly number[])[][] = [];
  for (const [session, at] of [
    [7, 6],
    [8, 8],
  ]) {
    act(() => move(session, "working", at));
    othersEnd.push(
      finishesNamedIn(await measuredAsked(() => act(() => move(session, "done", at + 1)), again)),
    );
  }

  Object.assign(panes, { started: 0, stopped: 0 });
  const paneMount = await measured(
    () => act(() => void fireEvent.click(tabs[1])),
    FOLLOWED_FOR.pane,
  );
  // The press gave the pane the chat of the tab it brought to the front, and kept its terminal.
  expect(tabs[1]).toHaveAttribute("aria-selected", "true");
  expect(screen.getByTestId("pane")).toHaveTextContent("session 3");
  expect(panes, "terminals for the press").toEqual({ started: 0, stopped: 0 });

  Object.assign(panes, { started: 0, stopped: 0 });
  const chatStart = await measured(async () => {
    fireEvent.click(screen.getAllByRole("button", { name: "Split right" })[0]);
    fireEvent.click(await screen.findByRole("button", { name: "Start chat" }));
    await waitFor(() => expect(screen.getAllByTestId("pane")).toHaveLength(2));
  }, FOLLOWED_FOR.pane);
  // The split started the new chat's terminal and the first chat's again beside it.
  expect(panes, "terminals for the start").toEqual({ started: 2, stopped: 1 });

  // Each moment happened: the focus and the settings change read the asks, once each, as a
  // chat's move does (`windowDraws.cost.test.tsx`); each turn's end read the finishes once
  // (`finishRows.ts`), witnessed apart from the gauge, so a gauge that stops reading is a table's
  // red and not this one; the start was sent once.
  expect(focus.asks_waiting, "asks read for the focus").toBe(1);
  expect(planeChangedAsks.settings.asks_waiting, "asks read for the settings change").toBe(1);
  expect(turnEndOffScreen.finished_turns, "finishes read for the turn's end off screen").toBe(1);
  expect(turnEndOnScreen.finished_turns, "finishes read for the turn's end on screen").toBe(1);
  expect(chatStart.start_chat, "starts sent for the chat").toBe(1);

  return {
    listensOnLoad,
    listeners: held,
    focus,
    planeChanged: planeChangedAsks,
    turnEndOffScreen,
    turnEndOnScreen,
    finishesNamed: { offScreen: finishesNamedIn(offScreen), onScreen: finishesNamedIn(onScreen) },
    finishesNamedWhileOthersWait: { waits: finishesNamedIn(waits), ends: othersEnd },
    paneMount,
    chatStart,
  };
}

describe("what the window listens for and asks the core", () => {
  it("holds the listeners and sends the asks the baseline says for each moment, at 50 chats", async () => {
    const atFifty = await asksFor(50);
    // Each apart, so a red run names the one that moved.
    expect
      .soft(listenedMoreThanOnce(atFifty.listensOnLoad), "events listened for more than once")
      .toEqual({});
    expect.soft(atFifty.listeners, "listeners held").toEqual(BASELINE.listeners);
    expect.soft(atFifty.focus, "a focus").toEqual(BASELINE.focus);
    for (const kind of KINDS)
      expect
        .soft(atFifty.planeChanged[kindName(kind)], `plane-changed ${kindName(kind)}`)
        .toEqual(BASELINE.planeChanged[kindName(kind)]);
    expect
      .soft(atFifty.turnEndOffScreen, "a turn's end, off screen")
      .toEqual(BASELINE.turnEndOffScreen);
    expect
      .soft(atFifty.turnEndOnScreen, "a turn's end, on screen")
      .toEqual(BASELINE.turnEndOnScreen);
    expect
      .soft(atFifty.finishesNamed, "the chats a turn's end reads the finishes of")
      .toEqual(BASELINE.finishesNamed);
    expect
      .soft(
        atFifty.finishesNamedWhileOthersWait,
        "the chats read while some wait mid-turn and others end",
      )
      .toEqual(BASELINE.finishesNamedWhileOthersWait);
    expect.soft(atFifty.paneMount, "a pane mounted").toEqual(BASELINE.paneMount);
    expect.soft(atFifty.chatStart, "a chat started").toEqual(BASELINE.chatStart);
  }, 300_000);

  it("holds and asks no more with more chats", async () => {
    const atTen = await asksFor(10);
    cleanup();
    clearMocks();
    const atFifty = await asksFor(50);
    // What the window holds, and what each moment asks, is the same at 50 chats as at 10: before
    // W1 (#7909), the project view held one listener more of two events for each chat more. The
    // listens of each load apart: a module's own listener (`quiet-changed`), made once as it is
    // first loaded, is asked for as the first window loads and held for the page's life.
    expect({ ...atFifty, listensOnLoad: {} }).toEqual({ ...atTen, listensOnLoad: {} });
  }, 600_000);
});
