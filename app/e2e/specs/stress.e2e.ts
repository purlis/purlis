// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { appendFileSync, readFileSync } from "node:fs";
import process from "node:process";
import { $, $$, browser, expect } from "@wdio/globals";
import { LAUNCHDS_LIMIT, READY, THE_APPS_STARTING_LIMIT, built } from "../harness.js";
import { memoryLeftReport } from "../memoryLeft.js";
import { endEveryChat, pressAndStart } from "../opening.js";
import { goToWorkspaceAt, workspacesListed } from "../titleBarWorkspaces.js";
import {
  type Sample,
  type WebAndHarnessMemory,
  appProcesses,
  harnessesRunning,
  logLine,
  runnerNow,
  sample,
  webAndHarnessMemory,
} from "../processes.js";

/**
 * Fifty tabs as fast as they open, every one closed, and again: the load the app exists for,
 * done harder than a person does it, on every scenario run (charter-app#16).
 *
 * The app died once while a scenario was opening its fiftieth tab, and has not since on the
 * machine it died on. CI runs on quiet machines, so this gives that death its chances where it
 * will be recorded: three rounds of fifty with no pause between tabs, the app's memory and
 * thread count written to `logs/stress.jsonl` at every step, with the web content process's and
 * the harnesses' memory beside them (SC-1), and — if the app does die — the
 * evidence `wdio.conf.ts` writes down for every failed test.
 *
 * It also holds the app to what closing a tab is for. Closing ends the session's program and
 * every thread the session ran, so fifty tabs closed leave the app no bigger in threads than
 * fifty tabs closed did the first time.
 */

const ROUNDS = 3;
const TABS = 50;

/**
 * The chats one device keeps open (ADR 0082 §3), all at once and every one of them hot: there
 * is no hibernation yet (SC-4), so this is harder than the target asks. A stress run starts
 * the app under launchd's open-file limit (`launchedUnderLaunchdsLimit`), and 200 chats hold
 * more descriptors than that, so they open only if the app raised its limit (SC-15).
 */
const OPEN_TARGET = 200;

/**
 * How long the whole spec may take — declared on the SUITE, and that is not a style choice.
 *
 * WebdriverIO does not leave the deadline to mocha. `executeAsync` in `@wdio/utils` reads
 * `this._runnable._timeout` ONCE, before the test body starts, and races the body against a
 * timer of its own that rejects with a bare `Error: Timeout`. A `this.timeout()` call in the
 * first line of the body moves mocha's runnable and arrives too late for that race, so the
 * spec ran under `mochaOpts.timeout` — 180 s — while its own first line asked for 900.
 *
 * Measured on `main` on 2026-09-20, the whole body end to end: macOS 170 s in the one run of
 * six that passed and Linux 128 s in the same run. The five macOS runs that did not finish
 * would have taken 176, 181, 200, 212 and 218 s — extrapolations, each at its own run's
 * measured round cost, because the timeout cut the trace short. The 180 s budget sat inside
 * that spread, so it decided the result and the app never did.
 *
 * The first run of this spec with the budget where WebdriverIO reads it settles it: 225 s on
 * macOS, past the old budget, with the app healthy throughout — 219/217/217 threads with
 * fifty open and 14/13/14 once they were closed, one process, 194–213 MB. Under the old
 * spelling that run is a sixth red X and nothing to show for it.
 *
 * 900 s is the backstop of last resort, not a limit anything is expected to approach: it is
 * four times the slowest macOS run measured, and every wait inside the body has a deadline
 * and a message of its own that fires long before it. `ROUND_BUDGET` bounds the one loop
 * that had none.
 *
 * Raised from 15 to 30 minutes on 2026-11-07 (#5586): by then the two hundred took 680 s to
 * open on a macOS runner and 330 s to close on Ubuntu, so the 15 minutes no longer held the
 * whole test, and a run that {@link holdsTheTimeBudgets | reports its time budgets} has to
 * reach its end to say anything. Raised again to 60 minutes the same day: on a macOS runner the
 * two hundred then took 1,353 s to open, and their close was cut off by the 30 (#5615).
 *
 * `budget.test.ts` keeps this on the suite, because the mistake is invisible from the spec.
 */
const BUDGET = 60 * 60_000;

