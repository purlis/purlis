// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { appendFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, rootOf, settled } from "./projectSwitch.testkit";
import { keepTheirOrder } from "./commandOrder";
import { followTheLanes, forgetTheReads } from "./reads";
import { countReactsCommits, counts } from "./reactCommits.testkit";
import { STOPPED_MS, watchTheFrames } from "./whenDrawing";
import { AFTER_A_MOVE_MS } from "./ChatGauge";
import { AWAY_AFTER_MS } from "./awayCounts";
import { tellAll } from "./heldStore";
import { remindAfter } from "./handBounce";

// As `main.tsx` wires them: the lanes, then the store's following of them (`reads.ts`).
keepTheirOrder();
followTheLanes();
countReactsCommits();

vi.mock("./SessionPane", async () => ({
  SessionPane: (await import("./countedPane.testkit")).CountedPane,
}));

// A read on a wall-clock beat (`everyWhileShown`: the saving rows every 10 s, the alerts), and a
// beat's catch-up as a project comes back (`aBeatSince`), is time and not a telling: paused while
// the window is hidden already (`whileShown.ts`), and here a slow runner's ten minutes away take
// more than a beat where one minute does not. Held still, as `projectSwitch.cost.test.tsx` holds
// them.
vi.mock("./whileShown", async (actual) => ({
  ...(await actual<typeof import("./whileShown")>()),
  everyWhileShown: () => () => {},
  aBeatSince: () => false,
}));

// The reads that follow a move of the git standing start apart on the wall clock
// (`afterGitMoved.ts`): on return the owed one waits 1.5 s, and then the alerts and the stale
// repos later still. On the wall clock a slow runner counted some of them in one case and not the
// other. At zero every one lands inside the window measured, in both cases, as
// `planeViewDraws.cost.test.tsx` holds them: the `workspace_saving` read now counts in every
// case, and `alerts_everywhere` and `stale_clones` where they did not count at all.
vi.mock("./afterGitMoved", () => ({
  AFTER_GIT_MOVED_MS: { planeSaving: 0, workspaceSaving: 0, alerts: 0, staleClones: 0 },
}));

/**
 * **One case's window gone, and its clocks with it.** The chats' store keeps its timer in the
 * module (`heldStore.ts`): one still set on the fake clock as it is dropped never runs, and the
 * store told nobody again, so the next case's moves drew nothing. Told now, it holds none.
 *
 * **And the store of the core's reads forgotten** (`reads.ts`), as `test-setup.ts` forgets it
 * after each test: the one-minute case and the ten-minute case are one test, and two windows. A
 * key its last reader let go of is dropped on a timer (`gcTime: 0`), which on the fake clock never
 * ran, so the ten-minute window was handed the one-minute window's `sandboxState`: following its
 * project's settings through the first window's listeners, gone with it, and answered at a fake
 * `Date` a minute past the second window's mount, so fresh to it. Its notices then asked nothing
 * as they mounted, drew nothing (no answer since they mounted, `useRead`), and drew all at once at
 * the return, a commit the one-minute case did not have; and the settings changed while away
 * asked it once, not twice. Forgotten, each case's window is a new one, as the app's is.
 */
function gone(): void {
  cleanup();
  tellAll();
  forgetTheReads();
  vi.useRealTimers();
  clearMocks();
  vi.restoreAllMocks();
}

afterEach(gone);

