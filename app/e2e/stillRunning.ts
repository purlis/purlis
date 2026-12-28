// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { browser } from "@wdio/globals";
import { harnessesRunning } from "./processes.js";
import { bringChatForward, type Started } from "./started.js";
import { ask } from "./switching.js";

/**
 * **Whether the chats a spec started all run their harness**, and what each one shows if not
 * (#10593). The scale run's chat-events chats ran no harness on Linux on every night from
 * 2026-11-10, and all the run said was that no chat event came: neither what a chat's program
 * wrote nor how it exited was kept anywhere.
 */

/** A look at a chat: how its run ended, or nothing while it has not, and what its pane shows. */
export interface Look {
  session: number;
  exit: string | undefined;
  text: string;
}

/** The rows of a chat's Chat log this reads (`ChatLogRow` in `bindings.ts`). */
type LogRow = { kind: string; state?: string; cause?: string; code?: number | null };

/** The most of a pane's text a failure carries: its end, where a program says why. */
const TEXT_MOST = 2000;

/** How the newest run in a chat's log ended, in words; nothing where it has not ended. */
export function exitSaid(rows: readonly LogRow[]): string | undefined {
  const newest = rows.filter((row) => row.kind === "started" || row.kind === "ended").at(-1);
  if (newest?.kind !== "ended") return undefined;
  const code = typeof newest.code === "number" ? `exit code ${newest.code}` : "no exit code";
  return `${newest.state ?? "ended"} (${newest.cause ?? "no cause"}), ${code}`;
}

/** What to fail with when a chat of `looks` ended, or fewer fake harnesses run than chats. */
export function notRunningSaid(harnesses: number, looks: readonly Look[]): string {
  const ended = looks.filter((look) => look.exit !== undefined).length;
  return [
    `${ended} of ${looks.length} chats ended, and ${harnesses} fake harnesses run`,
    ...looks.map(({ session, exit, text }) => {
      const shown = text.trim();
      return `chat ${session}: ${exit ?? "its log holds no end"}; its pane shows ${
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

/** How a chat's newest run ended, by its Chat log. */
async function itsEnd({ plane, session }: Started): Promise<string | undefined> {
  try {
    return exitSaid((await ask<{ rows: LogRow[] }>("chat_log", { plane, session })).rows);
  } catch (trouble) {
    return `its log could not be read: ${String(trouble)}`;
  }
}

/** How a chat's newest run ended, if it has, and what its pane shows. */
export async function lookAt(chat: Started): Promise<Look> {
  return {
    session: chat.session,
    exit: await itsEnd(chat),
    text: await paneText(chat.session),
  };
}

/**
 * Fails with each chat's exit and pane text unless every one of `started` runs its harness.
 *
 * Judged by the chats' logs and the machine's harnesses, never by `running_sessions`: the app
 * keeps a chat there after its program ends, until the chat is closed.
 */
export async function everyChatRuns(started: readonly Started[]): Promise<void> {
  const harnesses = harnessesRunning();
  const ends: (string | undefined)[] = [];
  for (const chat of started) ends.push(await itsEnd(chat));
  if (harnesses >= started.length && ends.every((end) => end === undefined)) return;
  const looks: Look[] = [];
  for (const chat of started) looks.push(await lookAt(chat));
  throw new Error(notRunningSaid(harnesses, looks));
}
