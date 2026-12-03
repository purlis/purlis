// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { pressAndStart } from "../opening.js";
import { chatsRunning, endTheChatsStartedSince, type Running } from "../chatsLeft.js";
import { browser, expect, $, $$ } from "@wdio/globals";
import { READY } from "../harness.js";
import {
  harnessesRunning,
  harnessesRunningCheaply,
  logLine,
  machineNow,
  machineReferenceMs,
  runnerNow,
} from "../processes.js";
import { theWindowHoldsTheRail, WINDOW_1280, windowAt } from "../rail.js";
import { KEPT_EMPTY } from "../reach.js";
import {
  type Machine,
  OPEN_HANG_MS,
  type Open,
  judgeOpens,
  machineSummary,
  runnerSummary,
} from "../openTimes.js";

/**
 * The skeleton, driven the way a person drives it: buttons, tabs and typing, against the real
 * app with the fake harness in every pane.
 */

/** How many sessions the stress test below keeps running at once. */
const FIFTY = 50;

/** The stress test's time for each session it opens: what its `describe` is given, per session. */
const EACH_SESSION_MS = 20_000;

/** One pane, as a found element. */
type Pane = WebdriverIO.Element;

/** Everything a pane's terminal is showing, as one string. */
async function showing(pane: Pane): Promise<string> {
  const rows = await pane.$(".xterm-rows");
  return (await rows.getText()).replace(/\s+/g, " ");
}

/** The panes on screen, once there are `many` of them. */
async function panes(many = 1): Promise<Pane[]> {
  const found = async () => [...(await $$('[data-testid="pane"]').getElements())];
  await browser.waitUntil(async () => (await found()).length >= many, {
    timeout: 10_000,
    timeoutMsg: `there were never ${many} panes on screen`,
  });
  return found();
}

/** Waits until a pane shows `text`, and says what it showed instead if it never does. */
async function until(pane: Pane, text: string): Promise<void> {
  let last = "";
  try {
    await browser.waitUntil(
      async () => {
        last = await showing(pane);
        return last.includes(text);
      },
      { timeout: 30_000, interval: 250 },
    );
  } catch {
    throw new Error(`the pane never showed ${JSON.stringify(text)}; it showed ${last}`);
  }
}

/**
 * Types into a pane: click it, so it takes the keyboard, then send the text to the terminal's
 * own input, which is where a terminal reads what is typed.
 *
 * Sending the keys to the window instead goes through the driver's own key mapping, which
 * delivers each character twice and turns some of them into function keys.
 */
async function type(pane: Pane, text: string): Promise<void> {
  await pane.click();
  await pane.$(".xterm-helper-textarea").addValue(`${text}\n`);
}

/** What the tab bar shows, left to right: each tab's whole text, as `[role="tab"]=<text>`
 *  matches it. Not `reach.ts`'s `tabNames`, which reads the name alone.
 *
 *  Scoped to the tab strip by name: the workspaces are a tablist too, so a
 *  document-wide `[role="tab"]` would mix a workspace in among them. */
async function tabTexts(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll('[data-strip="Tabs"] [role="tab"]')].map(
      (tab) => tab.textContent ?? "",
    ),
  );
}

/** The tabs on the strip drawn: the ones it draws, and the ones its "Show N tabs" hides. */
async function onThisStrip(): Promise<number> {
  return browser.execute(() => {
    const drawn = document.querySelectorAll('[data-strip="Tabs"] [role="tab"]').length;
    const said = document
      .querySelector('.bar button[aria-label^="Show "]')
      ?.getAttribute("aria-label");
    return drawn + Number(/^Show (\d+) tabs? /.exec(said ?? "")?.[1] ?? 0);
  });
}

