// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="vite/client" />
import type { Terminal } from "@xterm/xterm";
import type { PlaneId } from "./bindings";
import { drawWith, type Drawing, type Renderer } from "./renderer";
import { onAMac } from "./tabKeys";
import { keystroke, shortcut } from "./keys/registry";

/**
 * The seam the benchmark measures the app through.
 *
 * Four of the spec's limits — keystroke to screen, tab and pane switch, the longest stall
 * during a burst, and the frame rate of a `?2026` animation — can only be seen from inside
 * the window: measured from the test process instead, every sample carries the driver's own
 * round trip, which is the same size as the budget being measured.
 *
 * So each pane hands its terminal to this module, and the benchmark asks it for work:
 * `begin()` starts a job and returns at once, `poll()` says whether it has finished and with
 * what. Nothing here awaits a driver, so the numbers are the app's own.
 *
 * **It exists only in the `e2e` build.** `attach()` is called from `main.tsx` and does
 * nothing unless `VITE_E2E` is set, which only `vite build --mode e2e` does
 * (`npm run build:e2e`); in every other build a pane's calls here return immediately.
 */

/** What a pane tells this module about itself. */
type Pane = {
  session: number;
  /** The project whose chat it is: every project numbers its chats from one. */
  plane: PlaneId;
  terminal: Terminal;
  /** How many panes had been opened, ever, once this one was: which job's it is. */
  ordinal: number;
  drawing?: Drawing;
  /** Everything the pane has been sent since it was armed, in a window big enough to match
   *  a sentinel that arrives split across two chunks. */
  tail: string;
  /** What the pane is sent is bytes (#4745): decoded here, as its terminal decodes them, only
   *  while measuring, so a character cut between two chunks is counted once, whole. */
  text: TextDecoder;
  chunks: number;
  characters: number;
  firstChunkAt?: number;
  /** Set while a job is waiting for text to be painted. `seen` is whether the text has been
   *  parsed into the grid; the draw after that is the paint being timed. */
  waiting?: { needle: string; seen: boolean; found: (at: number) => void };
  /** Set as a kept terminal is put back on screen (`keptTerminals.ts`), until a switch job
   *  has read it: its screen is already drawn, so there is nothing to wait for but a frame. */
  shownAgain?: boolean;
};

const TAIL = 4096;

/**
 * Every pane that is open, by its terminal. **Not by its session**: every project numbers its
 * chats from one, and a project that is not in front keeps its panes (`PlaneView`), so two
 * panes can be open for a session `1` at once, one of them off screen.
 */
const open = new Map<Terminal, Pane>();

/** How many panes have been opened, ever: a job reads it before and after to say whether what
 *  it did opened one. */
let opens = 0;

/** The panes on screen, by session: the project in front's, which is what a job is about. */
function onScreen(): Map<number, Pane> {
  const shown = new Map<number, Pane>();
  for (const one of open.values())
    if (one.terminal.element?.isConnected !== false) shown.set(one.session, one);
  return shown;
}
/** Set by a job waiting for the next pane to open or be shown again (`next pane`, a switch, a
 *  split). Told the pane's terminal too: two panes on screen over a switch can share a session. */
let awaited: ((session: number, terminal: Terminal) => void) | undefined;
let subject: number | undefined;

/** A job runs on its own; `poll` is how the benchmark learns it has finished. Its failure is
 *  `trouble`, not `error`: WebdriverIO's Tauri plugin reads an answer with an `error` field
 *  as a failed call, and retries it. */
type Job = { running: boolean; result?: unknown; trouble?: string };
let job: Job = { running: false };

/** Whether this build has the seam at all. */
export const measuring = Boolean(import.meta.env.VITE_E2E);

/** A pane's terminal, now on screen, with the project whose chat it is. */
export function paneOpened(session: number, terminal: Terminal, plane: PlaneId): void {
  if (!measuring) return;
  const pane: Pane = {
    session,
    plane,
    terminal,
    ordinal: opens + 1,
    tail: "",
    text: new TextDecoder(),
    chunks: 0,
    characters: 0,
  };
  open.set(terminal, pane);
  opens += 1;
  terminal.onRender(() => {
    if (!pane.waiting?.seen) return;
    // The row is in the grid; one more frame presented is when a person sees it (research
    // §9.3, step 3).
    const { found } = pane.waiting;
    pane.waiting = undefined;
    requestAnimationFrame(() => found(performance.now()));
  });
  awaited?.(session, terminal);
}

/**
 * A kept terminal, back on screen (`keptTerminals.ts`): no pane was opened for it, and what
 * it shows is already drawn. A job waiting for the next pane takes this one.
 */
export function paneShownAgain(session: number, terminal: Terminal): void {
  if (!measuring) return;
  const pane = open.get(terminal);
  if (pane) pane.shownAgain = true;
  awaited?.(session, terminal);
}

/** A pane's terminal, closed. */
export function paneClosed(session: number, terminal: Terminal): void {
  if (!measuring) return;
  if (open.get(terminal)?.session === session) open.delete(terminal);
}

/**
 * The artifact frames whose page is open over them: the core answered the open, and its webview
 * is laid there (`ArtifactFrame`). The page is a native webview the window cannot see into, so
 * this is as far as the window can tell it is shown.
 */
const pages = new WeakSet<Element>();

/** An artifact's page, open over `frame` (#8795). */
export function pageOpened(frame: Element): void {
  if (!measuring) return;
  pages.add(frame);
}

/** An artifact's page, closed: its tab went behind another, or the page was made again. */
export function pageClosed(frame: Element): void {
  if (!measuring) return;
  pages.delete(frame);
}

/** What the pane's renderer turned out to be. */
export function paneDrawing(terminal: Terminal, drawing: Drawing): void {
  if (!measuring) return;
  const pane = open.get(terminal);
  if (pane) pane.drawing = drawing;
}

/**
 * Output a pane has been sent, the bytes its program wrote, before it writes it to its terminal.
 *
 * The answer, where there is one, is for the pane to hand to `Terminal.write` as its
 * callback: that is called once this text has been parsed into the grid, which is where the
 * row a job waits for becomes real. Arrival over IPC is not that — xterm.js parses its write
 * queue on its own schedule — so a job that timed from arrival would be timing delivery.
 */
export function paneSent(terminal: Terminal, bytes: Uint8Array): (() => void) | undefined {
  if (!measuring) return undefined;
  const pane = open.get(terminal);
  if (!pane) return undefined;
  const text = pane.text.decode(bytes, { stream: true });
  pane.chunks += 1;
  pane.characters += text.length;
  pane.firstChunkAt ??= performance.now();
  const waiting = pane.waiting;
  if (!waiting || waiting.seen) return undefined;
  pane.tail = (pane.tail + text).slice(-TAIL);
  if (!pane.tail.includes(waiting.needle)) return undefined;
  // The draw after this text is in the grid is the paint of it, and `onRender` above answers
  // with the frame after that.
  return () => {
    waiting.seen = true;
  };
}

