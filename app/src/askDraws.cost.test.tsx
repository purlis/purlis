// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, rootOf, settled } from "./projectSwitch.testkit";
import { SETTLE_MS as ASKS_SETTLE_MS } from "./asks";
import type { Moved, Shown } from "./bindings";
import { CHAT_EVENTS } from "./chatEvents";
import { keepTheirOrder } from "./commandOrder";
import { ASKS_CHANGED } from "./permissionAsks";
import { followTheLanes } from "./reads";
import { countReactsCommits, drawnIn, renderedBy, renderedIn } from "./reactCommits.testkit";

// As `main.tsx` wires them: the lanes, then the store's following of them (`reads.ts`).
keepTheirOrder();
followTheLanes();

/**
 * **What the window draws when something comes to wait on the person** (#11108): a new ask, an
 * ask answered, a task that failed and a chat that reads Stuck?.
 *
 * `windowDraws.cost.test.tsx` counts a tab, a settings change and a chat's plain move, and a
 * plain move draws none of the window's main parts. These come as the person types, so they are
 * counted the same way: each part by its name, never a total, at a fixed load of one project
 * over two workspaces, the same at 10 chats and at 50. Counts, never times (ADR 0086).
 *
 * **An ask is counted twice over**: as the list of asks alone moving (a host a sandbox refused,
 * which the board's queue does not hold), and as a permission prompt, which also puts its chat
 * in the queue and on its hook's own list.
 *
 * **These limits may only fall**: lower the table in the pull request that lowers a count.
 */

countReactsCommits();

vi.mock("./SessionPane", async () => ({
  SessionPane: (await import("./countedPane.testkit")).CountedPane,
}));

// No beat runs, and none has passed: one landing inside a measured moment draws what it reads.
vi.mock("./whileShown", async (actual) => ({
  ...(await actual<typeof import("./whileShown")>()),
  everyWhileShown: () => () => {},
  aBeatSince: () => false,
}));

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

type Draws = {
  App: number;
  PlaneView: number;
  ChatsSection: number;
  Asks: number;
  Updates: number;
  Notices: number;
};

/** How many times each part was drawn since the counts were cleared. */
const draws = (): Draws => ({
  App: renderedBy.get("App") ?? 0,
  PlaneView: drawnIn("PlaneView", "PlaneView"),
  ChatsSection: drawnIn("chats", "ChatsSection"),
  Asks: drawnIn("asks", "Inbox"),
  Updates: drawnIn("updates", "Inbox"),
  Notices: drawnIn("notices", "Inbox"),
});

type Moment = "newAsk" | "answered" | "newPrompt" | "promptAnswered" | "failedTask" | "stuck";

/** What each of them draws now. */
const LIMITS: Record<Moment, Draws> = {
  newAsk: { App: 2, PlaneView: 4, ChatsSection: 4, Asks: 2, Updates: 2, Notices: 1 },
  answered: { App: 2, PlaneView: 2, ChatsSection: 2, Asks: 2, Updates: 1, Notices: 1 },
  newPrompt: { App: 3, PlaneView: 5, ChatsSection: 6, Asks: 2, Updates: 2, Notices: 1 },
  promptAnswered: { App: 3, PlaneView: 3, ChatsSection: 4, Asks: 2, Updates: 1, Notices: 1 },
  failedTask: { App: 2, PlaneView: 1, ChatsSection: 1, Asks: 1, Updates: 1, Notices: 1 },
  stuck: { App: 0, PlaneView: 1, ChatsSection: 1, Asks: 1, Updates: 1, Notices: 0 },
};

const CHAT = 2;

/** The ask chat `session` waits on, of `source`. */
const askOf = (session: number, source: "sandbox-host" | "permission"): Shown => ({
  session,
  ask: `${source}:${session}`,
  says: source === "permission" ? "Bash: npm test" : "The sandbox refused api.example.com",
  options: [{ id: "keep", label: "Keep blocked", allows: false }],
  source,
  chain: [`steward ${session}`],
  answer: { via: "hook" },
});

