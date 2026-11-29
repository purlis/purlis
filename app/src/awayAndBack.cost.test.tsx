// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { appendFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, rootOf } from "./projectSwitch.testkit";
import { keepTheirOrder } from "./commandOrder";
import { shareTheReads } from "./sharedReads";
import { countReactsCommits, counts } from "./reactCommits.testkit";
import { STOPPED_MS, watchTheFrames } from "./whenDrawing";
import { AFTER_A_MOVE_MS } from "./ChatGauge";

// As `main.tsx` wires them: the lanes, then the sharing outermost, so a read asked by several
// parts at once is counted as the one ask the core is sent.
keepTheirOrder();
shareTheReads();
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
// repos later still, past what this test waits for (two dark frames, 1.4 s, then `settled`). So a
// slow runner counted some of them in one case and not the other. At zero every one lands inside
// the window measured, in both cases, as `planeViewDraws.cost.test.tsx` holds them: the
// `workspace_saving` read now counts in every case, and `alerts_everywhere` and `stale_clones`
// where they did not count at all.
vi.mock("./afterGitMoved", () => ({
  AFTER_GIT_MOVED_MS: { planeSaving: 0, workspaceSaving: 0, alerts: 0, staleClones: 0 },
}));

afterEach(() => {
  vi.useRealTimers();
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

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
  /** Those of them from the return on. */
  commitsBack: number;
};

/**
 * Mounts the window, leaves it `how`, has the core tell it `minutes` of busy chats and plane
 * changes (every chat of both projects moving each ten seconds, and one change to each project's
 * plane), then comes back to it, and answers what all of that cost.
 */
async function away(how: How, minutes: number): Promise<Away> {
  const core = await aWindow(SHAPE);
  let hidden = false;
  let dark = false;
  vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
  vi.spyOn(document, "visibilityState", "get").mockImplementation(() =>
    hidden ? "hidden" : "visible",
  );
  // The gauge reads a chat's usage as its pane opens and again `AFTER_A_MOVE_MS` later
  // (`ChatGauge.tsx`). Both reads of the opening are behind us before anything is counted.
  await act(() => new Promise((done) => setTimeout(done, AFTER_A_MOVE_MS + 100)));

  // **From the leaving on, the window's clocks are the test's** (#8063): its frames, its
  // timers and `performance.now`, which tells it it is away (`whenDrawing.ts`). On the wall
  // clock, how long a busy runner took to tell ten minutes of moves and to settle the return
  // decided which reads fell inside the count: the gauge's read `AFTER_A_MOVE_MS` after the
  // return's move, and a sandbox notice's, came in the ten minutes' count now and then and not
  // in the one minute's. Here time moves only as the test moves it, by the same steps in both
  // cases, and the tellings of the time away come with none between them. The mount stays on
  // the real clock: Testing Library's `waitFor` polls on it.
  vi.useFakeTimers({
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
  for (let tick = 0; tick < minutes * 6; tick++) {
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
  vi.useRealTimers();

  const invokes: Record<string, number> = {};
  for (const one of core.asked.slice(from)) invokes[one.cmd] = (invokes[one.cmd] ?? 0) + 1;
  return {
    invoked: core.asked.length - from,
    invokes,
    commits: counts.commits,
    commitsBack: counts.commits - commitsAway,
  };
}

/**
 * Read on a timer while the window is hidden, by design: the asks are what the Dock badge counts
 * (`dockBadge.ts`), which is what the person sees while the window is away. One read once a
 * burst of moves settles (`asks.ts`), on a timer the engine slows while the window is hidden:
 * time, not tellings, so it is left out of what is compared.
 */
const READ_WHILE_HIDDEN = ["asks_waiting"];

const besides = (invokes: Record<string, number>) =>
  Object.fromEntries(Object.entries(invokes).filter(([cmd]) => !READ_WHILE_HIDDEN.includes(cmd)));

describe("a window come back to after time away", () => {
  for (const how of ["hidden", "dark, no frames", "dark, slow frames"] as const)
    it(`reads and draws no more for ten minutes away than for one, ${how}`, async () => {
      const minute = await away(how, 1);
      cleanup();
      clearMocks();
      vi.restoreAllMocks();
      const tenMinutes = await away(how, 10);
      if (process.env.AWAY_OUT)
        appendFileSync(process.env.AWAY_OUT, `${JSON.stringify({ how, minute, tenMinutes })}\n`);
      // Each project's plane is read again once, as the window comes back, however much changed.
      const once = besides(minute.invokes);
      const more = Object.entries(besides(tenMinutes.invokes)).filter(
        ([cmd, times]) => times > (once[cmd] ?? 0),
      );
      expect(more, "asked more often after ten minutes away than after one").toEqual([]);
      // And drawn no more often as it comes back, but for what the asks' answers draw
      // (`READ_WHILE_HIDDEN`).
      const asksMore = READ_WHILE_HIDDEN.reduce(
        (more, cmd) => more + (tenMinutes.invokes[cmd] ?? 0) - (minute.invokes[cmd] ?? 0),
        0,
      );
      expect(tenMinutes.commitsBack).toBeLessThanOrEqual(
        minute.commitsBack + Math.max(asksMore, 0),
      );
      // Nor drawn for each telling while away: ten times the tellings, and what is drawn then is
      // on the clock alone (the chats' store tells its readers at most every 250 ms with no
      // frame, `heldStore.ts`), which stands still while the tellings come.
      expect(tenMinutes.commits).toBeLessThanOrEqual(minute.commits);
    }, 300_000);
});
