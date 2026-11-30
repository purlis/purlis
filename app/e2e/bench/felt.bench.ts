// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { browser } from "@wdio/globals";
import { built, declareAProfile } from "../harness.js";
import {
  P95_SAMPLES,
  type Phase,
  ROWS,
  burstOf,
  frameTime,
  heldTo,
  lateAnswers,
  longestFrames,
  missedRows,
  readTimes,
  switchPlan,
  type Taken,
  type Watched,
} from "../feltRows.js";
import { stallCauses } from "../../../tools/stall-causes.mjs";
import { nextLoad } from "../load.js";
import { pressOnly } from "../opening.js";
import { LOGS } from "../processes.js";
import {
  aProjectOfItsOwn,
  ask,
  closeTheProjectsOfItsOwn,
  inFront as projectInFront,
  openFromTheStrip,
} from "../switching.js";
import {
  closeEverything,
  corpus,
  frame,
  frames,
  job,
  openTab,
  ready,
  record,
  sleep,
  type,
  watchFrames,
} from "./window.js";

/** The row of FS-W9's stall causes (#7899): evidence, never a verdict, so never a miss. */
const W9_CAUSES = "W9 stall causes";
/** Agents streaming behind the chat in front while frames are timed (L11). */
const STREAMING_FOR_FRAMES = 20;
/** Chats open while switching (L12, L13): the chat in front, the targets, the rest streaming. */
const BUSY = 50;
/**
 * The chats L12 switches to in turn: more than the window keeps (`KEPT`), so none is kept when
 * switched back to, and even, so their bursts alternate 2 MB and 13 MB (`switchPlan`).
 */
const TARGETS = 6;
/** Samples per timed row: enough for a p95 that is not the worst sample. */
const SAMPLES = P95_SAMPLES;
/** Keystrokes typed the moment each switch has painted: all inside its first second (L13). */
const KEYS_AFTER_A_SWITCH = 3;
/** Personas in the project the dialog is opened in: the symptom grew with them (L14). */
const PERSONAS = 200;
/** The plane-changed bursts (L16): how many, and the todos each lands or takes away at once. */
const PLANE_BURSTS = 20;
const TODOS_A_BURST = 10;
/** Settings changes (L16): each one rewrites the project's `charter.toml`. */
const SETTINGS_CHANGES = 10;
/**
 * Between two of the plane's writes: past the watcher's 250 ms quiet and its 1 s longest burst
 * (`planewatch.rs`), so each write reaches the window as a `plane-changed` of its own.
 */
const BETWEEN_WRITES_MS = 1500;

/**
 * **The five rows for what the operator feels** (#4744; L11 to L15 of the spec's budgets of
 * record), each measured under the load the operator felt it under, with the fake harness.
 *
 * - **L11**, frames while twenty agents stream in tabs behind an idle chat;
 * - **L12**, switching to a chat that has just taken a 2 MB or 13 MB burst while hidden and is not
 *   among the last three shown (so not kept), six such in turn, with forty-three streaming;
 * - **L13**, the keystrokes typed the moment each of those switches has painted;
 * - **L14**, the new-chat dialog's open from an empty pane's New chat, in a project with two
 *   hundred personas, the chats still streaming in the first project;
 * - **L15**, no command answered late (1 s or longer) while any of those was measured, read off
 *   the window's own slow log (`slow.jsonl`, #4725). The bench's own setup (fifty chats started,
 *   a project opened) is left out, and a window that never wrote its log does not meet it.
 *
 * And **the day's other moments** (FS-G3, #7896), as evidence beside them:
 *
 * - **L16**, the longest frame of each phase against the person's 100 ms: L11's, L12's, and the
 *   three of its own, with the chats still streaming: the chats started for L12 (chat starts),
 *   todos landing in a workspace and taken away again (plane-changed bursts), and the project's
 *   `charter.toml` rewritten (a settings change);
 * - **L17**, each command's p50 and p99 from the core's own histogram (FS-M1a), over the phases
 *   alone: the bench takes the core's summary (`answer_summary_take`, the `e2e` build's) at its
 *   start and throws it away, and takes it again before it closes the chats. It never quits the
 *   app inside its session: the driver lives in the app, and its session's end would fail.
 *
 * Each row is recorded with `met` and the spec fails after recording them when one is missed,
 * as `projects.bench.ts` does: `tools/bench.mjs` prints each `met` or `MISSED`
 * (`tools/window-verdicts.mjs`) and keeps its exit status (ADR 0086: a release absolute miss is
 * a bug filed before the release notes). L16 and L17 are evidence only (ADR 0086, amended
 * 2026-11-27): each is reported within or missed, with a warning for a miss, and never fails it.
 */