/**
 * How long one round of fifty may take. The slowest round measured on a macOS runner on
 * 2026-09-20 was 74 s (run 35533226573, round 2); this is over three times that. It exists
 * so that fifty opens that stop making progress are reported as the tab they stopped on
 * rather than as `Error: Timeout` with nothing after it.
 */
const ROUND_BUDGET = 4 * 60_000;

/**
 * How long opening the two hundred may take. Each test runs under the suite's `BUDGET`, and the
 * close that follows needs room too (100 s on a macOS runner on 2026-10-01), so this is under
 * it with minutes to spare: a guard past the budget would never fire, and the test would end
 * as a bare `Error: Timeout` again. The opens took 184 s on macOS and 137 s on Ubuntu, so this
 * is over three times the slower one.
 */
const OPEN_TARGET_BUDGET = 10 * 60_000;

/**
 * How long the opens may go on before the test gives up on them and says how far they got.
 * **Not a leak, a cost that grows with the chats open** (run 49438994298, macOS, 2026-12-15):
 * ten tabs took about 65 s with none or ten open, 150 s for ten at 100 open and 400 s for ten
 * at 190, while threads, descriptors and sessions all fell back to their first values once the
 * chats were ended. The two hundred needed over an hour to open, so the suite's {@link BUDGET}
 * cut the test off before it reached its close, and the file's guard then counted 191 chats
 * "left running". Giving up here, with the chats still open, lets the `after` below end
 * them, so the run says "the opens stopped at N" and leaves nothing behind.
 */
const OPEN_GIVE_UP = 30 * 60_000;

/**
 * How long the picker may take to offer Start while the two hundred open. Its rows' details are
 * read before it offers a button (#4736), and on a macOS runner on 2026-11-07 that took past
 * the twenty seconds every other spec gives it once 190 chats were open (#5586, #5615). The time
 * the opens take is `OPEN_TARGET_BUDGET`'s to judge; this only keeps one slow look from ending
 * the run before it is measured.
 */
const PICKER_WITHIN = 2 * 60_000;

/**
 * **Whether a time budget missed fails the test, or is reported and the test goes on** (#5586).
 * `STRESS_BUDGETS=report`, which the `stress` workflow sets: this spec is evidence only (V70),
 * and a runner's speed decided its result on every `main` run, which taught everyone to ignore
 * its red X. Reported, each missed budget is a line in `logs/stress-budgets-missed.jsonl`, which
 * the workflow puts in its summary and as a warning. Everything else this spec checks still
 * fails it: every chat opening and running, the open-file limit raised, one app throughout,
 * nothing leaked once they close. As `CHARTER_MEASURE_BUDGETS=report` does for search at scale.
 * The opens it reported first, four times dearer than on 2026-10-01, are #5615.
 */
const holdsTheTimeBudgets = process.env.STRESS_BUDGETS !== "report";

/** A time budget missed: thrown, or written down and passed over (see {@link holdsTheTimeBudgets}). */
function budgetMissed(said: string): void {
  if (holdsTheTimeBudgets) throw new Error(said);
  logLine("stress-budgets-missed.jsonl", { said });
  console.warn(`stress: a time budget missed, reported (STRESS_BUDGETS=report): ${said}`);
}

/** How often the round writes down how far it has got, in tabs. */
const PROGRESS_EVERY = 10;

/**
 * Threads the app may gain between the first round's close and the last's with nothing
 * leaking: its runtime's pools grow as they are used. A session runs at least three threads
 * of its own, so one leaked per tab is 150 across a round — far past this.
 */
const THREAD_SLACK = 40;

const app = built(process.platform === "win32" ? "purlis-app.exe" : "purlis-app");

/** The app's window and its session host, by pid. */
interface TheApp {
  pid: number;
  host: number | null;
}

/**
 * The app under test: its window, which is one process for the whole run, and the session host
 * the window started, `null` when it runs none. The host is the window's own binary started
 * again (#2085), so it is told apart by its argument, not counted as a second app (#2384).
 */
function theApp(): TheApp {
  const { windows, sessionHosts } = appProcesses(app);
  if (windows.length !== 1) {
    throw new Error(`expected one app process, found ${windows.length}: ${windows.join(", ")}`);
  }
  if (sessionHosts.length > 1) {
    throw new Error(
      `expected at most one session host, found ${sessionHosts.length}: ${sessionHosts.join(", ")}`,
    );
  }
  return { pid: windows[0], host: sessionHosts[0] ?? null };
}