/** How long a rAF frame has been from the one before it, over a whole phase. One loop runs
 *  at a time: restarting watches from zero rather than adding a second loop. */
const frames = { loop: 0, from: 0, count: 0, longestGapMs: 0, last: 0, gaps: [] as number[] };

function watch(loop: number): FrameRequestCallback {
  const tick = (now: number) => {
    if (frames.loop !== loop) return;
    if (frames.last) {
      frames.longestGapMs = Math.max(frames.longestGapMs, now - frames.last);
      frames.gaps.push(now - frames.last);
    }
    frames.last = now;
    frames.count += 1;
    requestAnimationFrame(tick);
  };
  return tick;
}

/** The window's own buttons, pressed from inside it so a timed job waits for no driver. */
function button(name: string): HTMLElement {
  const all = [...document.querySelectorAll("button")];
  const found = all.find(
    (one) => one.getAttribute("aria-label") === name || one.textContent?.trim() === name,
  );
  if (!found) throw new Error(`no button called ${JSON.stringify(name)}`);
  return found;
}

/** The strip's `+` (`tab.new`). */
const NEW_TAB = "New tab";
/** The empty pane's own shell (`shell.new`). */
const NEW_SHELL = "New shell";

/**
 * **Presses `name` on the empty pane in front: the one a `New tab` just drew** (#7737).
 *
 * Since #4758 the strip's `+` opens a tab of one empty pane and starts nothing, so a `next
 * pane` that only pressed it waited out its 30 seconds for a pane that never opened. What a
 * person does for a chat in a tab of its own is `+`, then the empty pane's own button
 * (`e2e/opening.ts` does the same for the scenario tests). The benchmark presses New shell, not
 * New chat: its plane declares no harness, a shell runs `$SHELL` with no picker to answer, and
 * `$SHELL` is the benchmark's load (`wdio.bench.conf.ts`), which is what `+` opened before.
 * Only a pane that is laid out counts: a tab behind the one in front may hold an empty pane too.
 */
async function pressInTheEmptyPane(name: string, patienceMs = 10_000): Promise<void> {
  (await inTheEmptyPane(name, patienceMs)).click();
}

/** The button called `name` on the empty pane in front, once it is drawn: the press is the
 *  caller's, so a timed job starts its clock at the press and not at the look. */
async function inTheEmptyPane(name: string, patienceMs: number): Promise<HTMLElement> {
  const until = performance.now() + patienceMs;
  for (;;) {
    const shown = [...document.querySelectorAll<HTMLElement>('[data-testid="empty-pane"]')].find(
      (pane) => pane.getBoundingClientRect().width > 0,
    );
    const found = [...(shown?.querySelectorAll("button") ?? [])].find(
      (one) => one.getAttribute("aria-label") === name || one.textContent?.trim() === name,
    );
    if (found) return found;
    if (performance.now() > until)
      throw new Error(
        shown
          ? `the empty pane in front has no button called ${JSON.stringify(name)}`
          : `there is no empty pane in front to press ${JSON.stringify(name)} in`,
      );
    await sleep(20);
  }
}

/** The CHAT tabs, and only those.
 *
 *  Scoped, because there are three strips in this window now: the projects above the bar
 *  (ADR 0033), the workspaces under them (ADR 0036), and the chat tabs in it. A bench that read
 *  `[role="tab"]` off the document measured whichever came first in the DOM, which since
 *  project tabs landed is a project. */
const TABS = '[data-strip="Tabs"]';
/** What marks a tab, on the strip and on its panes (`paneHeld.ts`'s `TAB`). */
const DROP_TAB = "data-drop-tab";
/** What marks a pane's frame with its pane (`paneHeld.ts`'s `PANE`). */
const DROP_PANE = "data-drop-pane";
/** What holds a terminal in its pane (`paneHeld.ts`'s `TERMINAL_HOLDER`). */
const TERMINAL_HOLDER = "data-pane-terminal";

/** Whether `element` takes room in the window: a tab behind the one in front is not drawn. */
function laidOut(element: Element): boolean {
  const box = element.getBoundingClientRect();
  return box.width > 0 && box.height > 0;
}

/** The tab whose id on the strip is `id`: the `role="tab"` in its cell, which carries the id. */
function stripTabOf(id: string): HTMLElement | null {
  const cell = document.querySelector(`${TABS} [${DROP_TAB}="${id}"]:not([${DROP_PANE}])`);
  return cell?.matches('[role="tab"]')
    ? (cell as HTMLElement)
    : (cell?.querySelector<HTMLElement>('[role="tab"]') ?? null);
}

/**
 * **Whether the tab whose id is `tab` is back whole** (#8795): marked in front, and every pane
 * of its layout laid out with what it shows: an empty pane once it is laid out, a view once it
 * has read, an artifact's once its page is open, a terminal's once its terminal is in it. And
 * every one of `sentinels` shown in one of its terminals.
 * Answers what is still missing, or how many panes it has and the terminals among them that
 * printed a sentinel anew (`printed`), whose draw the switch waits for.
 */
function layoutShown(
  tab: string,
  sentinels: string[],
): { panes: number; printed: Terminal[] } | string {
  if (stripTabOf(tab)?.getAttribute("aria-selected") !== "true")
    return "its tab is not marked in front";
  const frames = [...document.querySelectorAll(`[${DROP_PANE}][${DROP_TAB}="${tab}"]`)];
  if (frames.length === 0) return "no pane of it is drawn";
  const terminals: Pane[] = [];
  for (const frame of frames) {
    const pane = `pane ${frame.getAttribute(DROP_PANE)}`;
    if (!laidOut(frame)) return `${pane} is not laid out`;
    if (frame.querySelector('[data-testid="empty-pane"]') !== null) continue;
    if (frame.querySelector('[data-testid="view-pane-artifact"]') !== null) {
      // An artifact's tab is back once its page is open over its frame (`pageOpened`): the
      // window draws only the tab in front, so its webview is made again on each switch to it.
      const page = frame.querySelector('[data-testid="artifact-frame"]');
      if (page === null || !pages.has(page)) return `${pane}'s page is not open`;
      continue;
    }
    const view = frame.querySelector("section.view-pane");
    if (view !== null) {
      // A view is back once it has read what it shows (`aria-busy`, as the view says it).
      if (!laidOut(view)) return `${pane}'s view is not laid out`;
      if (view.querySelector('[aria-busy="true"]') !== null) return `${pane}'s view is reading`;
      continue;
    }
    if (frame.querySelector(`[${TERMINAL_HOLDER}]`) !== null) {
      // A chat's or a shell's pane is back once its terminal is in it, in the window.
      const one = [...open.values()].find(
        (each) => inTheWindow(each) && frame.contains(each.terminal.element ?? null),
      );
      if (one === undefined) return `${pane}'s terminal is not back`;
      terminals.push(one);
      continue;
    }
    return `${pane} shows nothing yet`;
  }
  // Each text on screen in a pane of the tab. A kept terminal comes back drawn
  // (`paneShownAgain`); one made again has printed it anew, and its draw is waited for.
  const printed: Terminal[] = [];
  for (const needle of sentinels) {
    const one = terminals.find((each) => holds(each.terminal, needle));
    if (one === undefined) return `no pane of it shows ${needle}`;
    if (!one.shownAgain) printed.push(one.terminal);
  }
  return { panes: frames.length, printed };
}
/** A placement mode target (`paneDrag.tsx`): its pane's key, then its place. */
const PLACE_TARGET = "data-place-target";

