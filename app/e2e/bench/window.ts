// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { execFileSync } from "node:child_process";
import { join } from "node:path";
import process from "node:process";
import { browser } from "@wdio/globals";
import type { Bench, Plan } from "../../src/bench.ts";
import type { Renderer } from "../../src/renderer.ts";
import { recordCases } from "../../../tools/bench-record.mjs";
import { bringToFront } from "../../../tools/front-window.mjs";
import { framesPainted } from "../drawn.js";
import { built } from "../harness.js";
import { endEveryChat } from "../opening.js";
import { PS_MAX_BUFFER, running } from "../processes.js";
import { paintingWindow } from "./painting.js";

/** What the benchmark measures in, and the pieces every spec shares. */

export const corpus = join(process.cwd(), "..", "fixtures", "corpora", "claude-code-session.raw");
export const CORPUS_BYTES = 132_146;

/** The frame research §9.3 measures in, and the size the corpus was recorded at. */
export const FRAME = { columns: 150, rows: 42 };

/** The renderer arm this run measures. `tools/bench.mjs` runs one arm, then the other. */
export const arm: Renderer = process.env.CHARTER_BENCH_RENDERER === "webgl" ? "webgl" : "dom";

/** Runs a job in the window and answers with its result, once it has finished. */
export async function job<T = Record<string, unknown>>(
  plan: Plan,
  patienceMs = 600_000,
): Promise<T> {
  // A person may have clicked another window since the last job.
  await paints();
  // The window ends the job by the time this waits for it, so a job that never finishes gives
  // the window back for the next test and the spec file's retry (run 46358494406).
  await browser.execute(
    (plan, withinMs) => (window.charterBench as Bench).begin(plan, withinMs),
    plan,
    patienceMs,
  );
  let state: { running: boolean; result?: unknown; trouble?: string } = { running: true };
  await browser.waitUntil(
    async () => {
      state = await browser.execute(() => (window.charterBench as Bench).poll());
      return !state.running;
    },
    { timeout: patienceMs, interval: 50, timeoutMsg: `${plan.kind} never finished` },
  );
  if (state.trouble) throw new Error(`${plan.kind}: ${state.trouble}`);
  return state.result as T;
}

/**
 * **Waits until the app's window paints frames**, bringing it forward only when it paints none.
 *
 * WebKit draws nothing for a window that is covered — no animation frame, no terminal
 * render — so a job waiting for a paint in a covered window waits forever, and a frame count
 * reads zero. Every measurement that needs a paint is taken in a window that paints.
 *
 * **Asked of the window, not of LaunchServices** (#7737, `painting.ts`): on the benchmark Mac
 * `lsappinfo` named no app in front at all while the window painted every frame (run
 * 46311226246). `tools/front-window.mjs` is the best-effort step for a window that paints
 * nothing: it has the window activate itself (`setFocus`, granted to the e2e build alone), and
 * tells System Events only as a last resort, which needs an Automation grant the benchmark Mac's
 * CI user does not have (run 46263494936).
 */
export async function paints(): Promise<void> {
  await paintingWindow({
    painted: framesPainted,
    bringForward: async () => {
      if (process.platform !== "darwin") throw new Error("only macOS brings a window forward here");
      return bringToFront(appProcess().pid, {
        focusItself: () =>
          browser.execute(() => window.__TAURI__.window.getCurrentWindow().setFocus()),
      });
    },
  });
}

/** How many frames a second the page has to be getting before anything here is measured. */
const FRAMES_EXPECTED = 50;

/**
 * Waits for the window's seam, checks the display is giving the page full frames, then draws
 * every pane from now on with this run's arm.
 *
 * Nothing can draw more often than the display changes, so a throttled display silently caps
 * every draw-rate and paint measurement in the run: a dimmed one gave 26 frames a second here
 * and made the DOM renderer look as if it drew 22. `caffeinate -u` in `tools/bench.mjs` holds
 * it at the rate it uses when someone is at the machine; this refuses to measure if it did not.
 */
