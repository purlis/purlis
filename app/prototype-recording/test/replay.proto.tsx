// PROTOTYPE for #10723. Whether a rebuilt recording still plays: rrweb's own player takes it to its
// end and the page it makes is written as an outline. jsdom draws nothing, so this is no picture.
import { readFileSync, writeFileSync } from "node:fs";
import { expect, it } from "vitest";
import { Replayer } from "rrweb";
import { labels } from "./arms";

const OUT = `${process.cwd()}/prototype-recording/out`;
it.each(["setup", "chat", "setting"])("replays: %s", (journey) => {
  const events = JSON.parse(readFileSync(`${OUT}/recording-${journey}.json`, "utf8"));
  const box = document.createElement("div");
  document.body.append(box);
  const warned: string[] = [];
  const player = new Replayer(events, {
    root: box,
    showWarning: true,
    mouseTail: false,
    // jsdom has no iframe.sandbox to check. Our own recording, no script in it; a real replay page keeps the check.
    UNSAFE_replayCanvas: true,
    logger: { log: () => {}, warn: (...said: unknown[]) => warned.push(said.map(String).join(" ").slice(0, 200)) } as never,
  });
  const lines: string[] = [];
  const outline = (at: number) => {
    player.pause(at);
    const doc = player.iframe.contentDocument!;
    lines.push(`===== ${journey} at ${Math.round(at / 100) / 10} s`);
    for (const el of doc.querySelectorAll("h1,h2,h3,button,input,[role=tab],[role=option],[role=dialog],[role=alert]")) {
      if (el.closest("[hidden],[inert]") !== null) continue;
      const id = el.getAttribute("data-fixed") ?? el.querySelector("[data-fixed]")?.getAttribute("data-fixed");
      const name = id == null ? (el.textContent ?? "").slice(0, 40) : `“${labels[Number(id)].text}”`;
      lines.push(`${el.getAttribute("role") ?? el.tagName.toLowerCase()} ${name}`);
    }
    return doc.querySelectorAll("*").length;
  };
  const total = player.getMetaData().totalTime;
  const sizes = [outline(1500), outline(total / 2), outline(total)];
  writeFileSync(`${OUT}/replay-${journey}.txt`, [`elements ${sizes}; warnings ${warned.length}`, ...warned.slice(0, 5), ...lines].join("\n"));
  expect(sizes.every((one) => one > 50)).toBe(true);
});
