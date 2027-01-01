// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// [PROBE-10589] Temporary, never merged: what the page still holds of a closed chat. Run by
// `wdio.scale.conf.ts` in three apps, each fresh: `inpage`, rounds of chats opened and closed from
// inside the page, then heap snapshots; `driver`, the same rounds by the driver; `steps`, parts of
// an open alone. Writes `logs/open-probe.jsonl`; judges nothing.

import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";
import { join } from "node:path";
import process from "node:process";
import { browser } from "@wdio/globals";
import { built } from "../harness.js";
import { heapSnapshot } from "../inspector.js";
import { endEveryChat, openThePicker, pickAndStart } from "../opening.js";
import {
  appProcesses,
  harnessesRunning,
  LOGS,
  logLine,
  runnerNow,
  webAndHarnessMemory,
} from "../processes.js";
import { goToWorkspaceAt, workspacesListed } from "../titleBarWorkspaces.js";

type Step = "tab" | "picker" | "palette";
/** What `openProbe.ts` puts on the window. */
interface Probe {
  open(): void;
  close(): void;
  collect(): void;
  step(step: Step, times: number): void;
  job(): { done: boolean; said?: unknown; error?: string };
  read(): Record<string, unknown>;
}
type Probed = Window & { __probe10589: Probe };

const PART = process.env.PROBE_PART ?? "inpage";
const app = built("purlis-app");
const ROUND_CHATS = 25;
/** Minutes after which nothing more is begun. The workflow gives the first app's step 20 minutes
 *  and the others 10, the app's start among them, and every row is written as it is made. */
const BY = PART === "inpage" ? 12 : 6;
const BEGAN = Date.now();
const past = (minutes: number) => Date.now() - BEGAN > minutes * 60_000;

/** No more chats are opened with less than this left, so the runner lives to upload its logs. */
const STOP_OPENING_KB = 1_500_000;

/** The machine's memory, in kB, from the kernel: what is free, the swap, and what holds the rest. */
function machineMemory(): Record<string, number> | null {
  if (process.platform !== "linux") return null;
  const info = readFileSync("/proc/meminfo", "utf8");
  const said: Record<string, number> = {};
  for (const key of [
    "MemTotal",
    "MemAvailable",
    "SwapTotal",
    "SwapFree",
    "AnonPages",
    "Shmem",
    "Slab",
    "PageTables",
    "KernelStack",
  ])
    said[key] = Number(new RegExp(`^${key}:\\s+(\\d+)`, "m").exec(info)?.[1] ?? -1);
  // Since the machine started: how often it pushed pages out and brought them back.
  const vm = readFileSync("/proc/vmstat", "utf8");
  for (const key of ["pswpin", "pswpout", "oom_kill"])
    said[key] = Number(new RegExp(`^${key} (\\d+)`, "m").exec(vm)?.[1] ?? -1);
  return said;
}
const available = () => machineMemory()?.MemAvailable ?? Number.POSITIVE_INFINITY;
const short = () => available() < STOP_OPENING_KB;

const log = (record: object) => {
  logLine("open-probe.jsonl", { part: PART, atMs: Date.now() - BEGAN, ...record });
  console.log(`probe-10589 ${JSON.stringify(record).slice(0, 1_500)}`);
};

