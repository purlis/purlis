// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { WebAndHarnessMemory } from "./processes.js";

/** What a look at the web view says of its memory. */
type WebMemory = Pick<WebAndHarnessMemory, "webContentKb" | "webContentFootprintKb">;

/**
 * **The web view's memory left after each round's chats closed, as a table of the job's summary**
 * (#10589), so growth from round to round is read on the run's page, without its logs.
 *
 * Answers a function of each look, in order, the first being the one before any chat opened: what
 * to append for it. A line at a time, so a run cut short still says the rounds it finished.
 * macOS is read by its footprint, as `tools/stress-bench.mjs` reads it, and Linux by its resident
 * memory; the two are never compared.
 */
export function memoryLeftReport(os: string): (after: string, look: WebMemory) => string {
  let start: number | undefined;
  return (after, look) => {
    const now = Math.round((look.webContentFootprintKb ?? look.webContentKb) / 1024);
    if (start !== undefined) {
      const over = now - start;
      return `| ${after} | ${now} MB | ${over < 0 ? "" : "+"}${over} MB |\n`;
    }
    start = now;
    return (
      `\n### The web view's memory left after every chat closed (${os})\n\n` +
      "| After | Memory | Over the start |\n| --- | --- | --- |\n" +
      `| ${after} | ${now} MB | |\n`
    );
  };
}