/** The project tabs, in the title bar (ADR 0054). */
const PROJECTS = '[data-strip="Projects"]';

/** What a tab's name is drawn in (`tabPart("label")`): its words, and nothing a split tab's
 *  picture adds after them for a screen reader (`TabPicture`'s `, split, 2 panes`). */
const TAB_LABEL = '[data-scope="tabs"][data-part="label"]';

/** The name of the tab in front. */
function selectedTab(): string | undefined {
  const tab = document.querySelector(`${TABS} [role="tab"][aria-selected="true"]`);
  // By its label, as `tabButton` finds it: a name answered here is one a later job passes back.
  return (tab?.querySelector(TAB_LABEL) ?? tab)?.textContent?.trim() || undefined;
}

/** The tab button a person would read as `name`: by its label, so a tab found by its name is
 *  found still once a pane is moved beside it (main's budget run, job 144264854885). */
function tabButton(name: string): HTMLElement {
  const found = [...document.querySelectorAll(`${TABS} [role="tab"]`)].find(
    (one) => (one.querySelector(TAB_LABEL) ?? one).textContent?.trim() === name,
  );
  if (!found) throw new Error(`no tab called ${name}`);
  return found as HTMLElement;
}

function pane(session?: number): Pane {
  const id = session ?? subject;
  const found = id === undefined ? undefined : onScreen().get(id);
  if (!found) throw new Error(`no pane is showing session ${id}`);
  return found;
}

/** Resolves with the moment `needle` was painted in `session`'s pane. */
function painted(session: number, needle: string): Promise<number> {
  return new Promise((found) => paintedIn(pane(session), needle, found));
}

/** Arms `one` to call `found` with the moment `needle`, sent to it from now on, is painted. */
function paintedIn(one: Pane, needle: string, found: (at: number) => void): void {
  if (needle === "") throw new Error("waiting for the empty string would match anything");
  one.tail = "";
  one.waiting = { needle, seen: false, found };
}

/** Whether `one`'s terminal is in the window: a pane of a project kept off it is in no document.
 *  Stricter than `onScreen`, which counts a terminal with no element yet: a switch waits for a
 *  pane a person can see. */
function inTheWindow(one: Pane): boolean {
  return one.terminal.element?.isConnected === true;
}

/** The panes of `plane` in the window, **by terminal, not by session**: a pane of another
 *  project with the same session number never stands in for one of these (#6198). */
function panesOf(plane: PlaneId): Pane[] {
  return [...open.values()].filter((one) => one.plane === plane && inTheWindow(one));
}

/**
 * The frame after a pane of `plane` in the window that holds `needle` next draws, with that
 * pane: **whatever brought the text there**, and whenever its pane came into the window, before
 * the press or after it. A pane of the project being left may hold the same text for a frame
 * or two, and is never one of these: it is another project's. Looked for every frame while
 * `looking` says so.
 */
function heldOnScreen(
  needle: string,
  plane: PlaneId,
  looking: () => boolean,
): Promise<{ pane: Pane; at: number }> {
  return new Promise((found) => {
    const look = () => {
      if (!looking()) return;
      const one = panesOf(plane).find((each) => holds(each.terminal, needle));
      if (one === undefined) {
        requestAnimationFrame(look);
        return;
      }
      void Promise.race([drawn(one.terminal), framesOn(2)]).then((at) => found({ pane: one, at }));
    };
    look();
  });
}

/**
 * How long the window must go on showing a project in front with nothing to open before a
 * switch ends on it (#6200). A chat's pane is drawn in the commit that draws its tab in front,
 * so this only covers a view drawn with an empty pane for a moment before its chat's comes.
 */
const NOTHING_TO_OPEN_MS = 500;

/** What the tab in front draws when it is not a chat (#6200), or `undefined` if the window
 *  shows a pane, or nothing yet: an empty pane, which a project with no chats shows, or a view. */
function frontThatIsNotAChat(): string | undefined {
  if (document.querySelector('[data-testid="pane"]') !== null) return undefined;
  const view = document.querySelector('[role="tabpanel"][data-view]');
  if (view !== null) return `the ${view.getAttribute("data-view")} view`;
  if (document.querySelector('[data-testid="empty-pane"]') !== null) return "an empty pane";
  return undefined;
}

/**
 * **The window's own sign that the project in front has nothing to open** (#6200): no pane in
 * the window, and its tab in front drawn as an empty pane or a view, for
 * {@link NOTHING_TO_OPEN_MS} on end, with no pane of the project opened meanwhile (`opened`).
 * Answers what the tab in front is. Looked for every frame while `looking` says so.
 */
function nothingToOpen(looking: () => boolean, opened: () => boolean): Promise<string> {
  return new Promise((found) => {
    let since: number | undefined;
    const look = () => {
      if (!looking()) return;
      // Not the frame's own timestamp: an engine may count it from elsewhere.
      const now = performance.now();
      const front = opened() ? undefined : frontThatIsNotAChat();
      if (front === undefined) since = undefined;
      else if (since === undefined) since = now;
      else if (now - since >= NOTHING_TO_OPEN_MS) {
        found(front);
        return;
      }
      requestAnimationFrame(look);
    };
    look();
  });
}

/** What the panes of `plane` in the window show, for a job that never saw `needle` there:
 *  how many there are, and for each whether it holds the text and what it had been sent. */
function whatTheWindowShowed(
  plane: PlaneId,
  needle: string,
  armed: Pane | undefined,
): { panes: number; said: string } {
  const panes = panesOf(plane);
  const descriptions = panes.map(
    (one) =>
      `session ${one.session} (${one === armed ? "opened for the switch" : "already open"}, ` +
      `${holds(one.terminal, needle) ? "holds it" : "does not hold it"}, ` +
      `sent ${one.chunks} pieces, ${one.characters} characters, ` +
      `its screen ends ${JSON.stringify(lastLine(one.terminal))})`,
  );
  const lost =
    armed !== undefined && !inTheWindow(armed) ? "the pane opened for it is not in the window" : "";
  const of = `${panes.length} pane${panes.length === 1 ? "" : "s"} of ${plane} in the window`;
  const said = [descriptions.length > 0 ? `${of}: ${descriptions.join("; ")}` : "", lost]
    .filter((part) => part !== "")
    .join("; ");
  return { panes: panes.length, said };
}

