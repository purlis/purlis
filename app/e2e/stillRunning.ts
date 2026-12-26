// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { browser } from "@wdio/globals";
import { harnessesRunning } from "./processes.js";
import { runningIn } from "./running.js";
import { bringChatForward, type Started } from "./started.js";
import { ask } from "./switching.js";

/**
 * **Whether the chats a spec started are all still running**, and what each one that is not left
 * behind (#10593). The scale run's chat-events chats ended as they started on every night from
 * 2026-11-10, and all the run said was that no chat event came: neither what a chat's program
 * wrote nor how it exited was kept anywhere.
 */

/** A chat that is not running: its number, how its run ended, and what its pane shows. */
export interface Dead {
  session: number;
  exit: string;
  text: string;
}

/** The rows of a chat's Chat log this reads (`ChatLogRow` in `bindings.ts`). */
type LogRow = { kind: string; state?: string; cause?: string; code?: number | null };

/** The most of a dead pane's text a failure carries: its end, where a program says why. */
const TEXT_MOST = 2000;

/** How the last run in a chat's log ended, in words, or that the log holds no end. */
export function exitSaid(rows: readonly LogRow[]): string {
  const ended = rows.filter((row) => row.kind === "ended").at(-1);
  if (ended === undefined) return "its log holds no end";
  const code = typeof ended.code === "number" ? `exit code ${ended.code}` : "no exit code";
  return `${ended.state ?? "ended"} (${ended.cause ?? "no cause"}), ${code}`;
}

/**
 * What to fail with when `dead` of the `started` chats are not running, or fewer than `started`
 * fake harnesses are, or `undefined` when every one runs.
 */
export function notRunningSaid(
  started: number,
  harnesses: number,
  dead: readonly Dead[],
): string | undefined {
  if (dead.length === 0 && harnesses >= started) return undefined;
  return [
    `${started - dead.length} of ${started} chats are running, on ${harnesses} fake harnesses`,
    ...dead.map(({ session, exit, text }) => {
      const shown = text.trim();
      return `chat ${session}: ${exit}; its pane shows ${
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

/** Fails with each dead chat's exit and pane text unless every one of `started` is running. */
export async function everyChatRuns(started: readonly Started[]): Promise<void> {
  const harnesses = harnessesRunning();
  const dead: Dead[] = [];
  for (const { plane, session } of started) {
    if ((await runningIn(plane)).includes(session)) continue;
    const exit = await ask<{ rows: LogRow[] }>("chat_log", { plane, session })
      .then((log) => exitSaid(log.rows))
      .catch((trouble: unknown) => `its log could not be read: ${String(trouble)}`);
    dead.push({ session, exit, text: await paneText(session) });
  }
  const said = notRunningSaid(started.length, harnesses, dead);
  if (said !== undefined) throw new Error(said);
}