/**
 * The process the chats run in: the session host when the window runs one, the window when it
 * does not. Its descriptors and threads are what 200 chats and a leak per tab show in (SC-15).
 */
function runsTheChats(seen: Looked): Sample {
  return seen.host ?? seen;
}

/** The chats' panes drawn on the strip in front. */
async function chatPanes(): Promise<WebdriverIO.Element[]> {
  return [...(await $$('[data-testid="pane"]').getElements())];
}

/** Focuses a workspace by its name, from the title bar's ⌄ (#2916): whether it was listed. */
async function focusWorkspace(name: string): Promise<boolean> {
  const at = (await workspacesListed()).findIndex((one) => one.name === name);
  if (at < 0) return false;
  await goToWorkspaceAt(at);
  return true;
}

/** The show-more button on the chat strip, when the strip is hiding anything. */
async function hiddenTabs(): Promise<number> {
  const more = await $('.bar button[aria-label^="Show "]');
  if (!(await more.isExisting())) return 0;
  const said = await more.getAttribute("aria-label");
  return Number(/^Show (\d+) tabs? /.exec(said ?? "")?.[1] ?? 0);
}

/**
 * Ends every chat, and waits for every session's program to be gone.
 *
 * **Every workspace's**, not the focused one's. The chat strip shows one workspace's chats
 * (ADR 0036), and one app process serves the whole run — so a chat another spec left in
 * another workspace is a live harness this spec would otherwise count as a leak.
 *
 * **By each chat's End…** (#4753), the one row that ends a chat: a tab's close ends nothing
 * (#4756). The palette lists an End… for every chat, drawn on the strip or behind its show-more
 * or in no pane at all, so reachability no longer rests on the strip. What would catch it going
 * wrong is the pair of assertions below — no chat's pane AND nothing hidden — and then the wait
 * for `harnessesRunning() === 0` underneath.
 */
async function closeEveryTab(most = TABS): Promise<void> {
  const names = (await workspacesListed()).map((one) => one.name);
  for (const name of names.length > 0 ? names : [""]) {
    if (name !== "" && !(await focusWorkspace(name))) continue;
    // Bounded, so an End that never takes shows up as a failure and not as a hang.
    await endEveryChat(4 * most);
    expect(await chatPanes()).toHaveLength(0);
    // **And nothing left behind the button**, which is the assertion the collapse added. An
    // empty strip with forty chats still hidden would otherwise read as "all ended" here and
    // only fail sixty seconds later, as a leak, with no sign of what leaked.
    expect(await hiddenTabs()).toBe(0);
  }
  // On a known workspace, so the fifty this spec is about all land on one strip — a real one,
  // not the plane root first on the strip (SI-1): the app process is shared with the specs
  // after this one, and they expect a workspace's panels in front.
  const workspace = names.find((name) => name !== "Plane root");
  if (workspace !== undefined) await focusWorkspace(workspace);
  await browser.waitUntil(async () => harnessesRunning() === 0, {
    timeout: 60_000,
    interval: 250,
    timeoutMsg: `every chat ended, and ${harnessesRunning()} sessions were still running`,
  });
}

/**
 * A look at the app, written down; the test fails here if the app is gone. Printed as well as
 * kept, because CI keeps `logs/` only for a run that failed, and the numbers are wanted from
 * the runs that did not.
 */
/** A look at the window, and at its session host when it runs one. */
type Looked = Sample & { host: Sample | null; web: WebAndHarnessMemory };

/** The memory left after each round, on the run's page (#10589): `memoryLeft.ts`. */
const memoryLeft = memoryLeftReport(process.platform);
function reportMemoryLeft(after: string, looked: Looked): void {
  const said = memoryLeft(after, looked.web);
  console.log(said);
  const summary = process.env.GITHUB_STEP_SUMMARY;
  if (summary) appendFileSync(summary, said);
}