/** The last line `terminal` shows with anything on it, at most 80 characters of it: where a
 *  program that never printed a sentinel stopped (#6237). */
function lastLine(terminal: Terminal): string {
  const buffer = terminal.buffer.active;
  for (let y = buffer.length - 1; y >= 0; y--) {
    const line = buffer.getLine(y)?.translateToString(true) ?? "";
    if (line.trim() !== "") return line.slice(0, 80);
  }
  return "";
}

/** Whether `terminal` holds `needle` on its screen or in its history. */
function holds(terminal: Terminal, needle: string): boolean {
  const buffer = terminal.buffer.active;
  for (let y = buffer.length - 1; y >= 0; y--)
    if (buffer.getLine(y)?.translateToString(true).includes(needle)) return true;
  return false;
}

/** The frame after `terminal` next draws. */
function drawn(terminal: Terminal): Promise<number> {
  return new Promise((done) => {
    const once = terminal.onRender(() => {
      once.dispose();
      requestAnimationFrame(() => done(performance.now()));
    });
  });
}

/** The moment `count` frames from now have been presented. */
function framesOn(count: number): Promise<number> {
  return new Promise((done) => {
    const next = (left: number) =>
      requestAnimationFrame(() => (left <= 1 ? done(performance.now()) : next(left - 1)));
    next(count);
  });
}

function percentile(sorted: number[], at: number): number {
  if (sorted.length === 0) return NaN;
  const index = Math.min(sorted.length - 1, Math.floor((at / 100) * sorted.length));
  return sorted[index];
}

function summary(samples: number[]): Record<string, number> {
  const sorted = [...samples].sort((a, b) => a - b);
  return {
    samples: sorted.length,
    p50: percentile(sorted, 50),
    p99: percentile(sorted, 99),
    worst: sorted[sorted.length - 1],
  };
}

function sleep(ms: number): Promise<void> {
  return new Promise((done) => setTimeout(done, ms));
}

/** Resolves with what `find` finds, checked every frame, or fails after `patienceMs`, saying
 *  what never came where `missing` says it. */
function until<T>(
  find: () => T | null | undefined,
  patienceMs = 10_000,
  missing: () => string = () => "never appeared",
): Promise<T> {
  return new Promise((found, failed) => {
    const gaveUp = performance.now() + patienceMs;
    const look = () => {
      const it = find();
      if (it) found(it);
      else if (performance.now() > gaveUp) failed(new Error(missing()));
      else requestAnimationFrame(look);
    };
    look();
  });
}

/** A row of the new-chat dialog's Harness group, found by the words that name the group. */
function harnessRow(): Element | null {
  for (const group of document.querySelectorAll('[role="radiogroup"]')) {
    const named = (group.getAttribute("aria-labelledby") ?? "")
      .split(" ")
      .map((id) => document.getElementById(id)?.textContent?.trim() ?? "")
      .join(" ");
    if (named === "Harness") return group.querySelector('input[type="radio"]');
  }
  return null;
}

/** The jobs the benchmark can ask for. Each answers with numbers, never with an element. */
export type Plan =
  /** The next pane to open is what the jobs below measure. Then press `press`, if given: for
   *  `New tab`, which opens an empty pane (#4758), that pane's New shell too. */
  | { kind: "next pane"; press?: string }
  /** Types `type`, if given — what releases a `--wait-for-input` load — then measures from
   *  the first text the pane is sent after that until `sentinel` is painted. `bytes` is how
   *  much the load writes, for a rate. */
  | { kind: "painted"; sentinel: string; bytes: number; type?: string; patienceMs?: number }
  /** `count` keystrokes, each waiting for the harness to echo it back, one at a time. */
  | { kind: "keystrokes"; count: number; session?: number }
  /** Press a tab of one pane, and measure until that pane is back and has painted. A tab of
   *  any layout is `layout switch`'s. */
  | { kind: "switch"; tab: string; sentinel: string }
  /**
   * **A tab switch to a whole layout** (L2, #8795): press the tab whose id on the strip is
   * `tabId` (`window.ts`'s `tabInFront`: a name is no key, as every empty tab is called alike),
   * and measure until the frame
   * after everything it holds is back (`layoutShown`). A tab holds a layout (#4758), not one
   * chat: empty panes, several panes, a view, an artifact's page. `sentinels` are text a pane of
   * the tab has to show as well, one each: what a pane with a terminal printed. `patienceMs`, 30 s
   * unless said, is how long it waits. `switch` above stays as it is, for the series it records.
   */
  | { kind: "layout switch"; tabId: string; sentinels?: string[]; patienceMs?: number }
  /**
   * **Waits, pressing nothing, until the tab whose id is `tabId` is in front and shown whole**
   * (`layoutShown`, as `layout switch` ends), for getting somewhere and not timing it: an
   * artifact's tab just opened, whose page is opened a moment later. Another tab opened before
   * that is opened while the page's first open is still in flight (main's budget run, #8795).
   * `patienceMs`, 30 s unless said.
   */
  | { kind: "layout shown"; tabId: string; sentinels?: string[]; patienceMs?: number }
  /** Press a tab and wait only for its pane to open: for getting somewhere, not timing it.
   *  A session whose output has no sentinel in it has nothing a `switch` could wait for. */
  | { kind: "select tab"; tab: string }
  /**
   * **A pane switch** (L2, #8012): press the pane of `session`, another pane of the tab in front,
   * as a person's click does (`SessionPane`'s `take`, on `mousedown`), and measure until the
   * frame after the window has marked it focused with the keyboard in its terminal. Both panes
   * are on screen and drawn already, so that frame is the switch. `patienceMs`, 30 s unless
   * said, is how long it waits for the keyboard to arrive.
   */
  | { kind: "pane switch"; session: number; patienceMs?: number }
  /**
   * **Moves the pane of `session`, in the tab in front, to the right of tab `tab`'s pane**, as a
   * person does with placement mode (#4764): ⌘⇧M, a press on that tab, and its pane's right-hand
   * target. For getting shells into one tab, not timing it: `split` asks for a harness, which
   * the benchmark's plane declares none of, and so opens no pane (run 46358494406).
   * `patienceMs`, 10 s unless said, is how long each step waits for the window to answer.
   */
  | {
      kind: "move beside";
      session: number;
      tab: string;
      /** The session whose pane, of that tab's several, it goes beside (#8367): the tab's first
       *  pane that will take it unless said. */
      beside?: number;
      /** Which side of that pane: `right` unless said. */
      place?: "right" | "bottom";
      patienceMs?: number;
    }
  /** Split the pane in front, and measure until the new pane has painted. Only in a plane with a
   *  harness: in the benchmark's, Split right asks for one and opens nothing. */
  | {
      kind: "split";
      direction: "Split right" | "Split down";
      sentinel: string;
      /** How long it waits for the new pane to open, 30 s unless said. */
      patienceMs?: number;
    }
  /**
   * Switch to the project at `plane` through the project switcher (FR-27), and measure from
   * the press of its row until that project is in front (`shownMs`) and until the pane of the
   * chat in front over there has painted `sentinel` (`ms`); `drawnMs` is how much of that
   * went by before the window had drawn the switch, the rest being the engine's to paint it,
   * and `built` whether a pane was opened for it. The switcher is opened first, by
   * its key, and that is timed apart (`openMs`, the key to the frame its row is drawn in):
   * getting to the row is not the switch, and the two are different costs. `patienceMs` is how
   * long it waits for the paint once the project is in front, 60 s unless said: under the
   * driver's own patience (`e2e/switching.ts`), so a switch that never paints ends with this
   * job's trouble, which says what the window showed, and not with the driver's.
   */
  | { kind: "project switch"; plane: string; sentinel: string; patienceMs?: number }
  /** How many times the pane's terminal draws, over `ms`. */
  | { kind: "draw rate"; ms: number; session?: number }
  /**
   * Press New chat (`chat.new`) on the empty pane in front, which opens the new-chat dialog, and measure
   * until the frame after its Harness group lists a row (row L14, #4744): the person can choose
   * from then on. Not the strip's `+`: since #4758 that opens a tab of one empty pane, and no
   * dialog (#8340). `patienceMs`, 10 s unless said, is how long it looks for that pane. The
   * dialog is left open for the caller to close, and the empty pane under it with it.
   */
  | { kind: "dialog open"; press: "New chat"; patienceMs?: number };

