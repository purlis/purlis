// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { spawnSync } from "node:child_process"; // TEMPORARY-10593
import { closeSync, cpSync, existsSync, mkdtempSync, openSync } from "node:fs"; // TEMPORARY-10593
import { tmpdir } from "node:os"; // TEMPORARY-10593
import { join } from "node:path"; // TEMPORARY-10593
import process from "node:process";
import { config as base } from "./wdio.conf.js";
import {
  anEmptyRecord,
  built,
  copyFixturePlane,
  declareTheRunsProfile,
  theRunsEnvironment,
} from "./harness.js";
import { writeBenchShell } from "./load.js";
import { PANIC_LOG } from "./processes.js";

/**
 * **The nightly scale run's window** (#5497, `.github/workflows/scale.yml`), what only the real
 * app can measure. Evidence only, so it is a run of its own, and `wdio.conf.ts` excludes its
 * specs by name. `$PURLIS_SCALE_RUN` says which of its two runs this is:
 *
 * - **`project`** (the default): the app opened on a project at the scale spec's target size,
 *   for its sidebar answer, its watcher's setup and its idle CPU with a window shown
 *   (`specs/scale.scale.e2e.ts`). The project is `scale-project generate`'s, made by the workflow
 *   inside the run's tree (`$CHARTER_SCENARIO_RUN`) before this starts and named by
 *   `$PURLIS_SCALE_PLANE`, so the fence holds it as it holds every other run's plane. Without the
 *   variable the run opens a copy of the daily fixture: a check of the run itself, at no scale.
 * - **`chat-events`**: busy chats firing hooks, on a copy of the daily fixture, for how many chat
 *   events reach the window a second (#4883, `specs/chat-events.scale.e2e.ts`). What it counts
 *   depends on how many chats are busy, not on how big the project is. The workflow runs it with
 *   `$PURLIS_E2E_CHAT_EVENTS_MS` unset and set to `0`, which the `e2e` build alone reads.
 */
const chatEvents = process.env.PURLIS_SCALE_RUN === "chat-events";

// TEMPORARY-10593, with `chat-events-probe.scale.e2e.ts`: the probe's variants run twice, first
// as a launch of their own with the run's tree under the temporary folder, as the passing
// scenario run's is (H3), then here, under `$RUNNER_TEMP`. Before anything of this launch
// starts, and once: the worker imports this file again and inherits the name set below.
if (chatEvents && process.env.GITHUB_ACTIONS && process.env.PROBE_10593 === undefined) {
  // The probe job kept the built programs alone; the app looks for its plugin beside its binary,
  // where its build copies this folder, and starts no sandboxed chat without it.
  cpSync(join(import.meta.dirname, "..", "src-tauri", "plugin"), built("plugin"), {
    recursive: true,
  });
  // Tauri takes the binary's own folder for the resources' only where cargo's lock file is beside
  // the binary (`is_cargo_target_directory`), and the kept programs came without it. Opened to
  // append, so one that is there stays as it is.
  closeSync(openSync(built(".cargo-lock"), "a"));
  const needed = [built(join("plugin", ".claude-plugin", "plugin.json")), built(".cargo-lock")];
  const missing = needed.filter((path) => !existsSync(path));
  if (missing.length > 0) {
    throw new Error(`The probe cannot start: the app needs ${missing.join(" and ")}, not found.`);
  }
  spawnSync("npx", ["wdio", "run", "e2e/wdio.scale.conf.ts"], {
    stdio: "inherit",
    timeout: 240_000,
    env: {
      ...process.env,
      PROBE_10593: "tmp",
      CHARTER_SCENARIO_RUN: mkdtempSync(join(tmpdir(), "charter-scenario-run-")),
    },
  });
  // The session host outlives its window by design; the workflow's steps end it the same way.
  spawnSync("pkill", ["-f", built("purlis-app")]);
  process.env.PROBE_10593 = "runner-temp";
}

// Through the environment, and made only if it is not already there: WebdriverIO's worker
// imports this file again, and the spec has to read the SAME plane the launcher wrote.
const plane = chatEvents
  ? (process.env.PURLIS_SCALE_FIXTURE ??= copyFixturePlane())
  : (process.env.PURLIS_SCALE_PLANE ||= copyFixturePlane());

const knob = process.env.PURLIS_E2E_CHAT_EVENTS_MS;

// A chat's program is the fake harness, with the load the spec chose: the project's default
// profile runs it, as `wdio.conf.ts`'s runs its harness, and a new tab's `$SHELL` is it too.
const loaded = chatEvents ? writeBenchShell(built("fake-harness")) : undefined;
const environment = theRunsEnvironment(plane, {
  CHARTER_PANIC_LOG: PANIC_LOG,
  // A new tab's pane runs `$SHELL`: the fake harness, with the load the spec chose.
  ...(loaded ? { SHELL: loaded } : {}),
  ...(knob === undefined ? {} : { PURLIS_E2E_CHAT_EVENTS_MS: knob }),
});
// On Linux the profile is the run's sandbox-only machine profile, as every sandboxed Claude
// Code chat there runs inside purlis's wrap (ADR 0067 as amended 2026-11-10).
if (loaded) declareTheRunsProfile(plane, loaded, environment);

export const config: WebdriverIO.Config = {
  ...base,
  // TEMPORARY-10593: the probe's spec, in place of `chat-events.scale.e2e.ts`.
  specs: [chatEvents ? "./specs/chat-events-probe.scale.e2e.ts" : "./specs/scale.scale.e2e.ts"],
  ...(process.env.PROBE_10593 ? { specFileRetries: 0 } : {}), // TEMPORARY-10593
  // The base run EXCLUDES these specs; spreading its `exclude` would exclude them here too.
  exclude: [],
  // A minute of idle CPU, and a sidebar answered across a thousand workspaces.
  mochaOpts: { ui: "bdd", timeout: 900_000 },
  beforeSession() {
    anEmptyRecord(plane);
  },
  services: [
    [
      "@wdio/tauri-service",
      {
        appBinaryPath: built(process.platform === "win32" ? "purlis-app.exe" : "purlis-app"),
        captureBackendLogs: true,
        captureFrontendLogs: false,
        env: environment,
      },
    ],
  ],
};
