// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A story page that stops answering says where it is** (#10979). A page whose thread is blocked
 * runs no timer, so neither the story's own limit nor anything else in it can speak: the run went
 * silent until `tools/story-failures.mjs` ended it, and nothing said what the page was doing. So
 * each Chromium page is asked for an answer from outside, over its debugger, and one that gives
 * none has its stack taken and printed. A page that answers but has stopped drawing is told apart:
 * a wait for its next frame never ends either.
 *
 * It ends nothing and fails nothing: the silence limit does. The debugger is attached before the
 * first story, because a blocked page can be paused but no longer attached to. WebKit has none.
 */

/** What of a page's debugger session is used: Playwright's `CDPSession`, or a test's own. */
export interface PageDebugger {
  send(
    method: "Debugger.enable" | "Debugger.pause" | "Debugger.resume" | "Runtime.evaluate",
    params?: { expression: string },
  ): Promise<unknown>;
  on(event: "Debugger.paused", heard: (event: { callFrames: CallFrame[] }) => void): unknown;
}

interface CallFrame {
  functionName: string;
  url: string;
  location: { lineNumber: number; columnNumber?: number };
}

/** How often a page is asked, in ms. */
export const ASKED_EVERY = 10_000;
/** How long a page may take to answer, or go without drawing, in ms: twice a story's own limit. */
export const STUCK_AFTER = 30_000;
/** How many stacks are taken of a stuck page, so a loop is told from one long call. */
export const STACKS = 5;
/** How long each stack is waited for, and how far apart they are, in ms. */
const STACK_WITHIN = 5_000;
const STACKS_APART = 1_000;

/** Asked of the page: how long ago it last drew a frame, in ms. */
const LAST_FRAME = `(() => {
  const at = (globalThis.__purlisLastFrame ??= { ms: performance.now() });
  requestAnimationFrame(() => { at.ms = performance.now(); });
  return Math.round(performance.now() - at.ms);
})()`;

const wait = (ms: number) =>
  new Promise<undefined>((done) => setTimeout(() => done(undefined), ms));

const asLines = (frames: CallFrame[]) =>
  frames
    .slice(0, 60)
    .map(({ functionName, url, location }) => {
      const file = url.replace(/^\w+:\/\/[^/]*/, "").replace(/\?.*$/, "");
      return `    at ${functionName || "(anonymous)"} (${file}:${location.lineNumber + 1}:${(location.columnNumber ?? 0) + 1})`;
    })
    .join("\n");

/**
 * **Watches one page until it closes.** `where` names what the page is on; `say` prints a line.
 */
export async function watchForStuck(
  page: PageDebugger,
  where: () => string,
  say: (line: string) => void,
): Promise<void> {
  let took: ((stack: string) => void) | undefined;
  // Whatever pauses the page, it goes on at once: a pause asked for of a page inside the browser's
  // own code lands only when its script runs again, which may be long after it was waited for.
  page.on("Debugger.paused", ({ callFrames }) => {
    took?.(asLines(callFrames));
    page.send("Debugger.resume").catch(() => undefined);
  });
  const stack = async () => {
    const taken = new Promise<string>((done) => (took = done));
    page.send("Debugger.pause").catch(() => undefined);
    const got = await Promise.race([taken, wait(STACK_WITHIN)]);
    took = undefined;
    return got ?? "    no script ran: the page is inside the browser's own code";
  };
  try {
    await page.send("Debugger.enable");
    let still = false;
    for (;;) {
      const asked = Date.now();
      let blocked = false;
      const answer = page.send("Runtime.evaluate", { expression: LAST_FRAME });
      // Handled here too, for a page that closes while its stacks are taken.
      answer.catch(() => undefined);
      if ((await Promise.race([answer.then(() => true), wait(STUCK_AFTER)])) === undefined) {
        blocked = true;
        say(`${where()}: the page has not answered for ${STUCK_AFTER / 1000} s. Its stack:`);
        for (let nth = 1; nth <= STACKS; nth += 1) {
          say(`  ${nth} of ${STACKS}\n${await stack()}`);
          await wait(STACKS_APART);
        }
        await answer;
        say(
          `${where()}: the page answers again, after ${Math.round((Date.now() - asked) / 1000)} s`,
        );
      }
      const { result } = (await answer) as { result: { value?: number } };
      // A page that was blocked drew nothing meanwhile, which has been said.
      const undrawn = !blocked && (result.value ?? 0) > STUCK_AFTER;
      if (undrawn && !still)
        say(`${where()}: the page answers, but has drawn no frame for ${STUCK_AFTER / 1000} s`);
      still = undrawn;
      await wait(ASKED_EVERY);
    }
  } catch {
    // The page closed: there is nothing left to watch.
  }
}