/** Has the page do one long job, and waits for its end. */
async function job(
  name: "open" | "close" | "collect" | "step",
  args: readonly (string | number)[] = [],
  timeout = 240_000,
): Promise<unknown> {
  await browser.execute(
    (called: string, given: (string | number)[]) => {
      const probe = (window as unknown as Probed).__probe10589;
      (probe as unknown as Record<string, (...all: unknown[]) => void>)[called](...given);
    },
    name,
    [...args],
  );
  let now: ReturnType<Probe["job"]> = { done: false };
  await browser.waitUntil(
    async () => {
      now = await browser.execute(() => (window as unknown as Probed).__probe10589.job());
      return now.done;
    },
    { timeout, interval: 250, timeoutMsg: `the page's own ${name} never ended` },
  );
  if (now.error !== undefined) throw new Error(now.error);
  return now.said;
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

/** macOS's own account of a process's memory by region, whole, for reading afterwards. */
function regions(step: string, pids: readonly number[]): void {
  if (process.platform !== "darwin") return;
  for (const pid of pids) {
    const said = spawnSync("sudo", ["-n", "vmmap", "-summary", String(pid)], {
      encoding: "utf8",
      timeout: 60_000,
    });
    appendFileSync(
      join(LOGS, `vmmap-${PART}.txt`),
      `\n##### ${step}, pid ${pid}\n${said.stdout ?? ""}\n${said.stderr ?? ""}\n`,
    );
  }
}

async function memory(step: string, pid: number): Promise<void> {
  const web = webAndHarnessMemory(pid);
  log({
    step,
    harnesses: harnessesRunning(),
    ...web,
    byKind: memoryByKind(web.webContentPids),
    page: await browser.execute(() => (window as unknown as Probed).__probe10589.read()),
    runner: runnerNow(),
    machine: machineMemory(),
  });
}

/** The memory once the page's collector has run, a little after. */
async function collected(step: string, pid: number, whole = false): Promise<void> {
  const tookMs = await job("collect");
  log({ step: `${step}: collection asked for`, tookMs });
  await browser.pause(3_000);
  await memory(`${step}: collected`, pid);
  if (whole) regions(step, webAndHarnessMemory(pid).webContentPids);
}

async function round(at: string, by: "inpage" | "driver", pid: number): Promise<void> {
  const from = Date.now();
  let opened = 0;
  while (opened < ROUND_CHATS && !short()) {
    if (by === "inpage") await job("open");
    else {
      await openThePicker();
      await pickAndStart(120_000);
    }
    opened += 1;
  }
  await memory(`round ${at}: ${opened} open`, pid);
  const openedMs = Date.now() - from;
  if (by === "inpage") {
    await job("close", [], 400_000).catch((error: unknown) =>
      log({ step: `round ${at}: the page's closes broke`, error: String(error) }),
    );
    // What the page could not close is closed by the driver, and said: that round is then mixed.
    if (harnessesRunning() > 0) {
      log({ step: `round ${at}: closed by the driver too`, left: harnessesRunning() });
      await endEveryChat(400);
    }
  } else await endEveryChat(400);
  log({ step: `round ${at}`, by, opened, openedMs, tookMs: Date.now() - from });
  await memory(`round ${at}: closed`, pid);
  await collected(`round ${at}: closed`, pid, true);
}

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
    await browser.pause(45_000);
    log({ step: "under pressure", availableKb: available() });
    await memory("under pressure", pid);
  } finally {
    balloon.kill("SIGKILL");
  }
  await browser.pause(10_000);
  await memory("after pressure", pid);
}

describe("[PROBE-10589] what the page holds of a closed chat", function () {
  this.timeout(19 * 60_000);
  let pid = 0;

  before(async () => {
    pid = appProcesses(app).windows[0];
    // In a workspace and not at the plane's root, as the nightly opens its chats.
    const first = (await workspacesListed()).findIndex((one) => one.name !== "Plane root");
    if (first >= 0) await goToWorkspaceAt(first);
    await memory("fresh", pid);
    await collected("fresh", pid, true);
  });

  after(async () => endEveryChat(400));

  if (PART === "steps") {
    it("opens and closes one part of an open at a time", async () => {
      const steps: readonly Step[] = ["tab", "tab", "picker", "picker", "palette", "palette"];
      for (const step of steps) {
        if (past(BY)) {
          log({ step: `out of time before ${step}` });
          break;
        }
        const from = Date.now();
        await job("step", [step, 40]);
        log({ step: `40 of ${step}`, tookMs: Date.now() - from });
        await collected(`40 of ${step}`, pid, true);
      }
      if (!past(BY)) await underPressure(pid);
    });
    return;
  }

  it(`opens and closes rounds of chats (${PART})`, async () => {
    const by = PART === "driver" ? "driver" : "inpage";
    for (let at = 1; at <= 3 && !past(at === 1 ? BY : BY * 0.7); at += 1)
      await round(String(at), by, pid);
    if (by === "driver") return;
    // The memory above is read before any snapshot: writing one takes memory of its own.
    await heapSnapshot("before");
    await round("4, between the snapshots", by, pid);
    await heapSnapshot("after");
    await memory("after the snapshots", pid);
  });
});
