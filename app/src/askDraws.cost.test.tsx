// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, within } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, nameOf, rootOf, settled } from "./projectSwitch.testkit";
import { asksMoved, SETTLE_MS as ASKS_SETTLE_MS } from "./asks";
import type { Moved, Shown } from "./bindings";
import { CHAT_EVENTS } from "./chatEvents";
import { keepTheirOrder } from "./commandOrder";
import { ASKS_CHANGED } from "./permissionAsks";
import { followTheLanes } from "./reads";
import { stripNamed } from "./test-strips";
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
 * **An ask is counted twice over**: as the list of asks alone moving, read again with nothing
 * else said, and as a permission prompt, which also moves its chat into the board's queue and is
 * on its hook's own list. What that move costs with no ask is counted beside it (`queueMoved`):
 * the draws of `App` and `PlaneView` on a prompt are its, as the project reports its queue.
 *
 * **Each count is exact, and may only fall** (ADR 0086): lower the table in the pull request that
 * lowers one.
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

type Moment =
  | "newAsk"
  | "answered"
  | "newAskAmong20"
  | "answeredAmong20"
  | "queueMoved"
  | "queueMovedBack"
  | "newPrompt"
  | "promptAnswered"
  | "failedTask"
  | "stuck";

/** What each of them draws now. */
const LIMITS: Record<Moment, Draws> = {
  newAsk: { App: 0, PlaneView: 0, ChatsSection: 0, Asks: 1, Updates: 1, Notices: 1 },
  answered: { App: 0, PlaneView: 0, ChatsSection: 0, Asks: 2, Updates: 1, Notices: 1 },
  newAskAmong20: { App: 0, PlaneView: 0, ChatsSection: 0, Asks: 1, Updates: 1, Notices: 1 },
  answeredAmong20: { App: 0, PlaneView: 0, ChatsSection: 0, Asks: 1, Updates: 1, Notices: 1 },
  queueMoved: { App: 1, PlaneView: 0, ChatsSection: 1, Asks: 0, Updates: 0, Notices: 0 },
  queueMovedBack: { App: 1, PlaneView: 0, ChatsSection: 1, Asks: 0, Updates: 0, Notices: 0 },
  newPrompt: { App: 1, PlaneView: 0, ChatsSection: 1, Asks: 1, Updates: 1, Notices: 1 },
  promptAnswered: { App: 1, PlaneView: 0, ChatsSection: 1, Asks: 2, Updates: 1, Notices: 1 },
  failedTask: { App: 2, PlaneView: 1, ChatsSection: 1, Asks: 1, Updates: 1, Notices: 1 },
  stuck: { App: 0, PlaneView: 1, ChatsSection: 1, Asks: 1, Updates: 1, Notices: 0 },
};

const CHAT = 2;

/** The ask chat `session` waits on, of `source`. */
const askOf = (session: number, source: "sandbox-host" | "permission", nth = 0): Shown => ({
  session,
  ask: `${source}:${session}:${nth}`,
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
  /** The registry's list is `now`, read again with nothing else said: the ask alone. */
  const listed = async (now: Shown[]) => {
    asks = now;
    await act(async () => asksMoved(plane));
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
  const twenty = Array.from({ length: 20 }, (_, nth) => askOf((nth % 8) + 1, "sandbox-host", nth));
  await listed(twenty);
  await quiet();
  const newAskAmong20 = await measured(() =>
    listed([...twenty, askOf(CHAT, "sandbox-host", twenty.length)]),
  );
  expect(document.body.innerHTML).toContain("21 things wait on you");
  const answeredAmong20 = await measured(() => listed(twenty));
  await listed([]);
  await quiet();
  counted(false);
  // The chat's own move into the queue and out of it, with no ask: what a prompt costs besides.
  const queueMoved = await measured(() =>
    act(() => move({ state: "waiting", needs_you: true, queue: [CHAT] })),
  );
  const queueMovedBack = await measured(() => act(() => move({})));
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
  return {
    newAsk,
    answered,
    newAskAmong20,
    answeredAmong20,
    queueMoved,
    queueMovedBack,
    newPrompt,
    promptAnswered,
    failedTask,
    stuck,
  };
}

/** The tab of project `n` on the rail. */
const projectTab = (n: number) => {
  const tab = within(stripNamed("Projects"))
    .getAllByRole("tab")
    .find((one) => one.getAttribute("aria-label")?.startsWith(nameOf(n)));
  if (tab === undefined) throw new Error(`no tab of ${nameOf(n)}`);
  return tab;
};

/** The view's own ✋, on its Activity bar. */
const hand = () =>
  within(screen.getByRole("tablist", { name: "Attention" })).getByRole("tab", { name: /^Asks/ });

describe("what the window draws when something waits on the person", () => {
  it("draws each part as the table says, at 10 chats", async () => {
    expect(await drawsFor(10)).toEqual(LIMITS);
  }, 300_000);

  it("draws each part no more often at 50 chats", async () => {
    expect(await drawsFor(50)).toEqual(LIMITS);
  }, 300_000);

  it("draws nothing of a project behind the one in front, which is right as it comes back", async () => {
    const asks: Record<string, Shown[]> = {};
    const { asked } = await aWindow(
      { projects: 2, chats: 10, workspaces: 2 },
      {
        asks_waiting: ({ plane }) => ({ plane, asks: asks[plane as string] ?? [] }),
      },
    );
    const listed = async (n: number, now: Shown[]) => {
      renderedIn.clear();
      renderedBy.clear();
      asks[rootOf(n)] = now;
      await act(async () => {
        asksMoved(rootOf(n));
        await new Promise((done) => setTimeout(done, ASKS_SETTLE_MS * 4));
      });
      await settled(asked);
      return draws();
    };
    // Project 0 is drawn, then goes behind project 1.
    fireEvent.click(projectTab(1));
    await settled(asked);

    // An ask of the project in front, then two of the project behind. Only the view in front is
    // drawn: its lists of its own ask, and Asks and Updates again, which say what waits elsewhere.
    const once = { App: 0, PlaneView: 0, ChatsSection: 0, Asks: 1, Updates: 1, Notices: 1 };
    expect(await listed(1, [askOf(CHAT, "sandbox-host")]), "an ask in front").toEqual(once);
    expect(hand()).toHaveAccessibleName(/^Asks 1 thing waits on you/);
    const behind = [askOf(1, "sandbox-host"), askOf(3, "sandbox-host")];
    expect(await listed(0, behind), "asks behind").toEqual({ ...once, Notices: 0 });
    // What is said outside the views still tells of them.
    expect(projectTab(0).querySelector("[data-count]")).toHaveAttribute("data-count", "2");

    // Right in the very commit that brings it to the front, with nothing awaited.
    act(() => void fireEvent.click(projectTab(0)));
    expect(hand()).toHaveAccessibleName(/^Asks 2 things wait on you/);

    // And an ask that ended while its project was behind is not there as it comes back.
    fireEvent.click(projectTab(1));
    await settled(asked);
    await listed(0, []);
    act(() => void fireEvent.click(projectTab(0)));
    expect(hand().outerHTML).not.toMatch(/waits? on you/);
  }, 300_000);
});