/**
 * How many tabs charter itself says are open, counted from the palette.
 *
 * **The one answer to "how many tabs are there" that does not come from the strip under
 * test.** The catalogue emits one close row per tab (`tab.close:<id>`) and the palette lists them
 * all, which is what makes it the right oracle for a strip that no longer draws every tab —
 * and it is the find surface ADR 0039 names, so it is not a second one invented here.
 *
 * **Tabs and not sessions**, which is the distinction that made the first version of the
 * assertion below wrong on both platforms: a split puts two sessions in ONE tab, the spec
 * three above this one leaves exactly such a tab behind, and `harnessesRunning()` therefore
 * counted one more than the strip could ever have shown.
 */
async function tabsOpen(): Promise<number> {
  await browser.keys(["F2"]);
  const palette = await $('[role="dialog"][aria-label="Command palette"]');
  await palette.waitForDisplayed({ timeout: 20_000 });
  // Narrowed to the tabs' closes by their verb first: with fifty chats open the palette holds
  // more rows than it draws whole, and draws only those in sight (#5501), so a count of the
  // whole list's rows in the document would miss most of them.
  await $("#palette-query").addValue("tab.close");
  // Narrowed: the query is in, and the list is drawn whole again (no `data-partly`).
  await browser.waitUntil(
    async () =>
      browser.execute(
        () =>
          document.querySelector<HTMLInputElement>("#palette-query")?.value === "tab.close" &&
          document.querySelector("#palette-rows[data-partly]") === null,
      ),
    { timeout: 10_000, timeoutMsg: "the palette did not narrow to the tabs' closes" },
  );
  const counted = await browser.execute(
    (kept: string) =>
      // A tab's close, by its row's id (#4756): one per tab, and never a chat's End…. Not a
      // strip's kept empty tab, "Empty tab" (#4756, #5019): one an ended chat's Clear pane left
      // on another workspace's strip is a tab this strip never draws, and holds no chat.
      [...document.querySelectorAll('[id^="palette-row-tab.close:"]')].filter(
        (row) => !(row.textContent ?? "").includes(`Close ${kept}`),
      ).length,
    KEPT_EMPTY,
  );
  await browser.keys(["Escape"]);
  await expect(palette).not.toBeDisplayed();
  return counted;
}

/**
 * One run of the fifty-sessions opening: the loop itself, and the flag that stops it. Each
 * {@link openUntilFifty} call gets its own, so a retry starts with a flag nothing has set.
 */
interface Opening {
  /** Set once the test is over: the loop stops before its next press. */
  stopped: boolean;
  /** The loop, settled once it has stopped or fifty sessions run, with each open's time in ms. */
  done: Promise<Open[]>;
}

/** Swap in use before the first open, the baseline its growth is read from. */
let swapBefore: number | null = null;

/** The machine the opens ran on, its reference timed before the first open (#8516). */
let machine: Machine | null = null;

/** The opening the fifty-sessions test started, while it may still run: `null` when none. */
let opening: Opening | null = null;

/**
 * **Opens tabs until fifty sessions run.** Each session is waited for on its own (#2157): every
 * tab opened must bring its own harness up within `OPEN_HANG_MS`, and one that does not says
 * which open it was. Each open's time is written down (`logs/fifty-opens.jsonl`) and handed back,
 * for `opensVerdict` to judge as a set (`openTimes.ts`): one slow open on a loaded runner is not
 * a failure, a slow start is. It checks its run's `stopped` before every press, so a test that ran out of
 * time opens no chat after it (#2367).
 */
function openUntilFifty(): Opening {
  const run: Opening = { stopped: false, done: Promise.resolve([]) };
  run.done = openFor(run);
  return run;
}