async function work(plan: Plan): Promise<unknown> {
  switch (plan.kind) {
    case "next pane": {
      const opened = new Promise<number>((found) => {
        awaited = (session) => {
          awaited = undefined;
          subject = session;
          found(session);
        };
      });
      if (plan.press) button(plan.press).click();
      if (plan.press === NEW_TAB) await pressInTheEmptyPane(NEW_SHELL);
      const session = await Promise.race([opened, sleep(30_000).then(() => undefined)]);
      if (session === undefined)
        throw new Error(`no pane opened (in front: ${selectedTab() ?? "no tab"})`);
      return { session, tab: selectedTab() };
    }

    case "painted": {
      const one = pane();
      one.firstChunkAt = undefined;
      one.chunks = 0;
      one.characters = 0;
      const seen = painted(one.session, plan.sentinel);
      if (plan.type !== undefined) one.terminal.input(plan.type);
      const gave_up = sleep(plan.patienceMs ?? 120_000).then(() => undefined);
      const at = await Promise.race([seen, gave_up]);
      if (at === undefined) throw new Error(`${plan.sentinel} was never painted`);
      const from = one.firstChunkAt;
      if (from === undefined) throw new Error("the pane was sent nothing at all");
      const ms = at - from;
      return {
        ms,
        bytes: plan.bytes,
        megabytesPerSecond: plan.bytes / 1e6 / (ms / 1000),
        chunks: one.chunks,
        characters: one.characters,
      };
    }

    case "keystrokes": {
      const one = pane(plan.session);
      const samples: number[] = [];
      for (let n = 0; n < plan.count; n++) {
        const typed = `k${n}-${Math.random().toString(36).slice(2, 8)}`;
        const echo = `you said: ${typed}`;
        const seen = painted(one.session, echo);
        const from = performance.now();
        // What xterm.js does with a key press: `onData` fires, and the pane sends it on.
        one.terminal.input(`${typed}\r`);
        const at = await Promise.race([seen, sleep(20_000).then(() => undefined)]);
        if (at === undefined) throw new Error(`the harness never echoed ${typed}`);
        samples.push(at - from);
        // A person does not type at the speed of a loop.
        await sleep(25);
      }
      return { ...summary(samples), samples_ms: samples };
    }

    case "select tab": {
      const showing = new Set(onScreen().keys());
      const opened = new Promise<number>((found) => {
        awaited = (session) => {
          if (showing.has(session)) return;
          awaited = undefined;
          subject = session;
          found(session);
        };
      });
      const from = performance.now();
      tabButton(plan.tab).click();
      const session = await Promise.race([opened, sleep(30_000).then(() => undefined)]);
      if (session === undefined) throw new Error(`tab ${plan.tab} showed no pane`);
      return { session, ms: performance.now() - from };
    }

    case "project switch": {
      // The key, as the window's capture listener receives it (`switcherKey.ts`).
      const pressed = performance.now();
      window.dispatchEvent(
        new KeyboardEvent(
          "keydown",
          onAMac()
            ? { key: "p", metaKey: true, bubbles: true, cancelable: true }
            : { key: "P", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true },
        ),
      );
      const row = await until(() =>
        document.getElementById(`palette-row-project.select:${plan.plane}`),
      );
      const listed = await new Promise<number>((done) =>
        requestAnimationFrame(() => done(performance.now())),
      );
      // Every pane on screen is the project in front's, and every one of them goes: so the
      // pane being timed is the first to open after the press, whatever its session. **It is
      // armed the moment it opens**, inside `paneOpened`, because the history it is sent can
      // arrive while this job is still waiting for the tab — and text that went by before the
      // pane was armed is a sentinel this job would wait for forever. **Armed by its terminal,
      // not its session**: the project it leaves may still have a pane of that number on
      // screen as it opens (every `switch-<n>` project's chat is session 1, #6183). **And only
      // a pane of the project switched to** (#6198): a pane another project opens meanwhile is
      // not this switch's.
      let armed: Pane | undefined;
      const opened = new Promise<{ pane: Pane; at: number }>((found) => {
        awaited = (_session, terminal) => {
          const one = open.get(terminal);
          if (one === undefined || one.plane !== plan.plane) return;
          awaited = undefined;
          armed = one;
          paintedIn(one, plan.sentinel, (at) => found({ pane: one, at }));
        };
      });
      const from = performance.now();
      const opensBefore = opens;
      // **When the window had drawn the switch**, apart from when the engine had painted it: an
      // observer is told of the tab's new mark as soon as the script that made it has finished,
      // which is after React has committed the project in front and run what follows a commit.
      // From there to the frame is the engine's styling, layout and paint.
      let drawnAt: number | undefined;
      const strip = document.querySelector(PROJECTS);
      const marked = new MutationObserver(() => {
        const front = `[role="tab"][aria-selected="true"][data-directory="${CSS.escape(plan.plane)}"]`;
        if (drawnAt === undefined && strip?.querySelector(front)) drawnAt = performance.now();
      });
      if (strip)
        marked.observe(strip, {
          subtree: true,
          attributes: true,
          attributeFilter: ["aria-selected"],
        });
      const drawnMs = () => {
        marked.disconnect();
        return drawnAt === undefined ? undefined : drawnAt - from;
      };
      row.click();
      const shown = await until(() =>
        document.querySelector(
          `${PROJECTS} [role="tab"][aria-selected="true"][data-directory="${CSS.escape(plan.plane)}"]`,
        ),
      ).then(
        () => new Promise<number>((done) => requestAnimationFrame(() => done(performance.now()))),
      );
      // **Then whichever comes first** (#6183): the sentinel sent to the pane that opened, or a
      // pane of the project switched to, in the window, that holds it, however it got there.
      // **A project that was in front before still has its pane** (`PlaneView`): nothing opens,
      // and what it printed is in its terminal already, so its paint is the terminal's next draw,
      // or two frames on where it has nothing to draw again. **So has a kept terminal its view
      // puts back** (`keptTerminals.ts`), which may be after the strip has marked the switch, and
      // which is sent nothing: it has it all. **Known by its project, not by whether it was in
      // the window before the press, nor by its session** (#6198): the project being left may
      // hold the same sentinel for a frame or two, and a session number is only half of which
      // chat it is. `built` says whether the pane that painted was opened for the switch.
      // **Or the project's tab in front is not a chat** (#6200): a view, or the empty pane of a
      // project with no chats, which nothing will ever paint, said as soon as the window shows it.
      let looking = true;
      const arrived = await Promise.race([
        opened,
        heldOnScreen(plan.sentinel, plan.plane, () => looking),
        nothingToOpen(
          () => looking,
          () => armed !== undefined,
        ).then((front) => ({ front })),
        sleep(plan.patienceMs ?? 60_000).then(() => undefined),
      ]);
      looking = false;
      awaited = undefined;
      // Whichever won, the pane armed is waiting for nothing now.
      if (armed !== undefined) armed.waiting = undefined;
      if (arrived !== undefined && "front" in arrived) {
        drawnMs();
        throw new Error(
          `project ${plan.plane} is in front with no pane to open: its tab in front is ${arrived.front}`,
        );
      }
      if (arrived === undefined) {
        const showed = whatTheWindowShowed(plan.plane, plan.sentinel, armed);
        const why = showed.said === "" ? "" : `: ${showed.said}`;
        throw new Error(
          armed !== undefined || showed.panes > 0
            ? `the pane never painted ${plan.sentinel}${why}`
            : `project ${plan.plane} showed no pane`,
        );
      }
      subject = arrived.pane.session;
      return {
        session: arrived.pane.session,
        openMs: listed - pressed,
        shownMs: shown - from,
        ms: Math.max(arrived.at, shown) - from,
        drawnMs: drawnMs(),
        built: arrived.pane.ordinal > opensBefore,
      };
    }

    case "switch":
    case "split": {
      // A split redraws the pane it splits as well, so the pane being timed is the first one
      // to open for a session that was not already on screen.
      const showing = new Set(onScreen().keys());
      let mine: typeof awaited;
      const opened = new Promise<number>((found) => {
        mine = (session) => {
          if (showing.has(session)) return;
          awaited = undefined;
          subject = session;
          found(session);
        };
        awaited = mine;
      });
      const from = performance.now();
      if (plan.kind === "switch") {
        tabButton(plan.tab).click();
      } else {
        button(plan.direction).click();
      }
      const session = await Promise.race([
        opened,
        sleep((plan.kind === "split" ? plan.patienceMs : undefined) ?? 30_000).then(() => {
          // **Only its own wait** (main's budget run, job 144880330642): this give-up runs out
          // whether the pane came or not, and by then `awaited` can be a later job's. A switch
          // answered thirty seconds before cleared the next `next pane`'s wait, whose shell
          // opened in the tab in front and was never heard.
          if (awaited === mine) awaited = undefined;
          return undefined;
        }),
      ]);
      if (session === undefined)
        throw new Error(
          plan.kind === "split"
            ? `${plan.direction} opened no pane: in a plane with no harness it asks for one`
            : `tab ${plan.tab} showed no pane`,
        );
      const tab = selectedTab();
      const back = pane(session);
      if (back.shownAgain) {
        // **A kept chat comes back drawn** (`keptTerminals.ts`): its screen is the one it had,
        // so the switch is over at the first frame that shows it.
        back.shownAgain = false;
        const shownAt = await new Promise<number>((found) =>
          requestAnimationFrame(() => found(performance.now())),
        );
        return { session, tab, ms: shownAt - from, kept: true };
      }
      const at = await Promise.race([
        painted(session, plan.sentinel),
        sleep(30_000).then(() => undefined),
      ]);
      if (at === undefined) throw new Error(`the pane never painted ${plan.sentinel}`);
      return { session, tab, ms: at - from };
    }

    case "layout shown": {
      let left = "nothing drawn yet";
      const back = await until(
        () => {
          const now = layoutShown(plan.tabId, plan.sentinels ?? []);
          if (typeof now !== "string") return now;
          left = now;
          return undefined;
        },
        plan.patienceMs ?? 30_000,
        () => `tab ${plan.tabId} was never shown whole: ${left}`,
      );
      return { tabId: plan.tabId, panes: back.panes };
    }

    case "layout switch": {
      const pressed = stripTabOf(plan.tabId);
      if (pressed === null) throw new Error(`no tab ${plan.tabId} is on the strip`);
      // A kept terminal is put back by the press: a mark left from before it says nothing.
      for (const one of open.values()) one.shownAgain = false;
      let left = "nothing drawn yet";
      const from = performance.now();
      pressed.click();
      const back = await until(
        () => {
          const now = layoutShown(plan.tabId, plan.sentinels ?? []);
          if (typeof now !== "string") return now;
          left = now;
          return undefined;
        },
        plan.patienceMs ?? 30_000,
        () => `tab ${plan.tabId} never came back whole: ${left}`,
      );
      // **The frame after it**: the next, for what the window has drawn; for a terminal that was
      // made again and printed its text anew, its own next draw or two frames, as `heldOnScreen`.
      const at =
        back.printed.length === 0
          ? await framesOn(1)
          : await Promise.all(
              back.printed.map((terminal) => Promise.race([drawn(terminal), framesOn(2)])),
            ).then((all) => Math.max(...all));
      return { tabId: plan.tabId, ms: at - from, panes: back.panes };
    }

    case "move beside": {
      const patience = plan.patienceMs ?? 10_000;
      const moved = pane(plan.session);
      const there = tabButton(plan.tab).closest(`[${DROP_TAB}]`);
      const id = there?.getAttribute(DROP_TAB);
      if (there == null || id == null)
        throw new Error(`tab ${plan.tab} is no tab a pane can go to`);
      // ⌘⇧M on the pane's own terminal, which picks the focused pane up.
      moved.terminal.focus();
      const chord = shortcut("pane.move").chords[onAMac() ? "mac" : "other"][0];
      (document.activeElement ?? document.body).dispatchEvent(keystroke(chord));
      // Held once placement mode draws its targets (the strip's New tab, at least): only then
      // does it hear the press on a tab.
      await until(
        () => document.querySelector(`[${PLACE_TARGET}]`),
        patience,
        () => `the pane of session ${plan.session} was not picked up`,
      );
      await new Promise((drawn) => requestAnimationFrame(drawn));
      // A press on the tab brings it forward while the pane is held, and draws its targets.
      const pointer = typeof PointerEvent === "function" ? PointerEvent : MouseEvent;
      const pressTheTab = () =>
        there.dispatchEvent(
          new pointer("pointerdown", { bubbles: true, cancelable: true, button: 0 }),
        );
      pressTheTab();
      // Pressed again while it has not come forward: placement mode listens for the press from
      // an effect, which a window under load may not have run by the first one.
      const place = plan.place ?? "right";
      // A target is keyed by its pane (`paneDrag.tsx`'s `targetKey`): `tab:pane:place`.
      const targets = () => {
        if (plan.beside === undefined) return `[${PLACE_TARGET}$=":${place}"]`;
        const frame = onScreen().get(plan.beside)?.terminal.element?.closest(`[${DROP_PANE}]`);
        const key = `${frame?.getAttribute(DROP_TAB)}:${frame?.getAttribute(DROP_PANE)}`;
        return frame == null ? undefined : `[${PLACE_TARGET}="${key}:${place}"]`;
      };
      let pressedAt = performance.now();
      const right = await until(
        () => {
          const these = targets();
          const found =
            these === undefined
              ? undefined
              : [...document.querySelectorAll<HTMLButtonElement>(these)].find(
                  (one) => !one.disabled && one.getAttribute("aria-disabled") !== "true",
                );
          if (found === undefined && performance.now() - pressedAt > 250) {
            pressTheTab();
            pressedAt = performance.now();
          }
          return found;
        },
        patience,
        () =>
          plan.beside === undefined
            ? `tab ${plan.tab}'s pane offered no place ${place === "right" ? "to its right" : "below it"} for session ${plan.session}`
            : `tab ${plan.tab} offered no place ${place === "right" ? "right of" : "below"} session ${plan.beside}'s pane for session ${plan.session}`,
      );
      right.click();
      await until(
        () => {
          const one = onScreen().get(plan.session);
          return one?.terminal.element?.closest(`[${DROP_TAB}]`)?.getAttribute(DROP_TAB) === id;
        },
        patience,
        () => `session ${plan.session} never landed in tab ${plan.tab}`,
      );
      subject = plan.session;
      return { session: plan.session, tab: id };
    }

    case "pane switch": {
      const one = onScreen().get(plan.session);
      const element = one?.terminal.element;
      if (one === undefined || element === undefined)
        throw new Error(`no pane of session ${plan.session} is on screen`);
      const taken = () =>
        element.closest(".pane-frame")?.hasAttribute("data-focused") === true &&
        element.contains(document.activeElement);
      // **Seen the moment it happens**, not at the next frame's look: the frame's mark by an
      // observer, the keyboard by `focusin`, and the frame after that is the switch's end.
      const frame = element.closest(".pane-frame") ?? element;
      let looking: () => void = () => undefined;
      const took = new Promise<true>((done) => {
        looking = () => {
          if (taken()) done(true);
        };
      });
      const marked = new MutationObserver(() => looking());
      marked.observe(frame, { attributes: true, attributeFilter: ["data-focused"] });
      document.addEventListener("focusin", looking);
      // On the pane's holder, where `take` listens, and not inside xterm's own element: there a
      // press with no release behind it would start a selection that never ends.
      const holder = element.closest('[data-testid="pane"]') ?? element;
      const from = performance.now();
      holder.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
      looking();
      const arrived = await Promise.race([
        took,
        sleep(plan.patienceMs ?? 30_000).then(() => false as const),
      ]);
      marked.disconnect();
      document.removeEventListener("focusin", looking);
      if (!arrived) throw new Error(`the pane of session ${plan.session} never took the keyboard`);
      const at = await new Promise<number>((done) =>
        requestAnimationFrame(() => done(performance.now())),
      );
      subject = plan.session;
      return { session: plan.session, ms: at - from };
    }

    case "dialog open": {
      const press = await inTheEmptyPane(plan.press, plan.patienceMs ?? 10_000);
      const from = performance.now();
      press.click();
      await until(() => harnessRow());
      const at = await new Promise<number>((done) =>
        requestAnimationFrame(() => done(performance.now())),
      );
      return { ms: at - from };
    }

    case "draw rate": {
      const one = pane(plan.session);
      let draws = 0;
      const counting = one.terminal.onRender(() => {
        draws += 1;
      });
      const wasCount = frames.count;
      const from = performance.now();
      await sleep(plan.ms);
      const over = (performance.now() - from) / 1000;
      counting.dispose();
      return {
        seconds: over,
        draws,
        drawsPerSecond: draws / over,
        framesPerSecond: (frames.count - wasCount) / over,
      };
    }
  }
}

