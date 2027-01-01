#!/usr/bin/env node
// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The half of the lifecycle a scenario test cannot reach: the app ended and started again.
//
// WebdriverIO's Tauri service keeps one app process for every spec file in a run, so a spec
// that quits takes the rest of the run with it. This owns the process instead. Run it from
// the repository root, with the app and `fake-harness` already built:
//
//   node tools/relaunch.mjs
//
// What it proves, end to end and through the real binary: a record on disk brings a chat
// back under `--resume`, and the app writes that record itself, so the second launch reads
// what the first one wrote rather than what a test hand-wrote.
//
// **And that a launch asks first** (charter-app#250): reopen every session, or start fresh.
// Nothing starts while the question is up, so this answers it the way an operator does — by
// pressing a button in the window, through the WebDriver server a build with the `e2e` feature
// carries (`tauri-plugin-wdio-webdriver`). Plain W3C WebDriver over `fetch`, one request per
// step; nothing is evaluated inside the page.
//
// **And the launch a Restart to update restarts into** (charter-app#251). The restart itself
// needs an update this build has really installed, so it is not driven here; what is driven is
// what it leaves behind — each record saying a restart to update wrote it, and the
// `restarted-to-update` word beside the machine store — and that the launch reading them says
// so, with Reopen all as the answer in front, and spends the word.
//
// **And a hibernated chat stays hibernated across a relaunch** (SC-4e, #7634): a record holding
// one, in front, beside a hot chat, reopens the hot chat alone, and keeps the mark.
//
// **And a chat the Skill studio started stays linked to its skill across a relaunch** (#5248):
// a record holding a studio chat brings it back with the chip on its pane foot that names its
// skill and its job, and the record the app writes again still holds the link and its start.
//
// **And old tabs of Settings in the record come back as nothing** (#9998, spec #9987): Settings
// covers the window and is never a tab, so a record from before holding tabs of Settings (pinned,
// in front, under its old keys, alone in a tab window) puts back the rest, with no empty strip or
// window.
//
// **And every launch runs its chats in the session host** (#2004, #2005): there is no other place
// a chat runs, so the second launch has to bring the chat the first ran back on its conversation.
// Ending the app with a signal is not a quit: its host keeps the chats for the grace period, for
// a window that comes back to reattach to (ADR 0068 §2, #2006). Each launch here stands for a
// quit, so the host that launch started is ended with it, by its pid.

import { execFileSync, spawn } from "node:child_process";
import { createServer } from "node:net";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, dirname, join, resolve } from "node:path";

import { appEnv } from "./app-env.mjs";
import {
  annotations,
  checkLine,
  linesWritten,
  othersOfTheApp,
  stepTimer,
  stopLine,
} from "./relaunch-report.mjs";

const ROOT = resolve(import.meta.dirname, "..");
const APP = join(process.env.CHARTER_TARGET_DIR ?? join(ROOT, "target", "debug"), "purlis-app");
/** The conversation the chat is under. The stand-in harness only has to echo it back. */
const CONVERSATION = "11111111-2222-4333-8444-555555555555";
/**
 * How long the app is given to start its chats.
 *
 * It spawns them in `setup`, which Tauri runs inside `run()` — after the window is up — so
 * this covers the whole launch and not just the chat. Generous because a CI runner is slow
 * and a launch that is merely slow should read as slow, not as broken: the marker log says
 * which step took the time.
 */
const PATIENCE = 90_000;

/**
 * A machine store of this run's own. The store holds which projects this machine remembers
 * and which the operator has approved (ADR 0034); left alone, this script would write its
 * throwaway planes into the operator's `~/.config/charter`.
 */
const CONFIG_HOME = mkdtempSync(join(tmpdir(), "charter-relaunch-config-"));
// The host's event log (FD-9) goes here, not into the operator's own data home.
const DATA_HOME = mkdtempSync(join(tmpdir(), "charter-relaunch-data-"));

if (!existsSync(APP)) {
  console.error(
    `no app at ${APP} — build it first, with the WebDriver server this answers the launch's ` +
      "question through (in app/: npx tauri build --debug --no-bundle --features e2e " +
      "--config src-tauri/tauri.e2e.conf.json)",
  );
  process.exit(1);
}

const failures = [];
/**
 * The launch the checks are about: its name, and the timer of its steps (stopped once it ends).
 * A failed check is annotated with both (#2183), so the checks API says where the run stopped.
 */
let launch = { name: "before the first launch", timer: undefined };
const stepsOf = ({ timer }) => timer?.summary() ?? "";
function check(what, ok, detail = "") {
  console.log(checkLine(what, ok, detail));
  if (!ok) failures.push({ launch: launch.name, what, detail, steps: stepsOf(launch) });
}