/** The loop of one {@link Opening}, stopped by that run's flag alone. */
async function openFor(run: Opening): Promise<Open[]> {
  const times: Open[] = [];
  machine = machineNow();
  logLine("fifty-opens.jsonl", { machine });
  swapBefore = runnerNow().swapMb;
  for (let opened = 1; harnessesRunning() < FIFTY; opened++) {
    if (run.stopped)
      throw new Error(
        `opening stopped after ${opened - 1} opens: the fifty-sessions test had already ` +
          "run out of time or failed (#2367)",
      );
    if (opened > FIFTY + 10) {
      throw new Error(
        `${opened - 1} tabs opened and only ${harnessesRunning()} sessions run: opening ` +
          `stopped adding sessions`,
      );
    }
    // Outside the timed window: the exact count, which grows with the process table.
    const before = harnessesRunning();
    const pressed = Date.now();
    await pressAndStart("New tab");
    // Inside it: one `ps` of program names, every 250 ms, stamped the moment the new session runs.
    let took = 0;
    await browser.waitUntil(
      () => {
        if (harnessesRunningCheaply() <= before) return false;
        took = Date.now() - pressed;
        return true;
      },
      {
        timeout: OPEN_HANG_MS,
        interval: 250,
        timeoutMsg: `open ${opened}, with ${before} sessions running, started no session of its own in ${OPEN_HANG_MS / 1000} s`,
      },
    );
    // After the stamp: what the runner looked like, so a slow run can be told from a slow app.
    const runner = runnerNow();
    logLine("fifty-opens.jsonl", { open: opened, running: before + 1, ms: took, ...runner });
    times.push({ ms: took, runner });
  }
  return times;
}

/**
 * Stops the fifty-sessions opening, if one is still going, and waits until it has: the open it
 * is in finishes (a press and its own bounded wait), and no press follows it.
 */
async function stopOpening(): Promise<void> {
  if (opening === null) return;
  const run = opening;
  opening = null;
  run.stopped = true;
  // The test has already been failed or passed; a loop that failed after it is said here, so
  // it is not lost.
  await run.done.catch((trouble: unknown) => {
    const said = trouble instanceof Error ? trouble.message : String(trouble);
    console.warn(`the fifty-sessions opening ended with: ${said}`);
  });
}