/** How long a job is given unless its driver says: the driver's own default wait. */
const JOB_PATIENCE_MS = 600_000;

/** Everything the benchmark can ask of the window. */
export type Bench = {
  /**
   * Starts `plan`, the window's one job at a time. **It ends by `withinMs`** (ten minutes unless
   * said), finished or not, with trouble that says so: a job waiting for something that never
   * comes would otherwise hold the window after its driver gave up, and refuse every job after it
   * (run 46358494406). The driver gives it the time it waits itself.
   */
  begin(plan: Plan, withinMs?: number): void;
  poll(): Job;
  /** Starts, or restarts, watching how long a frame takes. */
  watchFrames(): void;
  /** What the frames have done since `watchFrames`. */
  frames(): {
    seconds: number;
    count: number;
    longestGapMs: number;
    /** Every gap between two frames, in the order they came. */
    gapsMs: number[];
    framesPerSecond: number;
    /** A window that is not visible draws no frames at all, which is no measurement. */
    visible: boolean;
  };
  /** Draws panes opened from now on with this renderer. */
  drawWith(kind: Renderer): void;
  /** The panes on screen: what each is drawing with, its size, and what it has been sent. */
  panes(): {
    session: number;
    renderer?: Renderer;
    active?: boolean;
    trouble?: string;
    columns: number;
    rows: number;
    chunks: number;
    characters: number;
    /** The history row at the top of the screen: 0 is the oldest, and it grows downwards. */
    scrolledTo: number;
    /** Which mouse events the program has asked the terminal to report. */
    mouseTracking: string;
  }[];
  /** Types into a pane, the way a key press does. */
  type(session: number, text: string): void;
  /** The session of the pane the last `next pane`, `switch` or `split` job opened. */
  subject(): number | undefined;
  /** Sets the pane's terminal — and so its session's program — to this size. */
  resize(session: number, columns: number, rows: number): void;
  /** Presses a button by its label or its text. */
  press(name: string): void;
  /** Clicks a pane, which makes it the focused one: the one the next split splits. */
  focus(session: number): void;
  /** The end of what a pane has been sent, for working out why a job is still waiting. */
  tail(session: number): { tail: string; waitingFor?: string; seen?: boolean };
  /** Every slot each region's content has been put in since the page started, in order —
   *  `{ explorer: ["region-right"] }` for a window that never drew it anywhere else. */
  regionsSeen(): Record<string, string[]>;
  /** Every `data-cause` drawn since the page started, each once, in the order first drawn:
   *  inserted with an element, or set on one already there (`watchCauses`). */
  causesSeen(): string[];
};

