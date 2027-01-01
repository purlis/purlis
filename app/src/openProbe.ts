// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// [PROBE-10589] Temporary: what opening a chat costs and what a closed one leaves (#5615, #10589).
// Never merged. Every hook of it elsewhere carries the same tag, so `grep PROBE-10589` finds all.

/// <reference lib="es2021.weakref" />

const ON = Boolean(import.meta.env.VITE_E2E);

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

function watch(): void {
  const kinds: readonly [string, string][] = [
    ["chat row", '.chats-section [role="row"]'],
    ["tab", '[data-strip="Tabs"] [role="tab"]'],
    ["pane", '[data-testid="pane"]'],
    ["empty pane", '[data-testid="empty-pane"]'],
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
  throw new Error(`[PROBE-10589] never came: ${what}`);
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

/** A tab opened and closed, or the picker opened in one and left: one part of an open alone. */
async function oneStep(step: "tab" | "picker" | "palette"): Promise<void> {
  if (step === "palette") {
    key(window, "F2");
    const ask = await until("the palette", palette);
    key(ask, "Escape");
    await until("the palette gone", () => (palette() === undefined ? true : undefined));
    return;
  }
  const closers = () => [
    ...document.querySelectorAll<HTMLElement>('[data-strip="Tabs"] button[aria-label^="Close "]'),
  ];
  const before = closers().length;
  document.querySelector<HTMLElement>('button[aria-label="New tab"]')?.click();
  const start = await until("the empty pane's New chat", () =>
    buttonIn(
      [...document.querySelectorAll<HTMLElement>('[data-testid="empty-pane"]')].find(
        (one) => one.getBoundingClientRect().width > 0,
      ),
      "New chat",
    ),
  );
  if (step === "picker") {
    start.click();
    const up = await until("the picker", picker);
    await until("the picker's offer", () =>
      up.querySelector('[aria-busy="true"]') === null ? true : undefined,
    );
    key(document.activeElement ?? up, "Escape");
    await until("the picker gone", () => (picker() === undefined ? true : undefined));
  }
  await until("the tab's Close", () => (closers().length > before ? true : undefined));
  closers().at(-1)?.click();
  await until("the tab gone", () => (closers().length <= before ? true : undefined));
}

/** One long job of the page's at a time: the driver asks for it, then looks until it is done. */
let job: { done: boolean; said?: unknown; error?: string } = { done: true };
function start(work: () => Promise<unknown>): void {
  job = { done: false };
  work().then(
    (said) => (job = { done: true, said }),
    (error: unknown) => (job = { done: true, error: String(error) }),
  );
}

/** Makes garbage until a collection takes objects made just before it, or 60 s pass. */
async function collect(): Promise<number> {
  const from = performance.now();
  const before = collected.canary ?? 0;
  for (let n = 0; n < 3; n += 1) probeMade("canary", { n });
  while ((collected.canary ?? 0) < before + 3 && performance.now() - from < 60_000) {
    for (let n = 0; n < 8; n += 1) new Uint8Array(16 << 20).fill(n);
    await wait(100);
  }
  // Once more, for what only the first collection let go of.
  for (let n = 0; n < 24; n += 1) {
    new Uint8Array(16 << 20).fill(n);
    await wait(50);
  }
  return Math.round(performance.now() - from);
}

const count = (css: string) => document.querySelectorAll(css).length;

export function attachProbe(): void {
  if (!ON) return;
  watch();
  Object.assign(window, {
    __probe10589: {
      open: () => start(openOne),
      close: () => start(closeAll),
      collect: () => start(collect),
      step: (step: "tab" | "picker" | "palette", times: number) =>
        start(async () => {
          for (let n = 0; n < times; n += 1) await oneStep(step);
          return times;
        }),
      job: () => job,
      read: () => {
        const handles = (window as unknown as { __wd_handles?: Set<string> }).__wd_handles;
        return {
          nodes: count("*"),
          tabs: count('[data-strip="Tabs"] [role="tab"]'),
          panes: count('[data-testid="pane"]'),
          rows: count('.chats-section [role="row"]'),
          styles: count("style"),
          driverHandles: handles?.size ?? 0,
          made,
          collected,
        };
      },
    },
  });
}
