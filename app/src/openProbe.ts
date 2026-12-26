// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// [PROBE-5615] Temporary: what opening a chat costs and what a closed one leaves (#5615, #10589).
// Never merged. Every hook of it elsewhere carries the same tag, so `grep PROBE-5615` finds all.

/// <reference lib="es2021.weakref" />

import { useSyncExternalStore } from "react";

/** `all` is the app as it is, with the fix; `broken` hands every row a value made anew with every
 *  draw of the list, as it was before the fix; `nolist` mounts no Chats list. */
export type Arm = "all" | "nolist" | "broken";

const ON = Boolean(import.meta.env.VITE_E2E);

let arm: Arm = "all";
const told = new Set<() => void>();
const hear = (tell: () => void) => {
  told.add(tell);
  return () => void told.delete(tell);
};

export function useProbeArm(): Arm {
  return useSyncExternalStore(hear, () => arm);
}

const fresh = () => ({
  /** React's render time by region: its own ms and its commits. */
  react: {} as Record<string, { ms: number; commits: number }>,
  /** The core's answers by command: how many, their ms together, and the longest. */
  answers: {} as Record<string, { n: number; ms: number; longest: number }>,
  /** Style, layout and paint: from the end of a frame's callbacks to the next task. */
  frameMs: 0,
  frames: 0,
  /** The thread held for 50 ms or more at a time, whatever held it. */
  busyMs: 0,
  /** Which prop first broke a chat row's memo, and how often. */
  rowsBrokenBy: {} as Record<string, number>,
  rowsHeld: 0,
});
let counts = fresh();

export function probeRendered(name: string, ms: number): void {
  if (!ON) return;
  const one = (counts.react[name] ??= { ms: 0, commits: 0 });
  one.ms += ms;
  one.commits += 1;
}

export function probeAnswered(command: string, ms: number): void {
  if (!ON) return;
  const one = (counts.answers[command] ??= { n: 0, ms: 0, longest: 0 });
  one.n += 1;
  one.ms += Math.round(ms);
  one.longest = Math.max(one.longest, Math.round(ms));
}

export function probeRow(brokenBy: string | undefined): void {
  if (!ON) return;
  if (brokenBy === undefined) counts.rowsHeld += 1;
  else counts.rowsBrokenBy[brokenBy] = (counts.rowsBrokenBy[brokenBy] ?? 0) + 1;
}

/** How many of each kind were made, and how many of those the collector has taken. */
const made: Record<string, number> = {};
const collected: Record<string, number> = {};
const registry = ON
  ? new FinalizationRegistry<string>((kind) => {
      collected[kind] = (collected[kind] ?? 0) + 1;
    })
  : undefined;

export function probeMade(kind: string, one: object): void {
  if (!ON) return;
  made[kind] = (made[kind] ?? 0) + 1;
  registry?.register(one, kind);
}

const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

/** When the thread was last held for 50 ms or more. */
let lastHeld = 0;