describe("what the operator feels, with fifty chats busy", () => {
  const results: Record<string, unknown> = {};

  before(ready);
  after(() => record("felt", results));

  it("holds frames, switches, echo, the new-chat dialog and every answer to their rows", async () => {
    await browser.setWindowSize(1600, 1000);
    // L17's count starts here: what the core answered before this point is thrown away.
    const began = Date.now();
    await takeTheSummary();
    const logWritten = await theSlowLogIsWritten();
    const phases: Phase[] = [];
    const watched: Watched[] = [];
    const home = await projectInFront();
    if (home === null) throw new Error("no project is in front to write the plane's changes into");

    // L11: twenty agents streaming behind an idle chat.
    nextLoad(["--corpus", corpus, "--loops", "1000000", "--interval-ms", "4"]);
    const streaming: string[] = [];
    for (let n = 0; n < STREAMING_FOR_FRAMES; n++) streaming.push((await openTab()).tab);
    nextLoad(["--synthetic", "4096", "--sentinel", "FELT-HERE", "--interactive"]);
    const front = await openTab();
    await frame(front.session);
    await sleep(2000);
    let from = Date.now();
    await watchFrames();
    await sleep(10_000);
    const l11 = await frames();
    results["L11 frames, 20 streaming behind"] = frameTime(l11.gapsMs);
    phases.push({ name: "L11", from, to: Date.now() });
    watched.push({ phase: "L11", ...l11 });

    // L12 and L13: switching to a chat that has just taken a burst while hidden and is not kept,
    // and typing in it at once, the rest streaming.
    const targets: { tab: string; done: string }[] = [];
    for (let t = 0; t < TARGETS; t++) {
      const done = join(BURSTS_DONE, `${t}`);
      nextLoad([
        "--corpus",
        corpus,
        "--loops",
        `${burstOf(t)}`,
        "--wait-for-input",
        "--sentinel",
        `FELT-BURST-${t}`,
        "--hook",
        `touch "${done}"`,
        "--interactive",
        "--again",
        "burst",
      ]);
      targets.push({ tab: (await openTab()).tab, done });
    }
    nextLoad(["--corpus", corpus, "--loops", "1000000", "--interval-ms", "4"]);
    await watchFrames();
    while (streaming.length < BUSY - TARGETS - 1) streaming.push((await openTab()).tab);
    watched.push({ phase: "chat starts", ...(await frames()) });
    const plan = switchPlan(SAMPLES, TARGETS, streaming.length);
    const asked = new Set<number>();
    const switches: number[] = [];
    const echoes: number[] = [];
    from = Date.now();
    await watchFrames();
    for (const step of plan) {
      const target = targets[step.target];
      // Its burst, asked for while it is in front: the first line typed starts it, `burst` again.
      rmSync(target.done, { force: true });
      const shown = await job<{ session: number }>({ kind: "select tab", tab: target.tab });
      await type(shown.session, asked.has(step.target) ? "burst\r" : "\r");
      asked.add(step.target);
      for (const away of step.away) await job({ kind: "select tab", tab: streaming[away] });
      await browser.waitUntil(async () => existsSync(target.done), {
        timeout: 120_000,
        interval: 100,
        timeoutMsg: `target ${step.target}'s burst never ended`,
      });
      const back = await job<{ ms: number; session: number }>({
        kind: "switch",
        tab: target.tab,
        sentinel: `FELT-BURST-${step.target}`,
      });
      switches.push(back.ms);
      const keys = await job<{ samples_ms: number[] }>({
        kind: "keystrokes",
        count: KEYS_AFTER_A_SWITCH,
        session: back.session,
      });
      echoes.push(...keys.samples_ms);
    }
    phases.push({ name: "L12 and L13", from, to: Date.now() });
    watched.push({ phase: "L12 and L13", ...(await frames()) });
    const bursts = { burstLoops: plan.map((step) => step.loops), streaming: streaming.length };
    results["L12 switch at 50 busy"] = { ...heldTo(ROWS.switchAtFiftyBusy, switches), ...bursts };
    results["L13 echo after a switch"] = { ...heldTo(ROWS.echoAfterASwitch, echoes), ...bursts };

    // L16's own phases, the chats still streaming: the plane changing under the window.
    await watchFrames();
    await planeChangedBursts(home);
    watched.push({ phase: "plane-changed bursts", ...(await frames()) });
    await watchFrames();
    await settingsChanges(home);
    watched.push({ phase: "a settings change", ...(await frames()) });

    // L14: the new-chat dialog, in a project of many personas, the rest still streaming.
    const many = aProjectOfItsOwn(100, (plane) => {
      declareAProfile(plane, built("fake-harness"));
      manyPersonas(plane, PERSONAS);
    });
    await openFromTheStrip(many);
    // The dialog is opened from an empty pane's New chat (#8340): the strip's `+` opens a tab of
    // one empty pane and no dialog (#4758). One such tab, made before the clock starts, and the
    // dialog opened from it each time: Escape leaves the empty pane under it as it was.
    await pressOnly("New tab");
    const opens: number[] = [];
    from = Date.now();
    for (let n = 0; n < SAMPLES; n++) {
      opens.push((await job<{ ms: number }>({ kind: "dialog open", press: "New chat" })).ms);
      await closeTheDialog();
    }
    phases.push({ name: "L14", from, to: Date.now() });
    results["L14 new-chat dialog open"] = heldTo(ROWS.dialogOpen, opens);
    await closeTheProjectsOfItsOwn();

    // L15: every answer while a row was measured, read off the window's slow log.
    const log = logWritten ? readFileSync(SLOW_LOG, "utf8") : undefined;
    results["L15 no late answers"] = { ...lateAnswers(log, phases), phases };
    // FS-W9 (#7899): each stall of L11's streaming and L12's switches named to its cause, from
    // the log alone. Evidence, never a verdict: it carries no `met`. A Web Inspector timeline
    // recorded over the same run is read beside it with `node tools/stall-causes.mjs`.
    results[W9_CAUSES] =
      log === undefined
        ? { evidence: true, logWritten: false }
        : {
            evidence: true,
            ...stallCauses(log, { phases: phases.filter(({ name }) => name !== "L14") }),
          };

    // L17: the core's answers over the phases, taken before the chats are closed.
    const taken = await takeTheSummary();
    results["L17 window reads"] = readTimes(
      existsSync(SLOW_LOG) ? readFileSync(SLOW_LOG, "utf8") : undefined,
      taken,
      began,
    );
    results["L16 longest frame per phase"] = longestFrames(watched);

    await closeEverything();
    const missed = missedRows(results);
    if (missed.length > 0) throw new Error(`missed: ${missed.join(", ")}`);
  });
});

