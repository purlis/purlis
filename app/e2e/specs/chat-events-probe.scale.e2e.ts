// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// TEMPORARY-10593: removed before review, with its lines in `wdio.scale.conf.ts`.

import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import process from "node:process";
import { browser } from "@wdio/globals";
import { sleep } from "../bench/window.js";
import { built, singleQuoted, THE_RUNS_TREE, theProfilesWrapper } from "../harness.js";
import { nextLoad, writeBenchShell } from "../load.js";
import { harnessesRunningCheaply, logLine, PS_MAX_BUFFER } from "../processes.js";
import { projectInFront } from "../running.js";
import { endChatById, startAChat } from "../started.js";
import { lookAt } from "../stillRunning.js";
import { writtenWhole } from "../writtenWhole.js";

/**
 * One chat per variant, each differing from `as-is` in one thing, started one after another and
 * looked at after the five seconds the real spec waits. `as-is` runs first and last, so a
 * difference between variants is not the order they ran in.
 */

const HARNESS = built("fake-harness");
const layout = process.env.PROBE_10593 ?? "unnamed";

const TICK_HOOK = [
  `printf '{"session_id":"%s","hook_event_name":"PreToolUse","tool_name":"Read",` +
    `"tool_input":{"file_path":"%s/scale-read-%s.md"}}'`,
  '"$CLAUDE_CODE_SESSION_ID" "$PWD" "$FAKE_HARNESS_TICK"',
  `| CLAUDE_PID=$PPID ${singleQuoted(built("charter"))} hook pretooluse >/dev/null`,
].join(" ");
const STREAM = ["--synthetic", "4096", "--loops", "1000000", "--interval-ms", "20"];
const FULL = [...STREAM, "--tick-ms", "250", "--tick-hook", TICK_HOOK];

const words = (args: string[]) => args.map(singleQuoted).join(" ");

/** The bench's script and load as the real spec has them; answers the script's path. */
function asIs(load = FULL): string {
  const shell = writeBenchShell(HARNESS);
  nextLoad(load);
  return shell;
}

/**
 * The script saying what it sees before it runs the same load, then how the harness ended, and
 * staying. The harness is its child here and not exec'd, so a signal shows as 128 and more.
 */
function traced(shell: string): void {
  const load = join(shell, "..", "load");
  writtenWhole(
    shell,
    [
      "#!/bin/sh",
      `NOTES="$PWD/probe-10593-trace"`,
      `say() { printf '%s\\r\\n' "$*"; printf '%s\\n' "$*" >> "$NOTES"; }`,
      `say "reached the script; cwd $PWD; TMPDIR \${TMPDIR:-unset}"`,
      `say "load: $(ls -l ${singleQuoted(load)} 2>&1)"`,
      `say "load bytes: $(cat ${singleQuoted(load)} 2>&1 | wc -c)"`,
      `say "harness: $(ls -l ${singleQuoted(HARNESS)} 2>&1)"`,
      `say "harness --version: $(${singleQuoted(HARNESS)} --version 2>&1; echo "exit $?")"`,
      `say "hook program: $(ls -lL ${singleQuoted(built("charter"))} 2>&1)"`,
      `eval "${singleQuoted(HARNESS)} $(cat ${singleQuoted(load)})" 2> "$NOTES.stderr"`,
      `say "harness ended: $?; stderr: $(cat "$NOTES.stderr" 2>&1)"`,
      "exec cat",
      "",
    ].join("\n"),
    0o755,
  );
}

/** The profile's program made to run a copy of the script inside the run's tree. */
function inTheRunsTree(plane: string, shell: string): void {
  const where = join(THE_RUNS_TREE, "shells");
  mkdirSync(where, { recursive: true });
  const copy = join(where, "bench-harness-as-a-shell");
  writtenWhole(copy, readFileSync(shell, "utf8"), 0o755);
  const wrapper = theProfilesWrapper(plane);
  const text = readFileSync(wrapper, "utf8");
  const moved = text.replace(JSON.stringify(shell), JSON.stringify(copy));
  if (moved === text) throw new Error(`${wrapper} does not name ${shell}`);
  writtenWhole(wrapper, moved, 0o755);
}