function watch(): void {
  const next = new MessageChannel();
  let ended = 0;
  next.port1.onmessage = () => {
    counts.frameMs += performance.now() - ended;
    counts.frames += 1;
  };
  const frame = () => {
    ended = performance.now();
    next.port2.postMessage(0);
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
  let at = performance.now();
  const beat = () => {
    const now = performance.now();
    const held = now - at - 10;
    if (held >= 50) {
      counts.busyMs += held;
      lastHeld = now;
    }
    at = now;
    setTimeout(beat, 10);
  };
  setTimeout(beat, 10);
  const kinds: readonly [string, string][] = [
    ["chat row", '.chats-section [role="row"]'],
    ["tab", '[data-strip="Tabs"] [role="tab"]'],
    ["pane", '[data-testid="pane"]'],
    ["dialog", '[role="dialog"], [role="alertdialog"]'],
  ];
  new MutationObserver((changes) => {
    for (const { addedNodes } of changes)
      for (const node of addedNodes) {
        if (!(node instanceof HTMLElement)) continue;
        for (const [kind, css] of kinds) {
          if (node.matches(css)) probeMade(kind, node);
          for (const inside of node.querySelectorAll<HTMLElement>(css)) probeMade(kind, inside);
        }
      }
  }).observe(document.documentElement, { childList: true, subtree: true });
}

/** Waits until `look` finds something, a look each 16 ms, and answers it. */
async function until<T>(what: string, look: () => T | undefined): Promise<T> {
  for (const from = performance.now(); performance.now() - from < 120_000; await wait(16)) {
    const found = look();
    if (found !== undefined) return found;
  }
  throw new Error(`[PROBE-5615] never came: ${what}`);
}

const buttonIn = (root: ParentNode | null | undefined, ...said: string[]) =>
  [...(root?.querySelectorAll<HTMLElement>("button") ?? [])].find((one) =>
    said.includes((one.textContent ?? "").trim()),
  );
const picker = () =>
  [...document.querySelectorAll('[role="dialog"]')].find((one) =>
    (one.textContent ?? "").includes("Start a chat"),
  );

/** One chat opened as a person does it, from inside the page, and when each step was done. */
async function openOne(): Promise<Record<string, number>> {
  const from = performance.now();
  const steps: Record<string, number> = {};
  const done = (step: string) => (steps[step] = Math.round(performance.now() - from));
  document.querySelector<HTMLElement>('button[aria-label="New tab"]')?.click();
  const start = await until("the empty pane's New chat", () =>
    buttonIn(
      [...document.querySelectorAll<HTMLElement>('[data-testid="empty-pane"]')].find(
        (one) => one.getBoundingClientRect().width > 0,
      ),
      "New chat",
    ),
  );
  done("emptyPane");
  start.click();
  await until("the picker", picker);
  done("picker");
  const go = await until("Start chat", () =>
    picker()?.querySelector('[aria-busy="true"]') === null
      ? buttonIn(picker(), "Start chat", "Approve and start")
      : undefined,
  );
  done("offered");
  go.click();
  await until("the picker gone", () => (picker() === undefined ? true : undefined));
  done("gone");
  return steps;
}

const key = (on: EventTarget, named: string) =>
  on.dispatchEvent(
    new KeyboardEvent("keydown", { key: named, code: named, bubbles: true, cancelable: true }),
  );
const palette = () =>
  document.querySelector<HTMLInputElement>('[role="dialog"] #palette-query') ?? undefined;

/** Every chat ended as `endEveryChat` ends them, from inside the page: no driver holds a node. */
async function closeAll(): Promise<number> {
  for (let ended = 0; ; ended += 1) {
    key(window, "F2");
    const ask = await until("the palette", palette);
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(
      ask,
      "End chat",
    );
    ask.dispatchEvent(new Event("input", { bubbles: true }));
    let row: HTMLElement | null = null;
    for (let look = 0; row === null && look < 60; look += 1) {
      await wait(16);
      row = document.querySelector<HTMLElement>(
        '[id^="palette-row-chat.end:"]:not([aria-disabled="true"])',
      );
    }
    if (row === null) {
      key(ask, "Escape");
      await until("the palette gone", () => (palette() === undefined ? true : undefined));
      await clearEnded();
      return ended;
    }
    const title = (row.querySelector(".palette-title")?.textContent ?? "").trim();
    row.click();
    const question = () =>
      [...document.querySelectorAll('[role="alertdialog"]')].find((one) =>
        (one.textContent ?? "").includes(title),
      );
    const answer = await until(`the question about ${title}`, () => {
      const found = buttonIn(question(), "Close", "End");
      return found?.hasAttribute("disabled") || found?.getAttribute("aria-disabled") === "true"
        ? undefined
        : found;
    });
    answer.click();
    await until("the question gone", () => (question() === undefined ? true : undefined));
  }
}

/** Presses Clear pane on every ended band, going through the tabs for those behind. */
async function clearEnded(): Promise<void> {
  const tabs = () => [
    ...document.querySelectorAll<HTMLElement>('[data-strip="Tabs"] [role="tab"]'),
  ];
  for (let at = 0; at <= tabs().length;) {
    const clear = [...document.querySelectorAll('[data-cause^="chat-ended:"]')]
      .map((band) => buttonIn(band, "Clear pane"))
      .find((one) => one !== undefined);
    if (clear !== undefined) {
      clear.click();
      at = 0;
    } else {
      tabs()[at]?.click();
      at += 1;
    }
    await wait(100);
  }
}

let closing: { done: boolean; ended?: number; error?: string } = { done: true };
let opening: { done: boolean; steps?: Record<string, number>; error?: string } = { done: true };
let canary: { done: boolean; tookMs?: number } = { done: true };

/** Makes garbage until a collection takes an object made just before it, or 90 s pass. */
async function collect(): Promise<void> {
  const from = performance.now();
  const before = collected.canary ?? 0;
  for (let n = 0; n < 3; n += 1) probeMade("canary", { n });
  while ((collected.canary ?? 0) < before + 3 && performance.now() - from < 90_000) {
    for (let n = 0; n < 8; n += 1) new Uint8Array(16 << 20).fill(n);
    await wait(100);
  }
  // Once more, for what only the first collection let go of.
  for (let n = 0; n < 24; n += 1) {
    new Uint8Array(16 << 20).fill(n);
    await wait(50);
  }
  canary = { done: true, tookMs: Math.round(performance.now() - from) };
}

export function attachProbe(): void {
  if (!ON) return;
  watch();
  Object.assign(window, {
    __probe5615: {
      arm(next: Arm) {
        arm = next;
        for (const tell of told) tell();
      },
      reset() {
        counts = fresh();
      },
      read: () => ({
        ...counts,
        quietMs: Math.round(performance.now() - lastHeld),
        nodes: document.querySelectorAll("*").length,
        rowsDrawn: document.querySelectorAll('.chats-section [role="row"]').length,
        made,
        collected,
      }),
      open() {
        opening = { done: false };
        openOne().then(
          (steps) => (opening = { done: true, steps }),
          (error: unknown) => (opening = { done: true, error: String(error) }),
        );
      },
      opened: () => opening,
      close() {
        closing = { done: false };
        closeAll().then(
          (ended) => (closing = { done: true, ended }),
          (error: unknown) => (closing = { done: true, error: String(error) }),
        );
      },
      closed: () => closing,
      collect() {
        canary = { done: false };
        void collect();
      },
      collectedAll: () => canary,
    },
  });
}