/** Where the window writes its slow log in a run (`CHARTER_LOG_DIR`, `harness.ts`). */
const SLOW_LOG = join(LOGS, "slow.jsonl");

/** Where each target's harness says its burst has ended, by a hook: one file each. */
const BURSTS_DONE = join(tmpdir(), "charter-bench", "felt-bursts");
mkdirSync(BURSTS_DONE, { recursive: true });

/**
 * Whether the window writes its slow log where L15 reads it: the window's thread is held for
 * 400 ms, a stall the log must then hold. Without it, a log that was never written would read
 * as a run with no late answer (#4744's review).
 */
async function theSlowLogIsWritten(): Promise<boolean> {
  const from = Date.now();
  await browser.execute(() => {
    const until = performance.now() + 400;
    while (performance.now() < until) {
      // The window's thread held, as a slow command would hold it.
    }
  });
  try {
    await browser.waitUntil(
      async () =>
        existsSync(SLOW_LOG) &&
        readFileSync(SLOW_LOG, "utf8")
          .split("\n")
          .some((line) => {
            try {
              const moment = JSON.parse(line) as { kind?: unknown; at?: unknown };
              return moment.kind === "stall" && typeof moment.at === "number" && moment.at >= from;
            } catch {
              return false;
            }
          }),
      { timeout: 10_000, interval: 200 },
    );
    return true;
  } catch {
    return false;
  }
}