/**
 * **A window come back to after time away owes no more work for the time it was away** (H11, the
 * black window after ~30 min away).
 *
 * Away is a hidden window, and also one that stays `visible` while the display sleeps or the
 * screen is locked: the engine then draws its frames slowly (one each 0.6 to 0.9 s in our own
 * stall log of 2026-11-13) or not at all (one gap of 76.8 s), and may hold the page's tasks back,
 * while the core goes on telling it what its chats and its plane did. Whatever the window does
 * for each telling meanwhile is work it may do all at once as it comes back, before its first
 * frame. So what it does for the time away is held to counts that do not grow with that time: ten
 * minutes away cost what one minute away costs.
 *
 * **Time passes while away, ten seconds between tellings, on the test's clock** (#8063). With the
 * clock held still, nothing on a timer ran while away, and a cost that grows with the time away
 * hid: the chats' store tells its readers on a 250 ms timer when no frame comes (`heldStore.ts`),
 * each telling moved the open pane's gauge, and the gauge read its chat's record at the move and
 * again 2 s later (`ChatGauge.tsx`), for a window nobody saw: ten minutes away read it 120 times,
 * against 12 for one. On a slow runner the wall clock let some of those timers run inside the
 * count and not others, which was the flake. The gauge's reads now wait for the window to be
 * drawn (`whenDrawing.ts`), and so do the asks' while the window is visible and dark.
 *
 * **What may still grow with the time away, by design, and how far:**
 * - **A commit a telling**: the chats' store tells its readers at most every 250 ms without a
 *   frame, so a window that draws none still has its Dock count current (`heldStore.ts`).
 * - **A hidden window's asks, a read a project a burst** (`READ_WHILE_HIDDEN`): the Dock badge
 *   counts them (`dockBadge.ts`, #5999), and stays in sight while the window is hidden. A window
 *   that is `visible` and dark owes them, since then the Dock is not seen either.
 * - **The ✋'s reminders** (`handBounce.ts`): an ask of the fixture's waits, and the ✋ is due to
 *   remind of it on its backoff, 5 minutes after it came, then 10 more. Each is a commit while
 *   away, a handful in an hour, however many tellings came.
 * - **The summary of a time away** (`ONCE_PAST_AWAY`): a hidden window away for
 *   `AWAY_AFTER_MS` or more is shown what happened meanwhile, and asks where its chats run once
 *   a project as it comes back (`AwaySummary.tsx`). Ten minutes are past that, one is not.
 *
 * Held by counts, which are the same on every machine (ADR 0086). `AWAY_OUT=<file>` writes what
 * each case cost as a line of JSON.
 */

const SHAPE = { projects: 2, chats: 20, workspaces: 4 };

/** What the core's watcher says moved, in turn, every ten seconds of the time away. */
const ANSWERS = ["sidebar", "instructions", "git", "settings"];

/** How far apart the engine draws frames while the display is asleep, as our stall log saw. */
const DARK_FRAME_MS = 700;

/** A few frames of a window drawn as it should be. */
const FRAMES_MS = 100;

/** How far apart the tellings come while away. */
const TICK_MS = 10_000;

/** Ticks of the time away in a minute. */
const TICKS_A_MINUTE = 60_000 / TICK_MS;

/** How many reminders the ✋ is due to give in `minutes` from an ask, at the default pace. */
function reminders(minutes: number): number {
  let due = 0;
  for (let at = remindAfter(0); at <= minutes * 60_000; at += remindAfter(due)) due += 1;
  return due;
}

/**
 * How the window is away: hidden (minimised, another desktop), or still `visible` with the
 * display asleep or the screen locked, its frames held back altogether or drawn slowly.
 */
type How = "hidden" | "dark, no frames" | "dark, slow frames";

type Away = {
  /** Commands sent to the core from the leaving until everything the return started has
   *  settled. */
  invoked: number;
  invokes: Record<string, number>;
  /** React commits over the same time. */
  commits: number;
  /** Those of them while away, before the return. */
  commitsAway: number;
  /** Those of them from the return on. */
  commitsBack: number;
};

/**
 * Mounts the window, leaves it `how`, has the core tell it `minutes` of busy chats and plane
 * changes (every chat of both projects moving each ten seconds, and one change to each project's
 * plane), then comes back to it, and answers what all of that cost.
 */
