// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// [DEBUG-10979] Pings each story page over Chromium's debugger and says how it stopped answering:
// its thread blocked (with stacks), its frames stopped, or its heap full. Removed before review.
/// <reference types="node" />
import process from "node:process";
import type { BrowserCommand } from "vitest/node";

const armed = new WeakSet<object>();
const say = (line: string) => console.log(`[DEBUG-10979] ${line}`);
const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

const PING = `(() => {
  const at = (globalThis.__beat ??= { frame: performance.now() });
  requestAnimationFrame(() => { at.frame = performance.now(); });
  const heap = performance.memory;
  return JSON.stringify({
    frameAge: Math.round(performance.now() - at.frame),
    heapMb: Math.round(heap.usedJSHeapSize / 1048576),
    limitMb: Math.round(heap.jsHeapSizeLimit / 1048576),
    hidden: document.hidden,
  });
})()`;

export const arm: BrowserCommand<[cell: string]> = async (context, cell) => {
  const page = context.page;
  if (armed.has(page)) return;
  armed.add(page);
  const session = await context.context.newCDPSession(page);
  page.on("crash", () => say(`${cell}: page crashed`));
  await session.send("Debugger.enable");
  void (async () => {
    let quiet = 0;
    let frames = 0;
    let beat = 0;
    let last = "";
    while (!page.isClosed()) {
      const answer = await Promise.race([
        session.send("Runtime.evaluate", { expression: PING }).then(
          (got) => String(got.result.value),
          () => "gone",
        ),
        wait(8000).then(() => undefined),
      ]);
      if (answer === "gone") return;
      if (answer === undefined) {
        quiet += 1;
        say(`${cell}: no answer for ${quiet * 8} s; before it: ${last}`);
        if (quiet === 2) {
          for (let shot = 1; shot <= 8; shot += 1) {
            const paused = new Promise<string>((done) => {
              session.once("Debugger.paused", (event) =>
                done(
                  event.callFrames
                    .slice(0, 70)
                    .map(
                      (one) =>
                        `    ${one.functionName || "(anonymous)"} ${one.url.replace(/^.*?\/\/[^/]*/, "").slice(-90)}:${one.location.lineNumber + 1}:${one.location.columnNumber ?? 0}`,
                    )
                    .join("\n"),
                ),
              );
            });
            void session.send("Debugger.pause").catch(() => undefined);
            const stack = await Promise.race([paused, wait(10_000).then(() => "    never paused")]);
            say(`${cell}: stack ${shot}\n${stack}`);
            void session.send("Debugger.resume").catch(() => undefined);
            await wait(700);
          }
        }
        if (quiet >= 6) {
          say(`${cell}: HUNG, ending the run`);
          process.exit(75);
        }
        continue;
      }
      quiet = 0;
      last = answer;
      const { frameAge } = JSON.parse(answer) as { frameAge: number };
      frames = frameAge > 8000 ? frames + 1 : 0;
      if (frames > 0) say(`${cell}: thread answers, but no frame: ${answer}`);
      beat += 1;
      if (beat % 30 === 0) say(`${cell}: ${answer}`);
      await wait(2000);
    }
  })();
};