/** `count` personas in `plane`, each a copy of its steward under a name of its own. */
function manyPersonas(plane: string, count: number): void {
  const steward = join(plane, "personas", "steward");
  for (let n = 0; n < count; n++) {
    const name = `felt-${String(n).padStart(3, "0")}`;
    const to = join(plane, "personas", name);
    cpSync(steward, to, { recursive: true });
    const charter = join(to, "persona.md");
    writeFileSync(
      charter,
      readFileSync(charter, "utf8").replace(/^name: steward$/m, `name: ${name}`),
    );
  }
}

/** Closes the new-chat dialog by Escape, and waits until it has gone. */
async function closeTheDialog(): Promise<void> {
  await browser.execute(() => {
    (document.activeElement ?? document.body).dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
    );
  });
  await browser.waitUntil(
    async () => browser.execute(() => document.querySelector('[role="dialog"]') === null),
    { timeout: 10_000, timeoutMsg: "the new-chat dialog never shut on Escape" },
  );
}

/**
 * **Plane-changed bursts** (L16): {@link TODOS_A_BURST} todos land in a workspace of `plane` at
 * once, as a `git pull` lands them, and the next burst takes them away again, each burst its
 * own `plane-changed` ({@link BETWEEN_WRITES_MS}). The window reads its sidebar and panels again
 * on each, as it does when agents write the plane.
 */
async function planeChangedBursts(plane: string): Promise<void> {
  const todos = join(plane, "workspaces", "alpha", "todos");
  mkdirSync(todos, { recursive: true });
  const [year, month, date, hours, minutes, seconds] = ((at) => [
    at.getFullYear(),
    at.getMonth() + 1,
    at.getDate(),
    at.getHours(),
    at.getMinutes(),
    at.getSeconds(),
  ])(new Date()).map((part) => String(part).padStart(2, "0"));
  const said = `${year}-${month}-${date} ${hours}:${minutes}`;
  const named = Array.from({ length: TODOS_A_BURST }, (_, n) =>
    join(todos, `${year}${month}${date}-${hours}${minutes}${seconds}-felt-burst-${n}.md`),
  );
  for (let burst = 0; burst < PLANE_BURSTS; burst++) {
    for (const [n, todo] of named.entries()) {
      if (burst % 2 === 0) {
        writeFileSync(todo, `# Felt burst ${n}\n\n_${said} · persistent_\n\nFelt burst ${n}\n`);
      } else {
        rmSync(todo, { force: true });
      }
    }
    await sleep(BETWEEN_WRITES_MS);
  }
}

/**
 * **A settings change** (L16), {@link SETTINGS_CHANGES} times: the project's `charter.toml`
 * written again, a comment line in turn added and taken away, so each write is the change every
 * reader of the project's settings reads again for, and nothing the project has on moves. The
 * file is left as it was found.
 */
async function settingsChanges(plane: string): Promise<void> {
  const settings = join(plane, "charter.toml");
  const was = readFileSync(settings, "utf8");
  try {
    for (let change = 0; change < SETTINGS_CHANGES; change++) {
      writeFileSync(settings, change % 2 === 0 ? `${was}# felt.bench: a settings change\n` : was);
      await sleep(BETWEEN_WRITES_MS);
    }
  } finally {
    writeFileSync(settings, was);
  }
}

/**
 * **Takes the core's answer summary** (`answer_summary_take`, the `e2e` build's): what it
 * counted since the last take, its count started again. A take that fails or never answers is
 * L17's trouble, never the spec's: L17 is evidence, and a throw here would fail the spec
 * before its rows of record were judged.
 */
async function takeTheSummary(): Promise<Taken> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, refuse) => {
    timer = setTimeout(() => refuse(new Error("no answer in 30 s")), 30_000);
  });
  try {
    return { summary: await Promise.race([ask<unknown>("answer_summary_take"), late]) };
  } catch (trouble) {
    return { trouble: trouble instanceof Error ? trouble.message : String(trouble) };
  } finally {
    clearTimeout(timer);
  }
}