/** What each of the moments costs a window holding `chats` chats. */
async function drawsFor(chats: number): Promise<Record<Moment, Draws>> {
  const plane = rootOf(0);
  let asks: Shown[] = [];
  const { asked, chatMoved, say } = await aWindow(
    { projects: 1, chats, workspaces: 2 },
    { asks_waiting: () => ({ plane, asks }) },
  );
  for (const [part, times] of Object.entries(draws()))
    expect(times, `${part} at mount`).toBeGreaterThan(0);
  let sequence = 1_000;
  const move = (over: Partial<Moved>) => {
    sequence += 1;
    chatMoved({
      plane,
      session: CHAT,
      state: "running",
      needs_you: false,
      queue: [],
      sequence,
      moved_at: sequence,
      reports: [],
      refusals: [],
      ...over,
    });
  };
  /** Past the wait after which the asks are read again, so each moment owns its read. */
  const quiet = async () => {
    await act(async () => {
      await new Promise((done) => setTimeout(done, ASKS_SETTLE_MS * 4));
    });
    await settled(asked);
  };
  const measured = async (moment: () => Promise<void> | void): Promise<Draws> => {
    renderedIn.clear();
    renderedBy.clear();
    await moment();
    await quiet();
    return draws();
  };
  /** The window counts the ask while it waits, and not once it does not. */
  const counted = (there: boolean) =>
    expect(document.body.innerHTML.includes("1 thing waits on you"), "the ask counted").toBe(there);
  /** The registry's list is `now`, said with nothing else, as a refused host is. */
  const listed = async (now: Shown[]) => {
    asks = now;
    await say("chat-sandbox-blocked", { plane });
  };
  /** A permission prompt comes or goes: its chat moves, and its hook's list is said. */
  const prompted = async (now: Shown[], moved: Partial<Moved>) => {
    asks = now;
    act(() => move(moved));
    await say(ASKS_CHANGED, { plane, asks: now });
  };

  // The chat is heard of once before, so what is counted is the moment and not a first word.
  act(() => move({}));
  await quiet();

  const newAsk = await measured(() => listed([askOf(CHAT, "sandbox-host")]));
  counted(true);
  const answered = await measured(() => listed([]));
  counted(false);
  const newPrompt = await measured(() =>
    prompted([askOf(CHAT, "permission")], {
      state: "waiting",
      needs_you: true,
      queue: [CHAT],
      asking: true,
    }),
  );
  counted(true);
  const promptAnswered = await measured(() => prompted([], {}));
  counted(false);
  const failedTask = await measured(() =>
    act(() =>
      move({
        needs_you: true,
        queue: [CHAT],
        only_failures: true,
        needs: [{ kind: "task_failed", id: "d1", task: "fix the build", how: "failed", why: "" }],
      }),
    ),
  );
  act(() => move({}));
  await quiet();
  const stuck = await measured(() =>
    say(CHAT_EVENTS, {
      plane,
      events: [
        {
          kind: "noticed",
          told: {
            plane,
            session: CHAT,
            stuck: "No word for 20 minutes",
            left_work: null,
            mode: null,
            sign_in: [],
          },
        },
      ],
    }),
  );
  return { newAsk, answered, newPrompt, promptAnswered, failedTask, stuck };
}

const MOMENTS = Object.keys(LIMITS) as Moment[];

describe("what the window draws when something waits on the person", () => {
  it("draws each part as the limits say, at 10 chats", async () => {
    const now = await drawsFor(10);
    for (const moment of MOMENTS) expect.soft(now[moment], moment).toEqual(LIMITS[moment]);
  }, 300_000);

  it("draws each part no more often at 50 chats", async () => {
    const now = await drawsFor(50);
    for (const moment of MOMENTS) expect.soft(now[moment], moment).toEqual(LIMITS[moment]);
  }, 300_000);
});