function look({ pid, host }: TheApp, round: number, step: string, began: number): Looked {
  const theWindow = sample(pid);
  if (theWindow === null) {
    throw new Error(`the app (pid ${pid}) is gone: round ${round}, ${step}`);
  }
  const hostSeen = host === null ? null : sample(host);
  if (host !== null && hostSeen === null) {
    throw new Error(`the app's session host (pid ${host}) is gone: round ${round}, ${step}`);
  }
  const web = webAndHarnessMemory(pid);
  const record = {
    round,
    step,
    seconds: (Date.now() - began) / 1000,
    harnesses: harnessesRunning(),
    ...theWindow,
    host: hostSeen,
    // The web content process and the harnesses (SC-1): see `WebAndHarnessMemory` for the
    // ADR 0086 row each field feeds.
    ...web,
    // The machine's free memory and swap: a runner that dies uploads no `logs/`, so the line
    // printed below is what says whether it was running out (#10589).
    runner: runnerNow(),
  };
  logLine("stress.jsonl", record);
  console.log(`charter-stress ${JSON.stringify(record)}`);
  return { ...theWindow, host: hostSeen, web };
}

/**
 * Waits for the app's thread count to stop falling. A closed session's threads end once its
 * program is reaped, which waits out the program's grace to leave on its own; the runtime's
 * idle pool threads go only after about ten seconds. Counting before either would read a
 * burst still draining as a leak.
 */
async function settle({ pid, host }: TheApp): Promise<void> {
  const threads = () =>
    (sample(pid)?.threads ?? 0) + (host === null ? 0 : (sample(host)?.threads ?? 0));
  let last = threads();
  let steady = 0;
  const giveUp = Date.now() + 30_000;
  while (steady < 3 && Date.now() < giveUp) {
    await browser.pause(2_000);
    const now = threads();
    steady = now >= last ? steady + 1 : 0;
    last = now;
  }
}

/** The pane in front answers what is typed into it. See `panes.e2e.ts` for why the text goes
 *  to the terminal's own input rather than to the window. */
async function answers(said: string): Promise<void> {
  const pane = await $('[data-testid="pane"]');
  const showing = async () => (await pane.$(".xterm-rows").getText()).replace(/\s+/g, " ");
  await browser.waitUntil(async () => (await showing()).includes(READY), {
    timeout: 30_000,
    interval: 250,
    timeoutMsg: "the pane in front never showed its session was ready",
  });
  await pane.click();
  await pane.$(".xterm-helper-textarea").addValue(`${said}\n`);
  await browser.waitUntil(async () => (await showing()).includes(`you said: ${said}`), {
    timeout: 30_000,
    interval: 250,
    timeoutMsg: `the pane in front never answered ${JSON.stringify(said)}`,
  });
}