const bench: Bench = {
  begin(plan, withinMs = JOB_PATIENCE_MS) {
    if (job.running) throw new Error("a job is already running");
    job = { running: true };
    const mine = job;
    let outOfTime: ReturnType<typeof setTimeout> | undefined;
    Promise.race([
      work(plan),
      new Promise<never>((_, failed) => {
        outOfTime = setTimeout(() => {
          // What it was waiting for can come later: it is no longer this job's.
          awaited = undefined;
          failed(new Error(`${plan.kind} did not finish within ${withinMs} ms`));
        }, withinMs);
      }),
    ])
      .finally(() => clearTimeout(outOfTime))
      .then(
        (result) => {
          mine.running = false;
          mine.result = result;
        },
        (err: unknown) => {
          mine.running = false;
          mine.trouble = err instanceof Error ? err.message : String(err);
        },
      );
  },
  poll: () => ({ ...job }),
  watchFrames() {
    frames.loop += 1;
    frames.from = performance.now();
    frames.count = 0;
    frames.longestGapMs = 0;
    frames.last = 0;
    frames.gaps = [];
    requestAnimationFrame(watch(frames.loop));
  },
  frames() {
    const seconds = (performance.now() - frames.from) / 1000;
    return {
      seconds,
      count: frames.count,
      longestGapMs: frames.longestGapMs,
      gapsMs: [...frames.gaps],
      framesPerSecond: frames.count / seconds,
      visible: document.visibilityState === "visible",
    };
  },
  drawWith,
  panes: () =>
    [...onScreen().values()].map((one) => ({
      session: one.session,
      renderer: one.drawing?.renderer,
      active: one.drawing?.active,
      trouble: one.drawing?.trouble,
      columns: one.terminal.cols,
      rows: one.terminal.rows,
      chunks: one.chunks,
      characters: one.characters,
      scrolledTo: one.terminal.buffer.active.viewportY,
      mouseTracking: one.terminal.modes.mouseTrackingMode,
    })),
  type(session, text) {
    pane(session).terminal.input(text);
  },
  subject: () => subject,
  resize(session, columns, rows) {
    pane(session).terminal.resize(columns, rows);
  },
  press(name) {
    button(name).click();
  },
  tail(session) {
    const one = pane(session);
    return {
      tail: one.tail.slice(-400),
      waitingFor: one.waiting?.needle,
      seen: one.waiting?.seen,
    };
  },
  focus(session) {
    const found = document.querySelector(`[data-testid="pane"][data-session="${session}"]`);
    if (!found) throw new Error(`no pane is showing session ${session}`);
    (found as HTMLElement).click();
  },
  regionsSeen: () => structuredClone(seen),
  causesSeen: () => [...causes],
};