describe("the window", function () {
  // At 1280×800, where this was held to fit before the default window grew (`rail.ts`,
  // #3077); the project rail hides itself there beside both sidebars.
  before(() => windowAt(WINDOW_1280));
  after(() => theWindowHoldsTheRail());

  // **The fifty-sessions test's time is an allowance for each session it opens** (#2157), never
  // one fixed total that a slower runner, or a slower start, crosses with nothing wrong. On the
  // describe, where WebdriverIO reads it (`budget.test.ts`); every other test here bounds each
  // of its own waits.
  this.timeout(FIFTY * EACH_SESSION_MS);
  // The fifty chats below are ended again through the window, each by its number: one app
  // process serves the whole run, and a spec file leaves no chat running (#1796, `chatsLeft.ts`).
  let wereOpen: Running = {};
  // **The tabs on other strips**, which the palette's count holds and this strip does not:
  // every workspace keeps one tab (#4758), so a strip an earlier file was on keeps its empty
  // tab. Counted once here, before this file opens anything on its own strip.
  let elsewhere = 0;
  before(async () => {
    wereOpen = await chatsRunning();
    elsewhere = (await tabsOpen()) - (await onThisStrip());
  });
  // **A test that runs out of time is not stopped by it** (#2367): mocha and WebdriverIO move
  // on, and the body goes on pressing New tab under the tests and the `after` that follow. The
  // `after` then ends the chats it counted while more are opened behind it, and the root guard
  // finds them (PR #1934: "left 7 chats running (session 42, 43, 44, 45, 46, 47, 48)"). So once
  // a test is over, the fifty-sessions opening is told to stop and waited for, before anything
  // else runs: the `after` below then ends, by number, every chat this file started.
  afterEach(async () => {
    await stopOpening();
  });
  // `afterEach` has stopped the opening by now: it runs after every test, the last one too.
  after(async () => {
    await endTheChatsStartedSince(wereOpen);
  });

  it("opens a session in a new tab, and the pane shows what it wrote", async () => {
    await pressAndStart("New tab");

    const [pane] = await panes();
    await until(pane, READY);
  });

  it("sends what is typed to that session, and shows what it answers", async () => {
    const [pane] = await panes();

    await type(pane, "from the first pane");

    await until(pane, "you said: from the first pane");
  });

  it("splits the pane in front, and each half has a session of its own", async () => {
    await pressAndStart("Split right");

    const [first, second] = await panes(2);
    await until(second, READY);
    // The new pane is the focused one, so what is typed goes there and not to its neighbour.
    await type(second, "only in the new pane");
    await until(second, "you said: only in the new pane");
    expect(await showing(first)).not.toContain("only in the new pane");
  });

  it("draws a session's screen again when its tab comes back to the front", async () => {
    // The pane that was showing it is gone, and with it its terminal: what comes back can
    // only come from the screen the core kept.
    // The tab in front, which shows the chat above: not the strip's first tab, which can be
    // an empty one a strip keeps (#4758).
    const first = await browser.execute(
      () =>
        document.querySelector('[data-strip="Tabs"] [role="tab"][aria-selected="true"]')
          ?.textContent ?? "",
    );

    await pressAndStart("New tab");
    // Chained, not one selector: WebdriverIO's `=text` shorthand is a whole selector and
    // cannot follow a CSS descendant part.
    await $('[data-strip="Tabs"]').$(`[role="tab"]=${first}`).click();

    const [pane] = await panes();
    await until(pane, "you said: from the first pane");
  });

  it("keeps fifty sessions running at once, and stays usable", async () => {
    opening = openUntilFifty();
    const times = await opening.done;

    expect(harnessesRunning()).toBe(FIFTY);
    // The reference again, with the fifty running: the machine is read by the quicker of the two.
    if (machine !== null) machine = { ...machine, referenceAfterMs: machineReferenceMs() };
    // Judged as a set, once all fifty run: one slow open does not stop the rest from opening.
    const judged = judgeOpens(times, swapBefore, machine);
    if (judged.state === "failed") throw new Error(judged.said ?? "the opens failed");
    // A swapping runner, or one too slow at its reference (#8516), says nothing about the app's
    // speed, and a machine read against a provisional basis is evidence only (#8615): said, not
    // red. Fifty sessions running and a usable app are still asserted below, and a hang failed
    // above.
    if (judged.state === "inconclusive" || judged.state === "evidence") {
      const title =
        judged.state === "evidence"
          ? "fifty-opens timing evidence only"
          : "fifty-opens timing inconclusive";
      // `::warning::` is a GitHub Actions annotation: visible on the run, not buried in a log.
      console.warn(`::warning title=${title}::${judged.said}`);
      logLine("fifty-opens.jsonl", { verdict: judged.state, said: judged.said });
    } else console.log(`open times held; ${runnerSummary(times)}; ${machineSummary(machine)}`);
    const [pane] = await panes();
    await until(pane, READY);
    await type(pane, "with fifty sessions running");
    await until(pane, "you said: with fifty sessions running");
  });

  /**
   * The strip collapsing, against a real layout (ADR 0039, as amended).
   *
   * **This is the only place the measurement itself is under test.** How many tabs fit is a
   * property of the strip's laid-out width, and jsdom gives every element a zero-sized box
   * (#149) — so the unit tests hand `fitting` a width and this is what says a real WebView
   * ever produces one. It runs straight after the fifty-session test, which is the state that
   * makes the question real.
   *
   * It is also where the operator's own complaint is held: *"i noticed that tabs now
   * scrollable — instead of automatic expanding in show more button."* A scroller coming back
   * would pass every unit test in the repo.
   *
   * **This spec can now assert what tabs are drawn, which the version before it could not.**
   * The old measurement was an `IntersectionObserver`, answered in the engine's rendering
   * step, and macOS gives a WKWebView no rendering while its window is covered — Linux
   * reported 3 of 51 tabs visible against macOS's 0 of 49, same commit (charter-app M0.6).
   * What replaced it reads `clientWidth` in a layout effect, and a layout is not a paint.
   */
  it("shows what fits, hides the rest behind one button, and does not scroll", async () => {
    // **Its own fifty**: it does not lean on the test above having passed. A session short of
    // fifty (that test failed, or was retried) is topped up here, with no judgment of the time it
    // takes: how long an open takes is the test above's to say.
    opening = openUntilFifty();
    await opening.done;
    const drawn = await tabTexts();
    const open = await tabsOpen();
    expect(open).toBeGreaterThan(40);

    // On the bar, and by what it SAYS rather than by its class: the accessible name is the
    // whole of what an operator gets from it before they open it.
    const more = await $('.bar button[aria-label^="Show "]');
    await more.waitForExist({
      timeout: 10_000,
      timeoutMsg:
        `fifty chats did not overflow the strip: it drew ${drawn.length} tabs and nothing ` +
        `said there were more. A strip that has never measured its own width draws ` +
        `everything, so this is either a layout that never happened or a collapse that is ` +
        `not working at all`,
    });
    const said = await more.getAttribute("aria-label");
    const counted = Number(/^Show (\d+) tabs? /.exec(said ?? "")?.[1]);

    // **Every tab is in exactly one of the two places.** This is the whole of what the
    // collapse owes and the assertion the scroller could not make: nothing is both drawn and
    // hidden, and nothing is neither. `open` is charter's own count and not the strip's —
    // see `tabsOpen`, and why it is tabs rather than sessions.
    expect(drawn.length + counted).toBe(open - elsewhere);
    expect(drawn.length).toBeGreaterThan(0);
    expect(counted).toBeGreaterThan(0);

    // **And the strip really does not scroll.** `overflow: hidden` means a scrollbar cannot
    // appear, so what this catches is the other half: tabs laid out wider than the strip they
    // sit in, which would be tabs clipped and unreachable rather than collapsed and listed.
    const over = await browser.execute(() => {
      const strip = document.querySelector('[data-strip="Tabs"]');
      return strip === null ? -1 : strip.scrollWidth - strip.clientWidth;
    });
    expect(over).toBeLessThanOrEqual(1);

    // **No tab is drawn narrower than the floor its strip fits by**, on any of the three.
    //
    // This is the invariant the arithmetic rests on and the one thing about it that only a
    // real layout can check: `fits.ts` answers "how many fit" as `width / least`, which is a
    // lie the moment a stylesheet rule lets a tab shrink past `least`. It is not hypothetical
    // — a `min-width: 0` meant for the button inside a tab also matched the workspace strip's
    // tabs, which ARE their own cells, and won on source order. The strip then squeezed eight
    // workspaces into the room its own arithmetic had given four.
    //
    // The floor is read off the element, so this and the app cannot disagree about the number.
    const squeezed = await browser.execute(() => {
      // The projects are the rail (#2915), a column of fixed buttons with no floor to squeeze.
      // The workspaces are the title bar's chips (#2916), which scroll and have no floor either.
      const strips = ["Tabs"];
      const narrow: string[] = [];
      for (const named of strips) {
        const strip = document.querySelector(`[data-strip="${named}"]`);
        if (!strip) continue;
        const least = Number.parseFloat(getComputedStyle(strip).getPropertyValue("--least"));
        if (!Number.isFinite(least)) {
          narrow.push(`${named}: no --least on the strip`);
          continue;
        }
        // Not the plane root's tab (SI-1): an icon exactly `--root` wide by design, taken off
        // the strip's room before the others share it, so `--least` is not its floor.
        for (const tab of strip.querySelectorAll('[role="tab"]:not(.plane-root)')) {
          // The CELL, which is what carries the floor: a wrapper where there is one (a tab and
          // its `×`), and the button itself where there is not.
          const cell = tab.closest(".project, .tab") ?? tab;
          const wide = cell.getBoundingClientRect().width;
          if (wide < least - 1) narrow.push(`${named}: a tab is ${wide}px, under ${least}px`);
        }
      }
      return narrow;
    });
    expect(squeezed).toEqual([]);

    await more.click();
    // **Waited for, not read once.** The menu is the menu family's React Aria popover, drawn
    // in a portal only once it is open: it is mounted by a render after the click, so a `$$`
    // taken straight after the click finds an empty document and reports it as "the menu
    // listed nothing". Measured on this spec's first CI run, when the menu was a Radix portal
    // that mounted the same way, which is how this comment came to exist.
    const rowsNow = async () => [...(await $$('[role="menuitem"]').getElements())];
    let found = 0;
    try {
      await browser.waitUntil(
        async () => {
          found = (await rowsNow()).length;
          return found === counted;
        },
        { timeout: 10_000 },
      );
    } catch {
      // Which of the two things went wrong, said in the failure: a menu that never opened is
      // a different defect from a menu that opened listing the wrong tabs.
      const menus = (await $$('[role="menu"]').getElements()).length;
      throw new Error(
        `the button said ${counted} tabs; ${menus} menu(s) opened and ${found} rows were listed`,
      );
    }
    const rows = await rowsNow();

    // The row's own name, so the assertion is about the tab this went to and not about
    // whichever tab happens to be first. By name and not by number on purpose: what is under
    // test is the overflow menu and the strip, and a tab's name is what both of them show
    // (#1796 moved every other lookup in this file to the chat's number).
    const going = (await rows[0].$(".tab-name").getText()).trim();
    await rows[0].click();

    await browser.waitUntil(
      async () =>
        (await browser.execute(
          () =>
            document
              .querySelector('[data-strip="Tabs"] [role="tab"][aria-selected="true"]')
              ?.querySelector(".tab-name")?.textContent ?? "",
        )) === going,
      { timeout: 10_000, timeoutMsg: `the menu did not bring ${going} to the front` },
    );

    // **And it arrived WITH its close button**, named for what it does: it closes the tab and
    // ends nothing (#4756).
    await expect($(`[data-strip="Tabs"] button[aria-label="Close ${going}"]`)).toBeExisting();

    // **And the strip did not re-order.** The menu sorts by activity; the strip never does.
    // What it draws now is the tab that was brought forward plus some of what it drew before,
    // still in the order it drew them.
    const after = await tabTexts();
    const kept = after.filter((name) => drawn.includes(name));
    expect(kept).toEqual(drawn.filter((name) => kept.includes(name)));
  });

  it("ends no session when its tab closes (#4756)", async () => {
    const running = harnessesRunning();
    const open = await tabsOpen();
    const names = await tabTexts();
    const closing = names[names.length - 1];

    // **Its own ×, found through its tab**: a background tab's × comes under the pointer
    // (#5341), so the pointer goes onto the tab first, as a person's does, and presses the × it
    // brings. Asks nothing: a close ends nothing, so there is no question to answer.
    const marked = await browser.execute((called: string) => {
      const tab = [...document.querySelectorAll('[data-strip="Tabs"] [role="tab"]')].find(
        (one) => one.textContent === called,
      );
      const cell = tab?.closest<HTMLElement>('[data-part="tab"]');
      if (cell) cell.dataset.e2eClosing = "";
      return cell !== null && cell !== undefined;
    }, closing);
    if (!marked) throw new Error(`no tab reads ${closing}`);
    await $('[data-e2e-closing] [role="tab"]').moveTo();
    const closer = await $('[data-e2e-closing] [data-part="closer"]');
    await closer.waitForClickable({ timeout: 10_000 });
    await closer.click();

    await browser.waitUntil(async () => (await tabsOpen()) === open - 1, {
      timeout: 15_000,
      timeoutMsg: `closing tab ${closing} did not close it`,
    });
    expect(await $('[role="alertdialog"]').isExisting()).toBe(false);
    expect(harnessesRunning()).toBe(running);
  });
});
