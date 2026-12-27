// PROTOTYPE for #10723. Question 4, the part jsdom can answer: how much is kept per minute, and
// how much script time recording adds. Nothing is drawn here, so this is not the window's CPU.
import { writeFileSync } from "node:fs";
import { loadavg } from "node:os";
import { gzipSync } from "node:zlib";
import { it } from "vitest";
import { act, render } from "@testing-library/react";
import App from "../../src/App";
import { core, watched, write } from "../src/core";
import { moveTo, wait } from "../src/drive";
import { record, type Arm } from "./arms";

const arm = process.env.ARM || "off";
const LENGTH = 30_000;
const zipped = (what: unknown) => gzipSync(JSON.stringify(what)).length;

it(`cost: ${arm}`, { timeout: 170_000 }, async () => {
  window.matchMedia ??= ((media: string) => ({
    matches: false,
    media,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
  })) as never;
  core({ scene: "project", chats: 8 });
  render(<App />);
  await act(async () => void (await wait(4000)));
  const session = [...watched.keys()][0];
  const before = process.cpuUsage();
  const began = performance.now();
  const kept = arm === "off" ? { events: [] as any[], stop: () => {} } : await record(arm as Arm);
  const start = {
    ms: Math.round(performance.now() - began),
    cpuMs: Math.round(process.cpuUsage(before).user / 1000),
    events: kept.events.length,
    bytes: JSON.stringify(kept.events).length,
    zipped: zipped(kept.events),
  };
  const out: Record<string, unknown> = { arm, session, load: loadavg(), start };
  for (const busy of [false, true]) {
    const at = kept.events.length;
    const cpu = process.cpuUsage();
    const until = performance.now() + LENGTH;
    let n = 0;
    while (performance.now() < until) {
      if (busy) {
        n += 1;
        write(session, `\x1b[3${n % 8}m${n}\x1b[0m compiling crate ${n} of the invented build\r\n`);
        if (n % 20 === 0) await moveTo(300 + ((n * 37) % 900), 200 + ((n * 53) % 500), 300);
      }
      await wait(100);
    }
    const used = process.cpuUsage(cpu);
    const mine = kept.events.slice(at);
    out[busy ? "busy" : "idle"] = {
      writes: n,
      cpuPercent: +(((used.user + used.system) / 1000 / LENGTH) * 100).toFixed(1),
      eventsPerMinute: mine.length * 2,
      bytesPerMinute: mine.length ? JSON.stringify(mine).length * 2 : 0,
      zippedPerMinute: mine.length ? zipped(mine) * 2 : 0,
    };
  }
  out.terminalDrew = document.querySelector(".xterm-rows")?.textContent?.slice(0, 60) ?? null;
  kept.stop();
  writeFileSync(
    `${process.cwd()}/prototype-recording/out/cost-${arm}.json`,
    JSON.stringify(out, null, 1),
  );
});