/** What each region is drawn as: the element its content puts in a slot. */
const REGION_CONTENT = '[data-testid="explorer"], .region-views[data-region="aside"]';

/** Every slot each region's content has been mounted in, in order. */
const seen: Record<string, string[]> = {};

/**
 * **Where every region has ever been drawn** (M6.9's scenario, `layout.layout.e2e.ts`).
 *
 * A layout that arrived after the first paint would be drawn twice: the default arrangement
 * first, then the operator's. The second drawing is the one any later assertion sees, so an
 * assertion about where a region IS cannot tell the two apart. This can: it is attached before
 * React renders anything, and it writes down every slot a region's content is inserted into,
 * so a region that was ever in the wrong place has two entries.
 */
function watchRegions(): void {
  new MutationObserver((records) => {
    for (const record of records) {
      for (const node of record.addedNodes) {
        if (!(node instanceof Element)) continue;
        const found = [...(node.matches(REGION_CONTENT) ? [node] : [])];
        found.push(...node.querySelectorAll(REGION_CONTENT));
        for (const one of found) {
          // The attention region's views are its content since #1678, named by their region.
          const region = one.getAttribute("data-testid") ?? one.getAttribute("data-region") ?? "";
          const slot = one.closest('[data-panel][id^="region-"]')?.id ?? "nowhere";
          const list = (seen[region] ??= []);
          if (list.at(-1) !== slot) list.push(slot);
        }
      }
    }
  }).observe(document, { childList: true, subtree: true });
}

/** Every `data-cause` drawn since the page started (`watchCauses`). */
const causes: string[] = [];

/**
 * **Every cause a line was ever drawn for** (#1291's follow-up, `gone-kept.layout.e2e.ts`).
 *
 * A Notice that was dismissed must never be drawn, not for one frame: a launch that drew it and
 * then read the dismissal would flash it. An assertion after the window settled sees the same
 * page either way. This, attached before React renders, writes down every `data-cause` that is
 * inserted (with the element, or inside it) or set on an element already there, each value once,
 * whatever became of the element after: so a cause that was ever drawn is in `seen`.
 */
export function watchCauses(root: Node, seen: string[]): MutationObserver {
  const note = (cause: string | null) => {
    if (cause !== null && !seen.includes(cause)) seen.push(cause);
  };
  const watcher = new MutationObserver((records) => {
    for (const record of records) {
      if (record.type === "attributes") {
        // The value it was changed from too: a cause inserted and changed in one task is
        // read here only after both, so its first value is this record's old one.
        note(record.oldValue);
        if (record.target instanceof Element) note(record.target.getAttribute("data-cause"));
        continue;
      }
      for (const node of record.addedNodes) {
        if (!(node instanceof Element)) continue;
        if (node.hasAttribute("data-cause")) note(node.getAttribute("data-cause"));
        for (const one of node.querySelectorAll("[data-cause]"))
          note(one.getAttribute("data-cause"));
      }
    }
  });
  watcher.observe(root, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeOldValue: true,
    attributeFilter: ["data-cause"],
  });
  return watcher;
}

declare global {
  interface Window {
    charterBench?: Bench;
  }
}

/** Puts the seam on `window`, in the `e2e` build and nowhere else. */
export function attach(): void {
  if (!measuring) return;
  window.charterBench = bench;
  watchRegions();
  watchCauses(document, causes);
}
