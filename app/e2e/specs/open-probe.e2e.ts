// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// [PROBE-5615] Temporary, never merged: which part of an open grows with the chats open (#5615),
// and what is left of closed ones (#10589). Writes `logs/open-probe.jsonl`; judges nothing.

import { type ChildProcess, spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import process from "node:process";
import { browser } from "@wdio/globals";
import { built } from "../harness.js";
import { endEveryChat, openThePicker, pickAndStart } from "../opening.js";
import {
  appProcesses,
  harnessesRunning,
  logLine,
  runnerNow,
  sample,
  webAndHarnessMemory,
} from "../processes.js";
import { goToWorkspaceAt, workspacesListed } from "../titleBarWorkspaces.js";

/** How an open is made: by the driver under one of the window's arms, or from inside the page. */
type How = "all" | "nolist" | "broken" | "inpage";

/** What `openProbe.ts` puts on the window. */
interface Probe {
  arm(next: string): void;
  reset(): void;
  read(): { quietMs: number } & Record<string, unknown>;
  open(): void;
  opened(): { done: boolean; steps?: Record<string, number>; error?: string };
  close(): void;
  closed(): { done: boolean; ended?: number; error?: string };
  collect(): void;
  collectedAll(): { done: boolean; tookMs?: number };
}
type Probed = Window & { __probe5615: Probe };

const app = built("purlis-app");
/** Opens by each arm at a stretch. In a mirrored block, so the chats that build up as it runs
 *  weigh the same on every arm. */
const EACH = 3;
const BLOCK: readonly How[] = [
  "all",
  "broken",
  "nolist",
  "inpage",
  "inpage",
  "nolist",
  "broken",
  "all",
];
/** The chats open as each block starts; it adds `BLOCK.length * EACH`. */
const STARTS = [0, 88, 136];
/** The memory rounds, mirrored too: chats opened and closed wholly from inside the page, or by the
 *  driver, in an app nothing else has used yet. And how many chats each opens and closes. */
const ROUNDS: readonly How[] = ["inpage", "all", "all", "inpage"];
const ROUND_CHATS = 50;
/** No more opens are begun past this many minutes, so what follows still has its time: the job
 *  gives the whole spec 85. Every row is written as it is made, so a cut run keeps its data. */
const ROUNDS_BY = 30;
const BLOCKS_BY = 62;
const BEGAN = Date.now();
const past = (minutes: number) => Date.now() - BEGAN > minutes * 60_000;

const log = (record: object) => {
  logLine("open-probe.jsonl", { atMs: Date.now() - BEGAN, ...record });
  console.log(`probe-5615 ${JSON.stringify(record)}`);
};
const read = () => browser.execute(() => (window as unknown as Probed).__probe5615.read());
const reset = () => browser.execute(() => (window as unknown as Probed).__probe5615.reset());
const setArm = (how: How) =>
  browser.execute(
    (arm: string) => (window as unknown as Probed).__probe5615.arm(arm),
    how === "inpage" ? "all" : how,
  );

/** Waits until the window's thread has not been held for half a second, 4 s at most. */
async function quiet(): Promise<void> {
  const giveUp = Date.now() + 4_000;
  while (Date.now() < giveUp) {
    if ((await read()).quietMs >= 500) return;
    await browser.pause(250);
  }
}

/** Opens one chat, and answers when each step was done, in ms from the press. */
async function open(how: How): Promise<Record<string, number>> {
  if (how !== "inpage") {
    const from = Date.now();
    await openThePicker();
    const picker = Date.now() - from;
    await pickAndStart(120_000);
    return { picker, gone: Date.now() - from };
  }
  await browser.execute(() => (window as unknown as Probed).__probe5615.open());
  let said = { done: false } as ReturnType<Probe["opened"]>;
  await browser.waitUntil(
    async () => {
      said = await browser.execute(() => (window as unknown as Probed).__probe5615.opened());
      return said.done;
    },
    { timeout: 240_000, interval: 250, timeoutMsg: "the page's own open never ended" },
  );
  if (said.error !== undefined) throw new Error(said.error);
  return said.steps ?? {};
}

/** Ends every chat, by the driver or from inside the page. */
async function closeEvery(how: How): Promise<void> {
  if (how !== "inpage") return endEveryChat(400);
  await browser.execute(() => (window as unknown as Probed).__probe5615.close());
  let said = { done: false } as ReturnType<Probe["closed"]>;
  await browser.waitUntil(
    async () => {
      said = await browser.execute(() => (window as unknown as Probed).__probe5615.closed());
      return said.done;
    },
    { timeout: 600_000, interval: 1_000, timeoutMsg: "the page's own closes never ended" },
  );
  log({ step: "closed from inside the page", ended: said.ended, error: said.error });
  // What the page could not close is closed, so the next round starts from none.
  if (said.error !== undefined || harnessesRunning() > 0) await endEveryChat(400);
}

async function measuredOpen(how: How, chats: number, phase: string): Promise<void> {
  const filling = phase === "fill";
  if (!filling) await quiet();
  await reset();
  const steps = await open(how);
  const atGone = await read();
  if (!filling) await quiet();
  log({ phase, how, chats, steps, atGone, settled: await read(), runner: runnerNow() });
}

/** The web content processes' memory by kind, in kB, from the kernel's own account of it. */
function memoryByKind(pids: readonly number[]): object[] {
  if (process.platform !== "linux") return [];
  return pids.map((pid) => {
    const of: Record<string, number> = {};
    let name = "";
    try {
      for (const line of readFileSync(`/proc/${pid}/smaps`, "utf8").split("\n")) {
        const field = /^(\w+):\s+(\d+) kB/.exec(line);
        if (field === null) {
          const map = /^[0-9a-f]+-[0-9a-f]+ \S+ \S+ \S+ \d+\s*(.*)$/.exec(line);
          if (map !== null)
            name = map[1] === "" ? "unnamed" : map[1].startsWith("[") ? map[1] : "file";
        } else if (["Rss", "Swap", "LazyFree"].includes(field[1]))
          of[`${name} ${field[1]}`] = (of[`${name} ${field[1]}`] ?? 0) + Number(field[2]);
      }
    } catch (error) {
      return { pid, error: String(error) };
    }
    return { pid, ...of };
  });
}

async function memory(step: string, pid: number): Promise<void> {
  const web = webAndHarnessMemory(pid);
  log({
    step,
    harnesses: harnessesRunning(),
    app: sample(pid),
    ...web,
    byKind: memoryByKind(web.webContentPids),
    page: await read(),
    runner: runnerNow(),
  });
}

/** Has the page make garbage until the collector has run, then looks at the memory. */
async function collected(step: string, pid: number): Promise<void> {
  await browser.execute(() => (window as unknown as Probed).__probe5615.collect());
  let tookMs: number | undefined;
  await browser.waitUntil(
    async () => {
      const said = await browser.execute(() =>
        (window as unknown as Probed).__probe5615.collectedAll(),
      );
      tookMs = said.tookMs;
      return said.done;
    },
    { timeout: 180_000, interval: 1_000, timeoutMsg: "the page's collection never ended" },
  );
  log({ step: `${step}: collection asked for`, tookMs });
  await browser.pause(5_000);
  await memory(`${step}: collected`, pid);
}

const available = () =>
  Number(/^MemAvailable:\s+(\d+)/m.exec(readFileSync("/proc/meminfo", "utf8"))?.[1] ?? 0);

/** Fills the runner's memory to its last 700 MB and holds it, so WebKit hears it is short. */
async function underPressure(pid: number): Promise<void> {
  if (process.platform !== "linux") return;
  const balloon: ChildProcess = spawn(process.execPath, [
    "-e",
    `const {readFileSync}=require("fs");const held=[];
     const left=()=>Number(/^MemAvailable:\\s+(\\d+)/m.exec(readFileSync("/proc/meminfo","utf8"))[1]);
     setInterval(()=>{for(let n=0;n<4&&left()>700000;n++)held.push(Buffer.alloc(32<<20,1))},100);`,
  ]);
  try {
    await browser.pause(90_000);
    log({ step: "under pressure", availableKb: available() });
    await memory("under pressure", pid);
  } finally {
    balloon.kill("SIGKILL");
  }
  await browser.pause(10_000);
  await memory("after pressure", pid);
}

describe("[PROBE-5615] what an open costs, and what a close leaves", function () {
  this.timeout(80 * 60_000);

  after(async () => {
    await setArm("all");
    await endEveryChat(400);
  });

  it("measures what each round of closed chats leaves, by the driver and from inside the page", async () => {
    const { windows } = appProcesses(app);
    const pid = windows[0];
    // In a workspace and not at the plane's root, as the nightly opens its chats.
    const first = (await workspacesListed()).findIndex((one) => one.name !== "Plane root");
    if (first >= 0) await goToWorkspaceAt(first);
    await memory("fresh, nothing open", pid);
    for (const [at, how] of ROUNDS.entries()) {
      if (past(ROUNDS_BY)) {
        log({ step: `out of time before round ${at + 1}` });
        break;
      }
      await setArm(how);
      const from = Date.now();
      for (let n = 0; n < ROUND_CHATS; n += 1) await open(how);
      const openedMs = Date.now() - from;
      await closeEvery(how);
      log({ step: `round ${at + 1}`, how, openedMs, tookMs: Date.now() - from });
      await memory(`round ${at + 1} (${how}) closed`, pid);
      await collected(`round ${at + 1} (${how}) closed`, pid);
    }
    await setArm("all");
  });

  it("measures each arm at three counts of open chats", async () => {
    const { windows } = appProcesses(app);
    const pid = windows[0];
    let chats = 0;
    for (const start of STARTS) {
      while (chats < start && !past(BLOCKS_BY)) {
        await measuredOpen("all", chats, "fill");
        chats += 1;
      }
      if (past(BLOCKS_BY)) {
        log({ step: `out of time before the block at ${start}`, chats });
        break;
      }
      for (const how of BLOCK) {
        await setArm(how);
        // The switch of arms draws the list again; that is no part of the next open.
        await browser.pause(1_000);
        for (let n = 0; n < EACH; n += 1) {
          await measuredOpen(how, chats, `block at ${start}`);
          chats += 1;
        }
      }
      await setArm("all");
      await memory(`${chats} open`, pid);
    }
    const from = Date.now();
    await endEveryChat(400);
    log({ step: "all ended", chats, tookMs: Date.now() - from });
    await memory("all closed", pid);
    await collected("all closed", pid);
    await setArm("all");
    await browser.pause(60_000);
    await memory("a minute idle", pid);
    await underPressure(pid);
  });
});