async function away(how: How, minutes: number): Promise<Away> {
  // **The window's clocks are the test's from the mount on** (#8063): its frames, its timers,
  // `performance.now`, which tells it it is away (`whenDrawing.ts`), and `Date`, which the
  // summary of a time away measures it by. Through the mount they also move with the wall clock,
  // since Testing Library's `waitFor` polls on it; from the leaving on they move only as the test
  // moves them, by the same steps in both cases, so a slow runner counts what a quick one does.
  // The timers a mount starts on its own (the ✋'s 5 min reminder; a project's 15 s "still
  // loading", until the project says it is back) are on this clock too: each runs out where the test moves the clock past it, in
  // every run alike, and never because a runner was slow.
  vi.useFakeTimers({
    shouldAdvanceTime: true,
    toFake: [
      "setTimeout",
      "clearTimeout",
      "setInterval",
      "clearInterval",
      "requestAnimationFrame",
      "cancelAnimationFrame",
      "performance",
      "Date",
    ],
  });
  const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
  const core = await aWindow(SHAPE);
  let hidden = false;
  let dark = false;
  vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
  vi.spyOn(document, "visibilityState", "get").mockImplementation(() =>
    hidden ? "hidden" : "visible",
  );
  // The gauge reads a chat's usage as its pane opens and again `AFTER_A_MOVE_MS` later
  // (`ChatGauge.tsx`). Both reads of the opening are behind us before anything is counted.
  await wait(AFTER_A_MOVE_MS + 100);
  // And what the mount started besides, which a cold first mount still has to answer.
  await settled(core.asked);
  vi.setTimerTickMode("manual");

  // Away, the window draws no frames, or draws them slowly: what asked for one waits.
  const frame = window.requestAnimationFrame.bind(window);
  const cancelFrame = window.cancelAnimationFrame.bind(window);
  const waiting: FrameRequestCallback[] = [];
  /** The slow frames asked for, each a timer, so one called off is a timer cleared. */
  const slow = new Set<number>();
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((then) => {
    if (!hidden && !dark) return frame(then);
    if (how === "dark, slow frames") {
      const id = setTimeout(() => then(performance.now()), DARK_FRAME_MS) as unknown as number;
      slow.add(id);
      return id;
    }
    waiting.push(then);
    return 0;
  });
  vi.spyOn(window, "cancelAnimationFrame").mockImplementation((id) =>
    slow.delete(id) ? clearTimeout(id) : cancelFrame(id),
  );

  // As the window watches its frames (`main.tsx`), through the engine's frames above.
  const stopWatching = watchTheFrames();
  await wait(FRAMES_MS);

  Object.assign(counts, { rendered: 0, mounted: 0, unmounted: 0, commits: 0 });
  const from = core.asked.length;
  act(() => {
    if (how === "hidden") {
      hidden = true;
      document.dispatchEvent(new Event("visibilitychange"));
    } else dark = true;
  });
  // Time away is minutes, and the window can tell it is away within a second of it: the
  // first slow frame, or none for `STOPPED_MS` (`whenDrawing.ts`). What it is told comes after.
  await wait(STOPPED_MS + DARK_FRAME_MS);

  let sequence = 10_000;
  for (let tick = 0; tick < minutes * TICKS_A_MINUTE; tick++) {
    act(() => {
      for (let project = 0; project < SHAPE.projects; project++)
        for (let session = 1; session <= SHAPE.chats; session++)
          core.chatMoved({
            plane: rootOf(project),
            session,
            state: "working",
            needs_you: false,
            queue: [],
            sequence: (sequence += 1),
            moved_at: sequence,
            reports: [],
            refusals: [],
          });
    });
    for (let project = 0; project < SHAPE.projects; project++)
      await core.planeChanged(rootOf(project), ANSWERS[tick % ANSWERS.length]);
    await wait(TICK_MS);
  }

  const commitsAway = counts.commits;
  act(() => {
    hidden = dark = false;
    if (how === "hidden") document.dispatchEvent(new Event("visibilitychange"));
    for (const then of waiting.splice(0)) frame(then);
  });
  // A slow frame asked for before the return still comes that late, and everything the return
  // starts on a timer comes inside the count, the gauge's second read the latest.
  await wait(DARK_FRAME_MS * 2 + AFTER_A_MOVE_MS * 2);
  // Then until a few frames go by that ask and draw nothing.
  for (let seen = "", rounds = 0; seen !== `${core.asked.length}:${counts.commits}`; rounds++) {
    if (rounds > 200) throw new Error(`the window never settled: ${core.asked.at(-1)?.cmd}`);
    seen = `${core.asked.length}:${counts.commits}`;
    await wait(FRAMES_MS);
  }
  stopWatching();

  const invokes: Record<string, number> = {};
  for (const one of core.asked.slice(from)) invokes[one.cmd] = (invokes[one.cmd] ?? 0) + 1;
  return {
    invoked: core.asked.length - from,
    invokes,
    commits: counts.commits,
    commitsAway,
    commitsBack: counts.commits - commitsAway,
  };
}