export async function ready(): Promise<void> {
  await browser.waitUntil(async () => browser.execute(() => Boolean(window.charterBench)), {
    timeout: 30_000,
    timeoutMsg: "the window has no benchmark seam: was the frontend built with --mode e2e?",
  });
  await paints();
  await browser.execute((kind) => (window.charterBench as Bench).drawWith(kind), arm);

  await watchFrames();
  await sleep(1000);
  const drawn = await frames();
  if (drawn.framesPerSecond < FRAMES_EXPECTED) {
    throw new Error(
      `the page is getting ${drawn.framesPerSecond.toFixed(1)} frames a second, not the ` +
        `${FRAMES_EXPECTED}+ a measurement needs: the display is asleep, dimmed or throttled`,
    );
  }
}

export type PaneState = Awaited<ReturnType<Bench["panes"]>>[number];

export async function panes(): Promise<PaneState[]> {
  return browser.execute(() => (window.charterBench as Bench).panes());
}

export async function paneOf(session: number): Promise<PaneState> {
  const found = (await panes()).find((one) => one.session === session);
  if (!found) throw new Error(`no pane is showing session ${session}`);
  return found;
}

export async function subject(): Promise<number> {
  const session = await browser.execute(() => (window.charterBench as Bench).subject());
  if (session === undefined) throw new Error("no pane has been opened yet");
  return session;
}

/** Opens a tab, whose session runs the load chosen last, and answers with it and its tab. */
export async function openTab(): Promise<{ session: number; tab: string }> {
  return job<{ session: number; tab: string }>({ kind: "next pane", press: "New tab" });
}

/**
 * Sizes a pane to the benchmark frame, and waits until it has stayed that size: a pane that
 * has just opened fits itself to its space once its view is open, which would undo a resize
 * made before that.
 */
export async function frame(session: number): Promise<void> {
  let steady = 0;
  await browser.waitUntil(
    async () => {
      const pane = await paneOf(session);
      if (pane.columns === FRAME.columns && pane.rows === FRAME.rows) {
        steady += 1;
      } else {
        steady = 0;
        await browser.execute(
          (session, size) =>
            (window.charterBench as Bench).resize(session, size.columns, size.rows),
          session,
          FRAME,
        );
      }
      return steady >= 3;
    },
    {
      timeout: 20_000,
      interval: 150,
      timeoutMsg: `session ${session} never stayed ${FRAME.columns}x${FRAME.rows}`,
    },
  );
}

export async function type(session: number, text: string): Promise<void> {
  await browser.execute(
    (session, text) => (window.charterBench as Bench).type(session, text),
    session,
    text,
  );
}

export async function watchFrames(): Promise<void> {
  await browser.execute(() => (window.charterBench as Bench).watchFrames());
}

/** What the frames did since `watchFrames`. No frames at all is the window being covered,
 *  and is refused rather than reported as a number. */
export async function frames(): Promise<ReturnType<Bench["frames"]>> {
  const drawn = await browser.execute(() => (window.charterBench as Bench).frames());
  if (drawn.count === 0) {
    throw new Error("the window drew no frames at all: it was covered or hidden");
  }
  return drawn;
}

/**
 * The app's own process: its pid and resident memory, asked of the operating system. Its
 * window's, never its session host's, which runs the same binary (#2384, `running`): counted
 * by the binary alone, a run whose chats had started a host found two apps.
 */
export function appProcess(): { pid: number; rssMb: number } {
  const app = built(process.platform === "win32" ? "purlis-app.exe" : "purlis-app");
  const windows = running(app);
  if (windows.length !== 1) {
    throw new Error(`expected one ${app} window running, found ${windows.length}`);
  }
  const rss = execFileSync("ps", ["-o", "rss=", "-p", String(windows[0])], { encoding: "utf8" });
  return { pid: windows[0], rssMb: Number(rss.trim()) / 1024 };
}

/** How many fake harnesses are running, and how much CPU they are using between them. */
export function harnesses(): { running: number; cpuPercent: number } {
  const harness = built("fake-harness");
  const ps = execFileSync("ps", ["-A", "-o", "%cpu=,command="], {
    encoding: "utf8",
    maxBuffer: PS_MAX_BUFFER,
  });
  const lines = ps
    .split("\n")
    .map((line) => line.trim().match(/^([\d.]+)\s+(.*)$/))
    .filter((found): found is RegExpMatchArray => Boolean(found))
    // The program itself, not any command line that happens to mention it.
    .filter((found) => found[2].startsWith(harness));
  return {
    running: lines.length,
    cpuPercent: lines.reduce((sum, found) => sum + Number(found[1]), 0),
  };
}