/**
 * Ends the run with `code`, the failures as annotations first when on GitHub. It exits only once
 * stdout has drained: on macOS stdout to a pipe is written asynchronously, and an exit at once
 * cut the one FAIL line of #2183 at 64 KiB.
 */
function finish(code) {
  if (process.env.GITHUB_ACTIONS === "true") {
    for (const line of annotations(failures)) console.log(line);
  }
  process.stdout.write("", () => process.exit(code));
}

// A run that throws (the app's WebDriver server refusing, a record that is not JSON) stops at a
// launch's step too, and says which.
process.on("uncaughtException", (error) => {
  console.error(stopLine(error));
  failures.push({
    launch: launch.name,
    what: "the run stopped",
    detail: String(error?.stack ?? error),
    steps: stepsOf(launch),
  });
  finish(1);
});

/** A plane with nothing in it but the file that makes it one. */
function aPlane() {
  const root = mkdtempSync(join(tmpdir(), "charter-relaunch-"));
  writeFileSync(join(root, "charter.toml"), "");
  return root;
}

/**
 * A program called `claude`, so the app treats it as the harness it is standing in for, which
 * writes down the arguments it was given and then waits to be ended.
 *
 * It answers `--version` as Claude Code does, first and with nothing written down, and it lives
 * beside the project, not in it: a chat starts at the floor (#2071), which asks the program
 * whether it is Claude Code and starts none the chat could have written.
 */
function aClaude(where, argvFile) {
  const dir = join(where, "bin");
  mkdirSync(dir, { recursive: true });
  const claude = join(dir, "claude");
  writeFileSync(
    claude,
    [
      "#!/bin/sh",
      // Signed in, as a sandbox-only profile's sign-in check asks (`claude auth status`).
      'case "$1" in auth) exit 0 ;; esac',
      `for word in "$@"; do [ "$word" = --version ] && { echo '2.1.300 (Claude Code)'; exit 0; }; done`,
      `printf '%s\\n' "$*" >> ${JSON.stringify(argvFile)}`,
      // Short sleeps, so that if anything ever does outlive its parent it is gone in a
      // second rather than sitting on the machine for ten minutes.
      "while :; do sleep 1; done",
      "",
    ].join("\n"),
  );
  chmodSync(claude, 0o755);
  return claude;
}

/** A port nothing on this machine is listening on, for the app's WebDriver server. */
async function aFreePort() {
  return new Promise((found, failed) => {
    const probe = createServer();
    probe.on("error", failed);
    probe.listen(0, "127.0.0.1", () => {
      const { port } = probe.address();
      probe.close(() => found(port));
    });
  });
}

