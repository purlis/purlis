// PROTOTYPE for #10723. What recording costs the window, on a busy chat screen and an idle one.
import { write } from "./core";
import { moveTo, wait } from "./drive";
import { save, start, type Arm } from "./recorders";

/** A minute of a chat at work: ten writes a second, a pointer that wanders. */
export async function cost(arm: Arm, busy: boolean) {
  const LENGTH = 60_000;
  const scripts = () => performance.getEntriesByType("resource").map((one) => one.name);
  const before = scripts();
  const from = performance.now();
  const recording = await start(arm, false);
  const startMs = performance.now() - from;

  // The window's thread, sampled: how late a timer comes says how busy the thread was.
  let late = 0;
  let ticks = 0;
  let worst = 0;
  let due = performance.now() + 10;
  const ticking = setInterval(() => {
    const now = performance.now();
    const by = Math.max(0, now - due);
    late += by;
    worst = Math.max(worst, by);
    ticks += 1;
    due = now + 10;
  }, 10);
  let frames = 0;
  let slowFrames = 0;
  let last = performance.now();
  let drawing = true;
  const frame = () => {
    const now = performance.now();
    if (now - last > 34) slowFrames += 1;
    last = now;
    frames += 1;
    if (drawing) requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);

  const until = performance.now() + LENGTH;
  let n = 0;
  while (performance.now() < until) {
    if (busy) {
      n += 1;
      write(1, `\x1b[3${n % 8}m${n}\x1b[0m compiling crate ${n} of the invented build\r\n`);
      if (n % 20 === 0) await moveTo(300 + ((n * 37) % 900), 200 + ((n * 53) % 500), 300);
    }
    await wait(100);
  }
  drawing = false;
  clearInterval(ticking);
  recording.stop();
  const kept = arm === "ours" ? recording.hidden : recording.raw;
  const memory = (performance as any).memory?.usedJSHeapSize ?? null;
  const events = kept.length;
  const bytes = JSON.stringify(kept).length;
  await save(`cost-${arm}-${busy ? "busy" : "idle"}`, {
    arm,
    busy,
    startMs,
    meanLateMs: late / ticks,
    worstLateMs: worst,
    ticks,
    frames,
    slowFrames,
    hideMs: recording.hideMs(),
    events,
    bytes,
    memory,
    loaded: scripts().filter((one) => !before.includes(one)),
  });
  await save(`minute-${arm}-${busy ? "busy" : "idle"}`, kept);
  document.documentElement.setAttribute("data-done", "");
}
