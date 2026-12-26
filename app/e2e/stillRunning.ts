// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { browser } from "@wdio/globals";
import { harnessesRunning } from "./processes.js";
import { runningIn } from "./running.js";
import { bringChatForward, type Started } from "./started.js";
import { ask } from "./switching.js";

/**
 * **Whether the chats a spec started all run their harness**, and what each one shows if not
 * (#10593). The scale run's chat-events chats ran no harness on Linux on every night from
 * 2026-11-10, and all the run said was that no chat event came: neither what a chat's program
 * wrote nor how it exited was kept anywhere.
 */

/** A look at a chat: whether the app says it runs, how its run ended, and what its pane shows. */
export interface Look {
  session: number;
  running: boolean;
  exit: string;
  text: string;
}

/** The rows of a chat's Chat log this reads (`ChatLogRow` in `bindings.ts`). */
type LogRow = { kind: string; state?: string; cause?: string; code?: number | null };

/** The most of a pane's text a failure carries: its end, where a program says why. */
const TEXT_MOST = 2000;

/** How the last run in a chat's log ended, in words, or that the log holds no end. */
export function exitSaid(rows: readonly LogRow[]): string {
  const ended = rows.filter((row) => row.kind === "ended").at(-1);
  if (ended === undefined) return "its log holds no end";
  const code = typeof ended.code === "number" ? `exit code ${ended.code}` : "no exit code";
  return `${ended.state ?? "ended"} (${ended.cause ?? "no cause"}), ${code}`;
}

/**
 * What to fail with when a chat of `looks` is not running, or fewer fake harnesses are than
 * chats. Every chat is in it, the ones the app says run too: on Linux all ten did, with no
 * harness in any of them, and only their panes could say why.
 */
export function notRunningSaid(harnesses: number, looks: readonly Look[]): string {
  const running = looks.filter((look) => look.running).length;
  return [
    `${running} of ${looks.length} chats are running, on ${harnesses} fake harnesses`,
    ...looks.map(({ session, running: runs, exit, text }) => {
      const shown = text.trim();
      return `chat ${session}: ${runs ? "running" : "not running"}, ${exit}; its pane shows ${
        shown === "" ? "nothing" : `:\n${shown.slice(-TEXT_MOST)}`
      }`;
    }),
  ].join("\n");
}

/** What chat `session`'s pane shows, brought forward first; why it could not be read, if not. */
async function paneText(session: number): Promise<string> {
  const read = () =>
    browser.execute((n: number) => {
      const pane = document.querySelector(`[data-testid="pane"][data-session="${n}"]`);
      return [...(pane?.querySelector(".xterm-rows")?.children ?? [])]
        .map((row) => (row.textContent ?? "").trimEnd())
        .join("\n");
    }, session);
  try {
    await bringChatForward(session);
    // Drawn a frame or more after it is in front; a pane that stays empty is an answer too.
    await browser
      .waitUntil(async () => (await read()).trim() !== "", { timeout: 3_000, interval: 200 })
      .catch(() => undefined);
    return await read();
  } catch (trouble) {
    return `(could not be read: ${String(trouble)})`;
  }
}

/** Whether the app says a chat runs, how its run ended by its Chat log, and what its pane shows. */
export async function lookAt({ plane, session }: Started): Promise<Look> {
  const running = (await runningIn(plane)).includes(session);
  const exit = await ask<{ rows: LogRow[] }>("chat_log", { plane, session })
    .then((log) => exitSaid(log.rows))
    .catch((trouble: unknown) => `its log could not be read: ${String(trouble)}`);
  return { session, running, exit, text: await paneText(session) };
}

/** Fails with each chat's exit and pane text unless every one of `started` runs its harness. */
export async function everyChatRuns(started: readonly Started[]): Promise<void> {
  const harnesses = harnessesRunning();
  let running = 0;
  for (const { plane, session } of started) {
    if ((await runningIn(plane)).includes(session)) running += 1;
  }
  if (running === started.length && harnesses >= started.length) return;
  const looks: Look[] = [];
  for (const chat of started) looks.push(await lookAt(chat));
  throw new Error(notRunningSaid(harnesses, looks));
}