/** One W3C WebDriver request to the app's own server, answering with its `value`. */
async function webdriver(port, method, path, body) {
  const answer = await fetch(`http://127.0.0.1:${port}${path}`, {
    method,
    headers: { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const { value } = await answer.json();
  if (!answer.ok) throw new Error(`${method} ${path}: ${JSON.stringify(value)}`);
  return value;
}

/** An element reference's id, whatever key the server filed it under. */
const idOf = (element) => Object.values(element)[0];

/**
 * Waits for the launch's question and presses `answer` in it — the button whose text it is.
 * `reading`, when given, is read once the answer is pressed: a `{ selector, wanted }` waits for
 * one element's text, and a function of the port, the session, the deadline and the steps reads
 * what it likes.
 *
 * Before pressing, it waits `hold` ms with the question up and reports how many chats the
 * stand-in harness had seen started by then, which is the whole of "nothing starts while the
 * question is up" — and what the question said, and the text of the control that had the
 * keyboard, which is the answer a stray Return would give.
 */
function pressing(answer, argvFile, hold = 2_000, reading) {
  return async (port, until, steps) => {
    steps.step("waiting for the app's WebDriver server");
    let session;
    while (Date.now() < until && session === undefined) {
      session = await webdriver(port, "POST", "/session", { capabilities: { alwaysMatch: {} } })
        .then((made) => made.sessionId)
        .catch(() => undefined);
      if (session === undefined) await new Promise((tick) => setTimeout(tick, 250));
    }
    if (session === undefined) throw new Error("the app's WebDriver server never answered");
    steps.step("waiting for the launch's question");
    const buttons = async () =>
      webdriver(port, "POST", `/session/${session}/elements`, {
        using: "css selector",
        value: '[role="alertdialog"] button',
      });
    while (Date.now() < until && (await buttons()).length === 0) {
      await new Promise((tick) => setTimeout(tick, 250));
    }
    steps.step("holding with the question up");
    await new Promise((tick) => setTimeout(tick, hold));
    steps.step("reading the question");
    const startedWhileAsking = argvSeen(argvFile).length;
    const textOf = (element) =>
      webdriver(port, "GET", `/session/${session}/element/${idOf(element)}/text`);
    const said = await textOf(
      await webdriver(port, "POST", `/session/${session}/element`, {
        using: "css selector",
        value: '[role="alertdialog"]',
      }),
    );
    const focused = await textOf(
      await webdriver(port, "GET", `/session/${session}/element/active`),
    );
    for (const button of await buttons()) {
      const text = await textOf(button);
      if (text.trim() === answer) {
        steps.step(`pressing ${answer}`);
        await webdriver(port, "POST", `/session/${session}/element/${idOf(button)}/click`, {});
        const read =
          reading === undefined
            ? undefined
            : typeof reading === "function"
              ? await reading(port, session, until, steps)
              : await readingOnceDrawn(port, session, until, steps, reading);
        return { startedWhileAsking, said, focused: focused.trim(), read };
      }
    }
    throw new Error(`the launch's question has no "${answer}" button`);
  };
}

/**
 * The text of the first element `selector` finds once it holds `wanted`, or the last text it had
 * (`undefined` where none was drawn) once `until` passes.
 */
async function readingOnceDrawn(port, session, until, steps, { selector, wanted }) {
  steps.step(`waiting for ${selector}`);
  let text;
  while (Date.now() < until) {
    const found = await webdriver(port, "POST", `/session/${session}/elements`, {
      using: "css selector",
      value: selector,
    });
    if (found.length > 0) {
      text = await webdriver(port, "GET", `/session/${session}/element/${idOf(found[0])}/text`);
      if (text.includes(wanted)) return text;
    }
    await new Promise((tick) => setTimeout(tick, 250));
  }
  return text;
}

/**
 * Runs the app in `plane` until `done()` is true, then ends it and everything it started.
 *
 * `answer`, when given, is run beside the wait with the app's WebDriver port — it is how the
 * launch's question is answered — and what it returns comes back as `answered`.
 */
async function theAppRuns(name, plane, done, answer, extra = {}) {
  const steps = stepTimer();
  launch = { name, timer: steps };
  steps.step("starting the app");
  const port = await aFreePort();
  // `PURLIS_LAUNCH_LOG` makes the app say how far up it got. A launch that never reaches
  // its first chat says nothing at all otherwise, which cost three round trips of guessing.
  //
  // **The plane is PINNED and not left to the working directory** (charter-app#129). This
  // spread the environment and set `cwd`, which reads as enough and is not: charter puts
  // `$CHARTER_ROOT` into every chat it starts, so running this from inside a charter chat
  // inherited that chat's plane — and `$CHARTER_ROOT` beats the walk. The app would then
  // read and rewrite the operator's reopen record, which is a list of programs it starts.
  // The fence says which planes this run may touch at all; the store and the panic log keep
  // the rest of the run off the operator's own. Setting the root is not enough either: a chat
  // carries it under both names, and a `PURLIS_ROOT` beside this run's root under the other
  // is refused, so no product variable of the parent's reaches the app (`app-env.mjs`, #5691).
  const app = spawn(APP, [], {
    cwd: plane,
    stdio: ["ignore", "pipe", "pipe"],
    env: appEnv(process.env, {
      PURLIS_LAUNCH_LOG: "1",
      PURLIS_ROOT: plane,
      PURLIS_PLANE_FENCE: tmpdir(),
      PURLIS_CONFIG_HOME: CONFIG_HOME,
      PURLIS_DATA_HOME: DATA_HOME,
      ...(ON_A_SANDBOX_ONLY_PROFILE
        ? { PATH: [dirname(claude), process.env.PATH ?? ""].join(delimiter) }
        : {}),
      TAURI_WEBDRIVER_PORT: String(port),
      ...extra,
    }),
  });
  let output = "";
  app.stdout.on("data", (chunk) => (output += chunk));
  app.stderr.on("data", (chunk) => (output += chunk));
  try {
    const until = Date.now() + PATIENCE;
    let answered;
    let refused;
    if (answer) {
      answer(port, until, steps).then(
        (said) => {
          answered = said;
          steps.step("waiting for what the launch should do");
        },
        (why) => (refused = why),
      );
    } else {
      steps.step("waiting for what the launch should do");
    }
    // A launch that did not come up says what else of the app's still runs (#8344).
    const failed = (why) => ({
      ok: false,
      output: `${output}${why}${stillRunning(app.pid)}`,
      answered,
    });
    while (Date.now() < until) {
      if (refused) return failed(`\n(answering failed: ${refused})`);
      if (done() && (!answer || answered)) return { ok: true, output, answered };
      if (app.exitCode !== null) return failed("\n(the app exited)");
      await new Promise((tick) => setTimeout(tick, 100));
    }
    return failed("");
  } finally {
    steps.step("ending the app");
    // The pid this started, never a name: other things on this machine are called claude.
    // Its session host first, while the app is still its parent: a signal is not a quit, and
    // the host would keep the chats for a window that comes back (#2006).
    const hosts = app.exitCode === null ? hostsOf(app.pid) : [];
    app.kill("SIGTERM");
    const ended = await new Promise((gone) => {
      app.on("exit", () => gone(true));
      setTimeout(() => gone(app.exitCode !== null || app.signalCode !== null), 3_000);
    });
    // One still running would keep the single-instance socket every copy of this build shares,
    // and the next launch would be handed to it (#8344): ended outright, and the steps say so.
    if (!ended) {
      steps.step("killing the app, which SIGTERM did not end in 3 s");
      app.kill("SIGKILL");
      await new Promise((gone) => {
        app.on("exit", gone);
        setTimeout(gone, 3_000);
      });
    }
    for (const host of hosts) {
      end(host);
    }
    const until = Date.now() + 5_000;
    while (hosts.some(alive) && Date.now() < until) {
      await new Promise((tick) => setTimeout(tick, 100));
    }
    steps.stop();
  }
}

/** The other copies of the app still running, beside the one at `pid`, as a line to read, or "". */
function stillRunning(pid) {
  try {
    const listed = execFileSync("ps", ["-A", "-o", "pid=,ppid=,command="], { encoding: "utf8" });
    const others = othersOfTheApp(listed, APP, pid);
    return others.length === 0
      ? "\n(no other copy of the app runs)"
      : `\n(other copies of the app still run:\n${others.join("\n")})`;
  } catch (error) {
    return `\n(could not list what else runs: ${error?.message ?? error})`;
  }
}

/** The argument the app starts itself again with, as its session host (`purlis_host`). */
const SERVE_FOR_THE_WINDOW = "purlis-serve-for-the-window";

/** The pids of the session hosts the app at `pid` started, as `ps` lists them now. */
function hostsOf(pid) {
  const listed = execFileSync("ps", ["-A", "-o", "pid=,ppid=,command="], { encoding: "utf8" });
  return listed
    .split("\n")
    .map((line) => line.trim().match(/^(\d+)\s+(\d+)\s+(.*)$/))
    .filter((found) => found && Number(found[2]) === pid && found[3].includes(SERVE_FOR_THE_WINDOW))
    .map((found) => Number(found[1]));
}

/** Whether a process of this user's is still there at `pid`. */
// SIGTERM to a pid, and one already gone is ended too. The host can exit between a check that
// it is alive and the signal, as the app's own SIGTERM takes it down: `kill ESRCH` failed the
// relaunch step on 2026-11-02 (job 125109161396, merge queue) and before (#2695).
function end(pid) {
  try {
    process.kill(pid, "SIGTERM");
  } catch (error) {
    if (error?.code !== "ESRCH") throw error;
  }
}

function alive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

/**
 * Every line the stand-in harness has finished writing, which is one per time it was started. A
 * line still being written is not one yet (#2183): read early, it lacks the `--resume` at its end.
 */
function argvSeen(file) {
  try {
    return linesWritten(readFileSync(file, "utf8"));
  } catch {
    return [];
  }
}

const plane = aPlane();
const argvFile = join(plane, "argv.txt");
const claude = aClaude(`${plane}.programs`, argvFile);
const record = join(plane, ".charter", "app", "reopen.json");

/**
 * **On Linux, the chat's sandbox-only profile.** There every sandboxed Claude Code chat runs
 * inside purlis's wrap, on a profile this machine keeps for sandboxed chats only (ADR 0067 as
 * amended 2026-11-10), so the record names one, `scenario`, made in this run's machine store as
 * the store makes it; its program is the stand-in, found first on the app's `PATH`.
 */
const ON_A_SANDBOX_ONLY_PROFILE = process.platform === "linux";
if (ON_A_SANDBOX_ONLY_PROFILE) {
  const folder = join(DATA_HOME, "profiles", "scenario", "config");
  mkdirSync(folder, { recursive: true, mode: 0o700 });
  const store = join(CONFIG_HOME, "charter");
  mkdirSync(store, { recursive: true, mode: 0o700 });
  writeFileSync(
    join(store, "profiles.json"),
    JSON.stringify({
      version: 1,
      profiles: [
        {
          name: "scenario",
          harness: "claude",
          title: "scenario",
          folders: { config: folder },
          sandbox_only: true,
        },
      ],
    }) + "\n",
    { mode: 0o600 },
  );
}
/** When the test says the record was written. Nothing asserts on it; it is there because a
 *  record nobody can date is one nobody can debug. */
const STAMPED = Math.floor(Date.now() / 1000) - 60;

// A record as the app itself writes one, holding one chat under a conversation — and one tab
// that holds a view rather than a chat (ADR 0043, as amended), beside it.
mkdirSync(join(plane, ".charter", "app"), { recursive: true });
writeFileSync(
  record,
  JSON.stringify(
    {
      version: 1,
      at: STAMPED,
      chats: [
        {
          program: claude,
          args: [],
          cwd: plane,
          ...(ON_A_SANDBOX_ONLY_PROFILE ? { profile: "scenario" } : {}),
          name: "ide.7",
          resume: CONVERSATION,
          active: true,
        },
      ],
      views: [{ view: "persona", key: "steward", title: "steward", at: 1 }],
    },
    null,
    2,
  ),
);

console.log(`a plane at ${plane}`);

const first = await theAppRuns(
  "the first launch",
  plane,
  () => argvSeen(argvFile).length >= 1,
  pressing("Reopen all sessions", argvFile),
);
check(
  "an ordinary relaunch does not say it followed an update",
  first.answered?.said !== undefined && !first.answered.said.includes("install an update"),
  `the question said: ${JSON.stringify(first.answered?.said)}`,
);
check(
  "nothing starts while the launch's question is up",
  first.answered?.startedWhileAsking === 0,
  `${first.answered?.startedWhileAsking} chat(s) had started before the answer`,
);
check(
  "the app starts the chat its record holds, once the operator reopens all",
  first.ok,
  first.ok ? "" : `the app said:\n${first.output}`,
);
const started = argvSeen(argvFile);
check(
  "it is started as a resume of the conversation that was recorded",
  started[0]?.includes(`--resume ${CONVERSATION}`),
  `it was given: ${JSON.stringify(started[0] ?? "")}`,
);
check(
  "and under the name the chat had",
  started[0]?.includes("--name ide.7"),
  `it was given: ${JSON.stringify(started[0] ?? "")}`,
);

// The record a launch leaves behind is what the next launch reads, so it has to still hold
// the chat and its conversation. Asserted on content, never on the file's timestamp: a
// window that has loaded reports which chat is in front, and that is a change the app
// rightly writes — so whether the stamp moved depends on how far the UI got, which is not
// something this test should be pinning.
//
// (That the app writes the record when something changes is `chats.rs`'s own tests, where
// the change can be made directly. Nothing here can click.)
const written = JSON.parse(readFileSync(record, "utf8"));
check(
  "the record still holds the chat, so the next launch has something to read",
  written.chats?.length === 1 && written.chats[0]?.name === "ide.7",
  `the record holds ${JSON.stringify(written.chats?.map((c) => c.name))}`,
);
check(
  "and kept the conversation, so the chat can be resumed again",
  written.chats?.[0]?.resume === CONVERSATION,
  `the record says ${JSON.stringify(written.chats?.[0]?.resume)}`,
);

// A view tab starts nothing, so nothing above could see it come back. What a relaunch owes it is
// that the launch neither drops it on the way in nor writes it out of the record on the way out:
// the core holds what the record put back until the window says otherwise, and a window that
// loaded said the same tabs back.
check(
  "the record still holds the view tab, so the next launch puts that back too",
  written.views?.some((view) => view.view === "persona" && view.key === "steward") === true,
  `the record holds ${JSON.stringify(written.views)}`,
);

// The second launch reads what the first one wrote, not what this script hand-wrote.
const second = await theAppRuns(
  "the second launch, reading what the first wrote",
  plane,
  () => argvSeen(argvFile).length >= 2,
  pressing("Reopen all sessions", argvFile, 0),
);
check(
  "a second launch brings the chat back again",
  second.ok,
  second.ok ? "" : `the app said:\n${second.output}`,
);
check(
  "and runs it in the session host, the one place a chat runs",
  second.output.includes("chats run in the session host on this launch"),
  second.ok ? "the launch never said where its chats run" : "",
);
check(
  "still as a resume of the same conversation",
  argvSeen(argvFile)[1]?.includes(`--resume ${CONVERSATION}`),
  `it was given: ${JSON.stringify(argvSeen(argvFile)[1] ?? "")}`,
);

// The other answer. Nothing is started, and the record is cleared of what it held — but keeps
// the numbers it has dealt, so no later chat inherits a closed one's workspace (charter-app#90).
//
// The counter is set by hand first, because nothing above spends a number that the record would
// carry: the chat this script wrote has none, so the app deals it one and may not write that
// down until something changes.
const DEALT = 7;
writeFileSync(
  record,
  JSON.stringify({ ...JSON.parse(readFileSync(record, "utf8")), dealt: DEALT }),
);
const before = argvSeen(argvFile).length;
const recordCleared = () => {
  try {
    const now = JSON.parse(readFileSync(record, "utf8"));
    return (now.chats?.length ?? 0) === 0 && (now.views?.length ?? 0) === 0;
  } catch {
    return false;
  }
};
const third = await theAppRuns(
  "the third launch, answered Start fresh",
  plane,
  recordCleared,
  pressing("Start fresh", argvFile, 0),
);
check("start fresh clears the record", third.ok, third.ok ? "" : `the app said:\n${third.output}`);
check(
  "and starts no chat",
  argvSeen(argvFile).length === before,
  `the stand-in harness was started ${argvSeen(argvFile).length - before} more time(s)`,
);
const cleared = JSON.parse(readFileSync(record, "utf8"));
check(
  "and keeps the numbers already dealt",
  cleared.dealt >= DEALT,
  `the record says dealt ${JSON.stringify(cleared.dealt)}`,
);

// The launch a Restart to update restarts into. The restart wrote the record with the flag and
// left its word beside the machine store (`Planes::let_go_of_all_to_update`); both are written
// here the way it writes them, because the restart itself needs a real installed update.
const RESTARTED = join(CONFIG_HOME, "charter", "restarted-to-update");
writeFileSync(
  record,
  JSON.stringify(
    {
      version: 1,
      at: STAMPED,
      chats: [
        {
          program: claude,
          args: [],
          cwd: plane,
          ...(ON_A_SANDBOX_ONLY_PROFILE ? { profile: "scenario" } : {}),
          name: "ide.7",
          resume: CONVERSATION,
          active: true,
        },
      ],
      relaunch_after_update: true,
    },
    null,
    2,
  ),
);
mkdirSync(join(CONFIG_HOME, "charter"), { recursive: true, mode: 0o700 });
writeFileSync(RESTARTED, "");
const beforeRestart = argvSeen(argvFile).length;
const fourth = await theAppRuns(
  "the fourth launch, after a restart to update",
  plane,
  () => argvSeen(argvFile).length > beforeRestart,
  pressing("Reopen all sessions", argvFile, 0),
);
check(
  "the launch after a restart to update says why it is asking",
  fourth.answered?.said?.includes("purlis restarted to install an update.") === true,
  `the question said: ${JSON.stringify(fourth.answered?.said)}`,
);
check(
  "with Reopen all as the answer in front",
  fourth.answered?.focused === "Reopen all sessions",
  `the keyboard was on ${JSON.stringify(fourth.answered?.focused)}`,
);
check(
  "and Reopen all resumes the chat the restart recorded",
  fourth.ok && argvSeen(argvFile).at(-1)?.includes(`--resume ${CONVERSATION}`),
  fourth.ok ? `it was given: ${JSON.stringify(argvSeen(argvFile).at(-1) ?? "")}` : fourth.output,
);
// The word is taken in `setup`, before the question this launch answered is asked, so a launch
// that came up has spent it already: nothing to wait for. One that never reached `setup` never
// read it, and the checks above say why (#8344).
check(
  "and the word of the restart is spent, so no later launch says it again",
  !existsSync(RESTARTED),
  fourth.ok
    ? `${RESTARTED} is still there`
    : `${RESTARTED} is still there: this launch never reached setup, where the word is taken`,
);
rmSync(RESTARTED, { force: true });

// A chat the Skill studio started for test-design's outcome evals (#5248), as the app records
// one (`chats[].studio`, docs/plane-format.md): the relaunch brings it back linked to its job.
const STUDIO = {
  job: "outcome-evals",
  skill: "test-design",
  at: "project",
  started: "2026-11-04T17:31:00Z",
};
writeFileSync(
  record,
  JSON.stringify(
    {
      version: 1,
      at: STAMPED,
      chats: [
        {
          program: claude,
          args: [],
          cwd: plane,
          ...(ON_A_SANDBOX_ONLY_PROFILE ? { profile: "scenario" } : {}),
          name: "ide.8",
          resume: CONVERSATION,
          active: true,
          studio: STUDIO,
        },
      ],
    },
    null,
    2,
  ),
);
const beforeStudio = argvSeen(argvFile).length;
const fifth = await theAppRuns(
  "the fifth launch, with a chat the Skill studio started",
  plane,
  () => argvSeen(argvFile).length > beforeStudio,
  pressing("Reopen all sessions", argvFile, 0, {
    selector: '[data-testid="pane-studio"]',
    wanted: "test-design · writing outcome evals",
  }),
  { PURLIS_SKILL_STUDIO: "1" },
);
check(
  "a studio chat comes back on its conversation",
  fifth.ok && argvSeen(argvFile).at(-1)?.includes(`--resume ${CONVERSATION}`),
  fifth.ok ? `it was given: ${JSON.stringify(argvSeen(argvFile).at(-1) ?? "")}` : fifth.output,
);
check(
  "and its pane foot names its skill and its job, as before the relaunch",
  fifth.answered?.read?.includes("test-design · writing outcome evals") === true,
  `its foot said: ${JSON.stringify(fifth.answered?.read)}`,
);
const studioKept = JSON.parse(readFileSync(record, "utf8")).chats?.[0]?.studio;
check(
  "and the record the app wrote again still holds the link, with when it started",
  studioKept?.job === STUDIO.job &&
    studioKept?.skill === STUDIO.skill &&
    studioKept?.at === STUDIO.at &&
    studioKept?.started === STUDIO.started,
  `the record holds ${JSON.stringify(studioKept)}`,
);

// A chat the person hibernated, in front as they quit, beside a hot chat whose background shell
// the quit ended (SC-4e, #7634): the relaunch gives the hibernated one no reopen, visible or not,
// and keeps its mark for the launch after; the hot one reopens on its conversation, told what
// the restart ended (its wake line, ADR 0068 as amended 2026-11-08).
const ASLEEP = "11111111-2222-4333-8444-555555555509";
const HOT = "11111111-2222-4333-8444-555555555510";
/** How many times the stand-in was started on `conversation`. */
const startsOn = (conversation) =>
  argvSeen(argvFile).filter((line) => line.includes(`--resume ${conversation}`)).length;
const aChatOf = (name, conversation, more) => ({
  program: claude,
  args: [],
  cwd: plane,
  ...(ON_A_SANDBOX_ONLY_PROFILE ? { profile: "scenario" } : {}),
  name,
  resume: conversation,
  ...more,
});
writeFileSync(
  record,
  JSON.stringify(
    {
      version: 1,
      at: STAMPED,
      chats: [
        aChatOf("ide.9", ASLEEP, {
          active: true,
          hibernated: { cause: "operator", at: STAMPED },
        }),
        aChatOf("ide.10", HOT, { own_work: { shells: 1 } }),
      ],
    },
    null,
    2,
  ),
);
const sixth = await theAppRuns(
  "the sixth launch, with a hibernated chat beside a hot one",
  plane,
  // Held three seconds once the hot chat is back, so a start of the hibernated one is seen.
  (() => {
    let back;
    return () => {
      if (startsOn(HOT) < 1) return false;
      back ??= Date.now();
      return Date.now() - back >= 3_000;
    };
  })(),
  pressing("Reopen all sessions", argvFile, 0),
);
check(
  "the hot chat reopens on its conversation beside a hibernated one",
  sixth.ok && startsOn(HOT) === 1,
  sixth.ok ? `it was started ${startsOn(HOT)} time(s)` : sixth.output,
);
// A first message reaches a chat on a profile alone, which this record's chats are on Linux.
if (ON_A_SANDBOX_ONLY_PROFILE) {
  check(
    "told that the restart ended its background shell",
    readFileSync(argvFile, "utf8").includes("1 background shell"),
    `it was given: ${JSON.stringify(argvSeen(argvFile).at(-1) ?? "")}`,
  );
}
check(
  "and the hibernated chat, in front, is given no reopen",
  startsOn(ASLEEP) === 0,
  `it was started ${startsOn(ASLEEP)} time(s)`,
);
const asleepKept = JSON.parse(readFileSync(record, "utf8")).chats ?? [];
check(
  "and the record the app wrote again still holds it hibernated, and the hot one not",
  asleepKept.find((chat) => chat.resume === ASLEEP)?.hibernated?.cause === "operator" &&
    asleepKept.find((chat) => chat.resume === HOT)?.hibernated === undefined,
  `the record holds ${JSON.stringify(asleepKept.map((chat) => [chat.name, chat.hibernated]))}`,
);

// Old tabs of Settings in the record (#9998, spec #9987 stories 82 and 83): Settings covers the
// window since #10011 and is never a tab, so none comes back. A pinned one in front of its strip,
// the legacy keys (the Project settings page's empty key, the Preferences tab), and a tab window
// that held only Settings, beside a chat and the Saving view, which stay. The strip keeps a tab
// in front, and no empty window is made for the tab window.
const SETTINGS_CHAT = "11111111-2222-4333-8444-555555555511";
const aViewOf = (view, key, title) => ({ view: { view, key, title } });
writeFileSync(
  record,
  JSON.stringify(
    {
      version: 1,
      at: STAMPED,
      chats: [aChatOf("ide.11", SETTINGS_CHAT, { number: 11, active: true })],
      tabs: [
        {
          workspace: "",
          pinned: true,
          front: true,
          tree: aViewOf("settings", "project", "Settings"),
        },
        { workspace: "", tree: { chat: 11 } },
        { workspace: "", tree: aViewOf("saving", "", "Saving") },
        { workspace: "", tree: aViewOf("settings", "you", "Settings") },
        { workspace: "", tree: aViewOf("settings", "", "Project settings") },
        { workspace: "", tree: aViewOf("preferences", "", "Preferences") },
        { workspace: "", window: 1, front: true, tree: aViewOf("settings", "you", "Settings") },
      ],
      strip: "",
    },
    null,
    2,
  ),
);

/** One element's property, by the W3C call that reads it whether or not it is shown. */
const propertyOf = (port, session, element, name) =>
  webdriver(port, "GET", `/session/${session}/element/${idOf(element)}/property/${name}`);

/**
 * What the window put back: each tab's name on the strip, the one in front, the windows there
 * are, and whether Settings covers the window. Read once the Saving tab is drawn, and again
 * after a while, so a tab window made a moment later is counted too.
 */
async function whatCameBack(port, session, until, steps) {
  const strip = async () => {
    const tabs = await webdriver(port, "POST", `/session/${session}/elements`, {
      using: "css selector",
      value: '[data-strip="Tabs"] [role="tab"]',
    });
    const read = [];
    for (const tab of tabs) {
      const [name] = await webdriver(
        port,
        "POST",
        `/session/${session}/element/${idOf(tab)}/elements`,
        {
          using: "css selector",
          value: ".tab-name",
        },
      );
      read.push({
        name:
          name === undefined ? "" : String(await propertyOf(port, session, name, "textContent")),
        front:
          (await webdriver(
            port,
            "GET",
            `/session/${session}/element/${idOf(tab)}/attribute/aria-selected`,
          )) === "true",
      });
    }
    return read;
  };
  steps.step("waiting for the strip to put the Saving tab back");
  let tabs = [];
  while (Date.now() < until && !tabs.some((tab) => tab.name === "Saving")) {
    tabs = await strip().catch(() => []);
    if (!tabs.some((tab) => tab.name === "Saving"))
      await new Promise((tick) => setTimeout(tick, 250));
  }
  steps.step("holding, for a tab window made late");
  await new Promise((tick) => setTimeout(tick, 3_000));
  tabs = await strip();
  const windows = await webdriver(port, "GET", `/session/${session}/window/handles`);
  const covers = await webdriver(port, "POST", `/session/${session}/elements`, {
    using: "css selector",
    value: "[data-settings-cover]",
  });
  return { tabs, windows, settings: covers.length > 0 };
}

const seventh = await theAppRuns(
  "the seventh launch, with old tabs of Settings in the record",
  plane,
  () => startsOn(SETTINGS_CHAT) >= 1,
  pressing("Reopen all sessions", argvFile, 0, whatCameBack),
);
const cameBack = seventh.answered?.read;
check(
  "a launch with old tabs of Settings in its record comes up and reopens its chat",
  seventh.ok && startsOn(SETTINGS_CHAT) >= 1,
  seventh.ok ? `it was started ${startsOn(SETTINGS_CHAT)} time(s)` : seventh.output,
);
check(
  "and puts back no tab of Settings, pinned or not, under any of its old keys",
  cameBack !== undefined &&
    !cameBack.tabs.some((tab) => /^(Settings|Project settings|Preferences)\b/.test(tab.name)),
  `the strip holds ${JSON.stringify(cameBack?.tabs)}`,
);
check(
  "and keeps the Saving tab beside the chat",
  cameBack?.tabs.some((tab) => tab.name === "Saving") === true && cameBack.tabs.length >= 2,
  `the strip holds ${JSON.stringify(cameBack?.tabs)}`,
);
check(
  "and the strip whose front tab was one of Settings has another tab in front, never none",
  cameBack?.tabs.filter((tab) => tab.front).length === 1,
  `the strip holds ${JSON.stringify(cameBack?.tabs)}`,
);
check(
  "and makes no window for the tab window that held only Settings",
  cameBack?.windows.length === 1,
  `the windows are ${JSON.stringify(cameBack?.windows)}`,
);
check(
  "and Settings does not come back either",
  cameBack?.settings === false,
  `Settings ${cameBack?.settings ? "covers" : "does not cover"} the window`,
);

console.log(failures.length === 0 ? "\nall good" : `\n${failures.length} failed`);
finish(failures.length === 0 ? 0 : 1);
