// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { $, browser, expect } from "@wdio/globals";
import { choose } from "./acting.js";
import { openThePicker, pickAndStart } from "./opening.js";
import type { Runner } from "./poolrunner.js";
import { closeTheViewTabsOpenedSince, focusWorkspaceAt, tabNames, workspaceTabs } from "./reach.js";
import { leaveSettings } from "./settings.js";
import { endChatsStartedHere, startedBy, type Started } from "./started.js";

/**
 * **Chats on a pool, each running a command there** (Pool setup's specs): started as a person
 * starts them, typed to in their own terminal, and what the command wrote read back on the runner.
 * The chats run the stand-in `claude` of `pool-runner.Dockerfile`, which runs each line typed to it.
 */

/** The picker's Runs on choice (`StartChat.tsx`), by the select family's own parts. */
const RUNS_ON = '.start-chat-runs-on[data-scope="select"][data-part="root"]';
/** What the stand-in says once it takes a line, and after each line it ran. */
const TAKES_A_LINE = "ready for a line";
const RAN_IT = "ran it: exit 0";
/** A chat's start on a pool whose runner is up, over the fixtures' slow links. */
const STARTING = 120_000;

/** What chat `session`'s terminal shows. */
async function screenOf(session: number): Promise<string> {
  return browser.execute(
    (pane: string) =>
      (document.querySelector(`${pane} .xterm-rows`)?.textContent ?? "").replace(/\u00a0/g, " "),
    paneOf(session),
  );
}

const paneOf = (session: number) => `[data-testid="pane"][data-session="${session}"]`;

/** Waits until chat `session`'s terminal shows `words`. */
async function untilItShows(session: number, words: string): Promise<void> {
  await browser
    .waitUntil(async () => (await screenOf(session)).includes(words), {
      timeout: STARTING,
      interval: 250,
    })
    .catch(async () => {
      throw new Error(
        `chat ${session} never showed ${JSON.stringify(words)}; it shows: ${await screenOf(session)}`,
      );
    });
}

/** Opens the picker for a chat in a tab of its own, and sets its Runs on row to pool `pool`. */
async function pickThePool(pool: string): Promise<void> {
  await openThePicker();
  await choose(RUNS_ON, pool);
}

/**
 * Has chat `chat` write a file called `file` where it stands, then reads it on the runner: it
 * holds the name of the machine that wrote it, which is the runner's.
 */
async function runACommandIn(chat: Started, runner: Runner, file: string): Promise<void> {
  await untilItShows(chat.session, TAKES_A_LINE);
  // The terminal's own input, never `browser.keys`, which types each character twice.
  await $(`${paneOf(chat.session)} .xterm-helper-textarea`).addValue(`uname -n > ${file}\n`);
  await untilItShows(chat.session, RAN_IT);
  const [wroteIt, isIt] = runner
    .sh(
      `at=$(find / \\( -path /proc -o -path /sys \\) -prune -o -type f -name ${file} -print 2>/dev/null | head -n 1); ` +
        `if [ -n "$at" ]; then cat "$at"; else echo "no ${file} here"; fi; uname -n`,
    )
    .trim()
    .split("\n");
  expect(wroteIt).toBe(isIt);
}

/**
 * **Two chats at once on pool `pool`, each running a command there.** Each is started from the
 * picker, the first by `opening` where given: what opens the picker with the pool chosen. Both are
 * ended, whatever happened. In a workspace ({@link inTheFirstWorkspace}), since a chat at a
 * project's root runs on this machine.
 */
export async function twoChatsRunACommand(
  pool: string,
  runner: Runner,
  opening: () => Promise<void> = () => pickThePool(pool),
): Promise<void> {
  const chats: Started[] = [];
  try {
    for (const [which, opens] of [
      ["first", opening],
      ["second", () => pickThePool(pool)],
    ] as const) {
      const chat = await startedBy(
        async () => {
          await opens();
          await pickAndStart(STARTING);
        },
        `the ${which} chat on pool ${pool}`,
        STARTING,
      );
      chats.push(chat);
      await runACommandIn(chat, runner, `written-by-the-${which}`);
    }
  } finally {
    await endChatsStartedHere(chats);
  }
}

/**
 * Runs `work` with the project's first workspace in front. Whatever happened, the tabs it opened
 * there are closed and what was in front before is again.
 */
export async function inTheFirstWorkspace(work: () => Promise<void>): Promise<void> {
  const listed = await workspaceTabs();
  const was = listed.findIndex((one) => one.selected);
  // The project's root is listed first.
  if (listed.length < 2) throw new Error("this project has no workspace for a pool's chat");
  await focusWorkspaceAt(1);
  const wereOpen = await tabNames();
  try {
    await work();
  } finally {
    await leaveSettings();
    await closeTheViewTabsOpenedSince(wereOpen);
    if (was >= 0) await focusWorkspaceAt(was);
  }
}