/**
 * **Read while the window is hidden, by design**: the asks are what the Dock badge counts
 * (`dockBadge.ts`, #5999), which is in sight while the window is hidden. One read a project once a
 * burst of moves settles (`asks.ts`), so at most one a project for each telling of the time away,
 * at least one a telling, and none more while the window is `visible` and dark.
 */
const READ_WHILE_HIDDEN = "asks_waiting";

/**
 * **Read once a project as a hidden window comes back from `AWAY_AFTER_MS` or more away**: where
 * the chats its summary of the time away counts run (`AwaySummary.tsx`).
 */
const ONCE_PAST_AWAY = "runners_away";

describe("a window come back to after time away", () => {
  it("is away past the time-away summary's threshold for ten minutes, and short of it for one", () => {
    expect(10 * 60_000).toBeGreaterThanOrEqual(AWAY_AFTER_MS);
    expect(60_000).toBeLessThan(AWAY_AFTER_MS);
  });

  for (const how of ["hidden", "dark, no frames", "dark, slow frames"] as const)
    it(`reads and draws no more for ten minutes away than for one, ${how}`, async () => {
      const minute = await away(how, 1);
      gone();
      const tenMinutes = await away(how, 10);
      if (process.env.AWAY_OUT)
        appendFileSync(process.env.AWAY_OUT, `${JSON.stringify({ how, minute, tenMinutes })}\n`);
      /** The tellings ten minutes away has that one minute away has not. */
      const moreTicks = 9 * TICKS_A_MINUTE;
      const asks = (one: Away) => one.invokes[READ_WHILE_HIDDEN] ?? 0;
      const summaryReads = tenMinutes.invokes[ONCE_PAST_AWAY] ?? 0;
      const besides = (invokes: Record<string, number>) =>
        Object.fromEntries(
          Object.entries(invokes).filter(
            ([cmd]) => how !== "hidden" || (cmd !== READ_WHILE_HIDDEN && cmd !== ONCE_PAST_AWAY),
          ),
        );
      // Each project's plane is read again once, as the window comes back, however much changed.
      const once = besides(minute.invokes);
      const more = Object.entries(besides(tenMinutes.invokes)).filter(
        ([cmd, times]) => times > (once[cmd] ?? 0),
      );
      expect(more, "asked more often after ten minutes away than after one").toEqual([]);
      if (how === "hidden") {
        // A hidden window's asks: no more than a read a project a telling, and still read while
        // hidden, at least once a telling, since the Dock badge is in sight.
        const moreAsks = asks(tenMinutes) - asks(minute);
        expect(moreAsks).toBeLessThanOrEqual(SHAPE.projects * moreTicks);
        expect(moreAsks, "a hidden window stopped reading its asks").toBeGreaterThanOrEqual(
          moreTicks,
        );
        expect(minute.invokes[ONCE_PAST_AWAY] ?? 0).toBe(0);
        expect(summaryReads).toBeLessThanOrEqual(SHAPE.projects);
      }
      // Drawn no more often as it comes back, but for the summary of a time away, a commit for
      // the runners it asks of.
      expect(tenMinutes.commitsBack).toBeLessThanOrEqual(
        minute.commitsBack + (how === "hidden" ? summaryReads : 0),
      );
      // And while away, drawn at most once a telling, and for each of the ✋'s reminders due: the
      // chats' store tells its readers at most every 250 ms with no frame (`heldStore.ts`), which
      // ten seconds between tellings let run once each, and nothing told then draws more.
      expect(tenMinutes.commitsAway).toBeLessThanOrEqual(
        minute.commitsAway + moreTicks + reminders(10) - reminders(1),
      );
    }, 300_000);
});