const VARIANTS: { name: string; prepare: (plane: string) => void }[] = [
  { name: "as-is", prepare: () => void asIs() },
  { name: "traced", prepare: () => traced(asIs()) },
  {
    // H1: the load file is never read.
    name: "arguments-in-the-script",
    prepare: () =>
      writtenWhole(
        asIs(),
        ["#!/bin/sh", `exec ${singleQuoted(HARNESS)} ${words(FULL)}`, ""].join("\n"),
        0o755,
      ),
  },
  // H2: no tick hook; then no endless output either, as the passing run's harness.
  { name: "no-tick-hook", prepare: () => void asIs(STREAM) },
  {
    name: "short-and-interactive",
    prepare: () => void asIs(["--synthetic", "4096", "--interactive"]),
  },
  // H4: the script where the passing run keeps its own.
  { name: "script-in-the-runs-tree", prepare: (plane) => inTheRunsTree(plane, asIs()) },
  { name: "as-is-again", prepare: () => void asIs() },
];

/** What a program answers, or why it did not. */
function answerOf(program: string, args: string[]): string {
  try {
    return execFileSync(program, args, {
      encoding: "utf8",
      timeout: 20_000,
      maxBuffer: PS_MAX_BUFFER,
    });
  } catch (trouble) {
    return `(${program}: ${String(trouble)})`;
  }
}

/**
 * What started in the last `seconds`, with its state and what it waits on in the kernel: where in
 * the chain from the wrap to the harness a chat stands. A wrap's arguments are cut: they hold
 * its whole profile.
 */
function startedLately(seconds: number): string[] {
  return answerOf("ps", ["-A", "-ww", "-o", "etimes=,pid=,ppid=,stat=,wchan:24=,comm=,args="])
    .split("\n")
    .filter((line) => Number.parseInt(line, 10) <= seconds)
    .map((line) => line.trim().slice(0, 300));
}

describe(`TEMPORARY-10593: why a chat runs no harness, run tree in ${layout}`, () => {
  it("starts one chat per variant and says what became of each", async () => {
    await browser.waitUntil(async () => browser.execute(() => Boolean(window.charterBench)), {
      timeout: 60_000,
      timeoutMsg: "the window has no benchmark seam",
    });
    const plane = await projectInFront();
    const wrapper = readFileSync(theProfilesWrapper(plane), "utf8");
    await browser.execute(() => {
      const counted = { told: 0 };
      (window as unknown as { probeChatEvents: typeof counted }).probeChatEvents = counted;
      void window.__TAURI__.event.listen("chat-events", (event) => {
        counted.told += (event.payload as { events: unknown[] }).events.length;
      });
    });
    const told = () =>
      browser.execute(
        () => (window as unknown as { probeChatEvents: { told: number } }).probeChatEvents.told,
      );
    const notStarted: string[] = [];
    for (const { name, prepare } of VARIANTS) {
      let found: Record<string, unknown>;
      try {
        writtenWhole(theProfilesWrapper(plane), wrapper, 0o755);
        prepare(plane);
        const started = await startAChat();
        // A harness that came and went is another answer than one that never came.
        let looksWithAHarness = 0;
        const toldBefore = await told();
        const early = startedLately(3);
        for (let look = 0; look < 20; look++) {
          if (harnessesRunningCheaply() > 0) looksWithAHarness += 1;
          await sleep(250);
        }
        const harnesses = harnessesRunningCheaply();
        const processes = { early, late: startedLately(12) };
        const chatEvents = (await told()) - toldBefore;
        found = { harnesses, looksWithAHarness, chatEvents, ...(await lookAt(started)), processes };
        await endChatById(started.session, plane);
      } catch (trouble) {
        found = { trouble: String(trouble) };
        notStarted.push(name);
      }
      console.log(`probe-10593 | ${layout} | ${name} | ${JSON.stringify(found)}`);
      logLine("probe-10593.jsonl", { layout, name, ...found });
    }
    // The sandbox's own refusals are the kernel's to say; the trace's file outlives its pane.
    const kernel = answerOf("sudo", ["-n", "dmesg", "--ctime"]).split("\n").slice(-60).join("\n");
    const trace = answerOf("find", [
      plane,
      "-name",
      "probe-10593-trace*",
      "-exec",
      "cat",
      "{}",
      "+",
    ]);
    console.log(`probe-10593 | ${layout} | trace |\n${trace}`);
    logLine("probe-10593.jsonl", { layout, name: "host", kernel, trace });
    // A probe that tried nothing is red, never a green that says nothing (run 51996556609).
    if (notStarted.length > 0) throw new Error(`no answer from: ${notStarted.join(", ")}`);
  });
});
