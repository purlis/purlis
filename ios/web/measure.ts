// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the trial measures in the page**: how big each target is, whether the page overflows
 * sideways, and how evenly a long list scrolls. Run only where the app is started to measure.
 */
import { tell } from "./bridge";

const frame = () => new Promise<number>((done) => requestAnimationFrame(done));

export function targets() {
  const boxes = [...document.querySelectorAll<HTMLElement>('button, [role="row"]')].map((one) =>
    one.getBoundingClientRect(),
  );
  return {
    targets: boxes.length,
    under44: boxes.filter((box) => box.height < 44 || box.width < 44).length,
    smallest: Math.min(...boxes.map((box) => Math.min(box.height, box.width))),
    width: innerWidth,
    overflowsSideways: document.documentElement.scrollWidth > innerWidth,
  };
}

/** Scrolls the page to its end and back by script, and times every frame. */
export async function scrolling() {
  const list = document.querySelector<HTMLElement>('[data-testid="scroll"]');
  if (list === null) return { scrolled: false };
  const end = list.scrollHeight - list.clientHeight;
  const took: number[] = [];
  let last = await frame();
  for (let at = 0; at <= 240; at += 1) {
    list.scrollTop = end * (1 - Math.abs(1 - at / 120));
    const now = await frame();
    took.push(now - last);
    last = now;
  }
  took.sort((a, b) => a - b);
  return {
    scrolled: end > 0,
    distance: end,
    frames: took.length,
    medianMs: took[Math.floor(took.length / 2)],
    p95Ms: took[Math.floor(took.length * 0.95)],
    worstMs: took.at(-1),
    over34Ms: took.filter((ms) => ms > 34).length,
  };
}

export async function measure(): Promise<void> {
  await tell("targets", targets());
  await tell("scrolling", await scrolling());
}