/**
 * Closes every tab and waits until the harnesses are gone.
 *
 * A session nothing shows still streams into the core, so a test that leaves one running
 * hands the next test a load it does not know about and does not report.
 */
export async function closeEverything(): Promise<void> {
  // **By each chat's End…** (#4753), one at a time, answering as it goes: a tab's close ends
  // nothing (#4756), and the palette lists an End… for every chat, drawn or not.
  await endEveryChat();
  await browser.waitUntil(async () => harnesses().running === 0, {
    timeout: 60_000,
    timeoutMsg: "closing every tab left harnesses running",
  });
}

export function sleep(ms: number): Promise<void> {
  return new Promise((done) => setTimeout(done, ms));
}

/** Where a spec's numbers go: one JSON file per spec and arm, merged by `tools/bench.mjs`. */
export function record(spec: string, results: Record<string, unknown>): void {
  const out = process.env.CHARTER_BENCH_OUT ?? join(process.cwd(), "..", "target", "bench");
  // Beside what an earlier attempt of this spec file recorded: a retry keeps its cases.
  const all = recordCases(join(out, `${arm}-${spec}.json`), { arm, spec }, results);
  console.log(`charter-bench ${arm} ${spec}\n${JSON.stringify(all, null, 2)}`);
}

/**
 * **The id on the strip of the tab in front** (#8795): what a `layout switch` presses. Its id and
 * not its name, since every empty tab is called alike. Read off the tab's cell (`ChatStrip`).
 */
export async function tabInFront(): Promise<string> {
  const id = await browser.execute(
    () =>
      document
        .querySelector('[data-strip="Tabs"] [role="tab"][aria-selected="true"]')
        ?.closest("[data-drop-tab]")
        ?.getAttribute("data-drop-tab") ?? null,
  );
  if (id === null) throw new Error("no tab of the strip is in front");
  return id;
}

/**
 * Waits until the tab in front holds `what`, laid out in a pane of its own, and answers its id: for
 * a tab opened by a press, which the window draws a render or more later.
 */
export async function tabInFrontHolding(what: string, called: string): Promise<string> {
  let id: string | null = null;
  await browser.waitUntil(
    async () => {
      id = await browser.execute((inside: string) => {
        const tab = document
          .querySelector('[data-strip="Tabs"] [role="tab"][aria-selected="true"]')
          ?.closest("[data-drop-tab]")
          ?.getAttribute("data-drop-tab");
        if (tab == null) return null;
        const held = document.querySelector(`[data-drop-pane][data-drop-tab="${tab}"] ${inside}`);
        return held !== null && held.getBoundingClientRect().width > 0 ? tab : null;
      }, what);
      return id !== null;
    },
    { timeout: 30_000, interval: 100, timeoutMsg: `no tab in front came to hold ${called}` },
  );
  return id as unknown as string;
}

/** Presses the strip's `+`, which opens a tab of one empty pane (#4758), and answers its id. */
export async function openEmptyTab(): Promise<string> {
  await browser.execute(() => (window.charterBench as Bench).press("New tab"));
  return tabInFrontHolding('[data-testid="empty-pane"]', "an empty pane");
}

/**
 * Closes the tab whose id on the strip is `id` by its Close (`tab.close`), which ends nothing
 * (#4756): for a tab with no chat in it, which `closeEverything` ends none of. Nothing, if it is
 * gone already.
 */
export async function closeTab(id: string): Promise<void> {
  await browser.execute((tab: string) => {
    document
      .querySelector<HTMLElement>(
        `[data-strip="Tabs"] [data-drop-tab="${tab}"]:not([data-drop-pane]) [aria-label^="Close "]`,
      )
      ?.click();
  }, id);
}

/** The plane the window has open: the bench's copy of the fixture (`wdio.bench.conf.ts`). */
export async function planeOpen(): Promise<string> {
  const answer = await browser.executeAsync(
    (done: (out: { ok?: string[]; trouble?: string }) => void) => {
      void window.__TAURI__.core
        .invoke("open_planes", {})
        .then((ok) => done({ ok: ok as string[] }))
        .catch((e: unknown) => done({ trouble: String(e) }));
    },
  );
  if (answer.ok?.[0] === undefined)
    throw new Error(`the window names no plane open: ${answer.trouble ?? "none"}`);
  return answer.ok[0];
}
