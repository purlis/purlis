// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// Which app's window is in front on macOS, read without Apple Events (run 46263494936).
//
// The window bench needs the app in front, as WebKit draws nothing for a covered window. It used
// to tell System Events to make the app frontmost, and an Apple Event to System Events needs the
// Automation grant (TCC) of whatever sent it: a developer's terminal has it once they said yes,
// but the benchmark Mac's CI user has none and no script can grant it, so every spec failed in its
// before-all hook. `lsappinfo` asks LaunchServices, which needs no grant, so reading who is in
// front works for every user in a GUI session: the hosted macOS runner, the benchmark Mac and a
// developer's Mac alike.
//
// **Who is in front is a proxy, and the window bench asks it last** (#7737): what a measurement
// needs is a window that paints frames, and on the benchmark Mac LaunchServices named no app in
// front at all while the window painted every frame (run 46311226246). So the bench asks the
// window first (`app/e2e/bench/painting.ts`) and calls `bringToFront` only for a window that
// paints nothing, as a best-effort step whose failure says what was in front.
//
// Used by `app/e2e/bench/window.ts` (the window bench) and `tools/bench.mjs` (cold start).

import { spawnSync } from "node:child_process";
import process from "node:process";

/** The pid in `lsappinfo info -only pid <asn>`'s answer, `"pid"=845`, or undefined. */
export function pidOf(text) {
  const found = /"pid"\s*=\s*(\d+)/.exec(String(text));
  return found ? Number(found[1]) : undefined;
}

/** The name in `lsappinfo info -only name <asn>`'s answer, `"LSDisplayName"="Finder"`, or undefined. */
export function nameOf(text) {
  const found = /"LSDisplayName"\s*=\s*"([^"]*)"/.exec(String(text));
  return found ? found[1] : undefined;
}

/** What `frontApp` says when LaunchServices names no app in front. */
const NO_APP = "LaunchServices named no app";

/** LaunchServices' name for the app in front (its ASN), or undefined. */
function frontAsn(run) {
  if (process.platform !== "darwin" && run === spawnSync) return undefined;
  const asn = run("lsappinfo", ["front"], { encoding: "utf8" });
  const front = String(asn.stdout ?? "").trim();
  return asn.status === 0 && front ? front : undefined;
}

/**
 * The pid of the app LaunchServices has in front, or undefined when it cannot say (not macOS, no
 * GUI session, no front app). `run` is `spawnSync`'s shape, for a test.
 */
export function frontPid(run = spawnSync) {
  const front = frontAsn(run);
  if (!front) return undefined;
  const info = run("lsappinfo", ["info", "-only", "pid", front], { encoding: "utf8" });
  return info.status === 0 ? pidOf(info.stdout) : undefined;
}

/**
 * The app in front, as a log line says it: `pid 845 (Finder)`, or `LaunchServices named no app`
 * when it names none, as it told the benchmark Mac's runner before activation and after while its
 * window painted every frame (run 46311226246): who is in front is a proxy for a window that
 * paints, and the bench asks the window itself first (`app/e2e/bench/painting.ts`).
 */
export function frontApp(run = spawnSync) {
  const pid = frontPid(run);
  if (pid === undefined) return NO_APP;
  const front = frontAsn(run);
  const info = front ? run("lsappinfo", ["info", "-only", "name", front], { encoding: "utf8" }) : undefined;
  const name = info?.status === 0 ? nameOf(info.stdout) : undefined;
  return name ? `pid ${pid} (${name})` : `pid ${pid}`;
}

/**
 * Brings the app with `pid` in front, and answers how, or throws naming every way that failed.
 *
 * In order: nothing, when it is already in front, which a fresh launch in the only GUI session
 * usually is; the app activating itself (`focusItself`), which needs no grant; and, last, telling
 * System Events, which works only where the Automation grant was given (a developer's Mac). Each
 * step is checked by reading who is in front again, never trusted.
 *
 * @param focusItself asks the app to activate its own window (an async function), or undefined.
 * @param run `spawnSync`'s shape, for a test.
 * @param settle waits between asking and reading again (an async function taking ms).
 */
export async function bringToFront(pid, { focusItself, run = spawnSync, settle = wait } = {}) {
  if (frontPid(run) === pid) return "already in front";
  // What covered the window, said before anything is tried: a fresh launch from the runner is
  // not activated (macOS's cooperative activation, #7737), and which app kept the front is the
  // first thing a failed run's log has to say.
  const before = frontApp(run);
  const tried = [];
  if (focusItself) {
    try {
      await focusItself();
      if (await cameForward(pid, run, settle)) return "activated itself";
      tried.push(`it asked to be activated, and ${stayed(run)}`);
    } catch (error) {
      tried.push(`it could not be asked to activate itself (${firstLine(error)})`);
    }
  }
  const told = run(
    "osascript",
    ["-e", `tell application "System Events" to set frontmost of (first process whose unix id is ${pid}) to true`],
    // An Apple Event to a session it cannot reach waits two minutes for an answer (-1712), and
    // the benchmark Mac's runner waited that out at every attempt (run 46311226246).
    { encoding: "utf8", timeout: SYSTEM_EVENTS_MS },
  );
  if (told.status === 0 && (await cameForward(pid, run, settle))) return "brought forward by System Events";
  tried.push(
    told.status === 0
      ? `System Events was told, and ${stayed(run)}`
      : told.error?.code === "ETIMEDOUT"
        ? `System Events did not answer in ${SYSTEM_EVENTS_MS / 1000} s`
        : `System Events refused (${firstLine(told.stderr || told.error)}), which needs this user's Automation grant`,
  );
  throw new Error(
    `the app (pid ${pid}) is not in front, so its window draws nothing (${before === NO_APP ? `${NO_APP} in front` : `${before} was in front`}): ${tried.join("; ")}`,
  );
}

async function cameForward(pid, run, settle) {
  for (let attempt = 0; attempt < 20; attempt++) {
    if (frontPid(run) === pid) return true;
    await settle(50);
  }
  return false;
}

/** Who kept the front after an attempt, as the failure says it. */
function stayed(run) {
  const front = frontApp(run);
  return front === NO_APP ? "LaunchServices still named no app in front" : `${front} stayed in front`;
}

/** How long System Events is given to answer: it answers a reachable session at once. */
const SYSTEM_EVENTS_MS = 10_000;

const firstLine = (what) => String(what?.message ?? what ?? "").trim().split("\n")[0] || "no reason given";

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