describe("fifty tabs over and over, then two hundred at once", function () {
  // Three rounds of fifty, and then two hundred, are minutes each, not the seconds a scenario
  // usually takes. On the suite rather than in a test body: see BUDGET. It is each test's.
  this.timeout(BUDGET);

  // Whatever a test left open, ended through the window whether the test passed, failed or was
  // cut off by its timeout: the file's guard counts a chat a failed test never reached its
  // close for as a leak, which on 2026-12-15 made a slow open read as "left 191 chats running".
  after(async () => {
    await closeEveryTab(OPEN_TARGET);
  });

  it("opens fifty tabs with no pause, closes them all, three times, alive and usable throughout", async () => {
    // First, so the window is up and the session host it starts beside itself is running when
    // both are recorded: this spec is the first thing the app does (#5615).
    await closeEveryTab();
    const started = theApp();
    const began = Date.now();
    reportMemoryLeft("nothing open", look(started, 0, "nothing open", began));

    const afterClosing: Looked[] = [];
    for (let round = 1; round <= ROUNDS; round++) {
      const roundBegan = Date.now();
      // Said once a round: a reported budget lets the round go on past it.
      let roundMissed = false;
      // No pause: the next tab is asked for as soon as the last one's picker has gone. Every
      // tenth tab is written down, because a round that runs out of time has to say how far
      // it got: the five timeouts of 2026-09-20 all landed inside this loop, and the trace
      // they left stopped at the previous round's "all closed" — 50 tabs earlier.
      for (let opened = 0; opened < TABS; opened++) {
        await pressAndStart("New tab");
        if ((opened + 1) % PROGRESS_EVERY === 0) {
          look(started, round, `${opened + 1} of ${TABS} open`, began);
        }
        const spent = Date.now() - roundBegan;
        if (spent > ROUND_BUDGET && !roundMissed) {
          roundMissed = true;
          budgetMissed(
            `round ${round}: ${opened + 1} of ${TABS} tabs took ${spent / 1000}s, past the ` +
              `${ROUND_BUDGET / 1000}s a round is given (see logs/stress.jsonl)`,
          );
        }
      }
      await browser.waitUntil(async () => harnessesRunning() === TABS, {
        timeout: 120_000,
        interval: 250,
        timeoutMsg: `round ${round}: ${harnessesRunning()} of ${TABS} sessions ever ran`,
      });
      look(started, round, "fifty open", began);
      await answers(`round ${round} with fifty open`);

      await closeEveryTab();
      await settle(started);
      const closed = look(started, round, "all closed", began);
      afterClosing.push(closed);
      reportMemoryLeft(`round ${round}, ${TABS} chats`, closed);
    }

    expect(theApp()).toEqual(started);
    const grew = (seen: (looked: Looked) => Sample | null) =>
      (seen(afterClosing[ROUNDS - 1])?.threads ?? 0) - (seen(afterClosing[0])?.threads ?? 0);
    for (const [which, kept] of [
      ["app", grew((looked) => looked)],
      ["session host", grew((looked) => looked.host)],
    ] as const) {
      if (kept > THREAD_SLACK) {
        throw new Error(
          `the ${which} kept ${kept} more threads after round ${ROUNDS}'s tabs closed than ` +
            `after round 1's: closing is leaking what a session runs (see logs/stress.jsonl)`,
        );
      }
    }
  });

  it("opens two hundred chats in an app started under launchd's open-file limit", async () => {
    // What the launcher started the app with. Not the app's limit now, which nothing outside
    // it can read on macOS: the app raises its own as it starts.
    let startedWith = Number.NaN;
    try {
      startedWith = Number(readFileSync(THE_APPS_STARTING_LIMIT, "utf8").trim());
    } catch {
      // Not written: the app was not started through the launcher. Said below.
    }
    if (!(startedWith <= LAUNCHDS_LIMIT)) {
      throw new Error(
        `the app was started with a soft open-file limit of ${startedWith}, so this cannot ` +
          `show it gets past launchd's ${LAUNCHDS_LIMIT}: a stress run (STRESS=1) starts it ` +
          "through launchedUnderLaunchdsLimit",
      );
    }
    const started = theApp();
    await closeEveryTab();
    const began = Date.now();
    // Said once: a reported budget lets the opens go on past it.
    let openMissed = false;
    look(started, 0, `${OPEN_TARGET}: nothing open, started with a limit of ${startedWith}`, began);

    for (let opened = 0; opened < OPEN_TARGET; opened++) {
      await pressAndStart("New tab", PICKER_WITHIN);
      if ((opened + 1) % PROGRESS_EVERY === 0) {
        look(started, 0, `${opened + 1} of ${OPEN_TARGET} open`, began);
      }
      const spent = Date.now() - began;
      if (spent > OPEN_GIVE_UP) {
        throw new Error(
          `only ${opened + 1} of ${OPEN_TARGET} chats opened in ${spent / 1000}s: each open costs ` +
            "more the more chats stand open (see logs/stress.jsonl); the chats are ended after",
        );
      }
      if (spent > OPEN_TARGET_BUDGET && !openMissed) {
        openMissed = true;
        budgetMissed(
          `${opened + 1} of ${OPEN_TARGET} tabs took ${spent / 1000}s, past the ` +
            `${OPEN_TARGET_BUDGET / 1000}s they are given (see logs/stress.jsonl)`,
        );
      }
    }
    await browser.waitUntil(async () => harnessesRunning() === OPEN_TARGET, {
      timeout: 120_000,
      interval: 250,
      timeoutMsg: `${harnessesRunning()} of ${OPEN_TARGET} sessions ever ran`,
    });
    const open = runsTheChats(look(started, 0, `${OPEN_TARGET} open`, began));
    // The process the chats run in holds more descriptors than the app was started with,
    // which it can only do because the limit was raised. Without the count this test would
    // pass on a host that opened its chats some cheaper way and prove nothing about the
    // limit. Since #2085 that process is the session host, not the window (#2384).
    expect(open.descriptors).not.toBeNull();
    expect(open.descriptors ?? 0).toBeGreaterThan(startedWith);
    await answers(`with ${OPEN_TARGET} open`);

    await closeEveryTab(OPEN_TARGET);
    reportMemoryLeft(`${OPEN_TARGET} chats`, look(started, 0, `${OPEN_TARGET}: all closed`, began));
    expect(theApp()).toEqual(started);
  });
});
