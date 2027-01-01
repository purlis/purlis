// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a story's `play` function checks that axe cannot** (#2901, `docs/component-stories.md`).
 * Each asserts what a person sees, from the page, never a component's internals.
 */

import type { Decorator } from "@storybook/react-vite";
import { createElement, useEffect, useRef, type ReactNode } from "react";
import { expect, userEvent, waitFor } from "storybook/test";
import { cellInTest } from "../.storybook/matrix";
import { clockNow, clockPinned, pinClock } from "./rowClock";
import { DEFAULT_TEXT, PHONE_TEXT, drawWindowText } from "./textDefaults";

/** The global the screenshot gate puts its picture-taker on (`.storybook/screenshots.setup.ts`),
 *  only where pictures are taken. */
export const PICTURE_GLOBAL = "__PURLIS_STORY_PICTURE__";

/**
 * **The story's picture is taken now**, not after its `play` function: for a story whose `play`
 * ends with what it pictures gone, such as a dialog it answers. Compared with the story's
 * baseline as the screenshot gate compares it, once: the gate takes no picture after `play`.
 * Where no picture is taken (a local run, a cell that is not pictured, `screenshot: false`), it
 * does nothing.
 */
export async function pictureNow(): Promise<void> {
  const take = (globalThis as Record<string, unknown>)[PICTURE_GLOBAL];
  if (typeof take === "function") await (take as () => Promise<void>)();
}

/**
 * **Each story frame that does not stand at the top of what it is drawn in, on a whole pixel**
 * (#5463), one entry for each `[data-story-frame]` under `inside`. A frame drawn on a line of
 * text sits on that line's baseline, so its top would move with whatever baseline its story's
 * content gives it, by a fraction of a pixel as often as not, and its picture would take a row
 * more. Measured exactly, with no tolerance: a fraction is the fault, and both engines lay out
 * in whole sixty-fourths, so a frame at its line's top measures 0 from it.
 */
export function framesOffTheirLine(inside: ParentNode = document): string[] {
  return [...inside.querySelectorAll("[data-story-frame]")].flatMap((frame) => {
    const line = frame.parentElement;
    if (line === null) return [];
    const { top } = frame.getBoundingClientRect();
    // The top of the line's content box: past its border and its padding, where the frame goes.
    const drawn = getComputedStyle(line);
    const lineTop =
      line.getBoundingClientRect().top +
      parseFloat(drawn.borderTopWidth) +
      parseFloat(drawn.paddingTop);
    const off: string[] = [];
    if (top !== lineTop)
      off.push(`the story's frame stands ${top - lineTop} px below the top of its line`);
    if (!Number.isInteger(top)) off.push(`the story's frame's top is at ${top} px, between pixels`);
    return off;
  });
}

/** **The story's frame stands at the top of its line**, as `framesOffTheirLine` measures it;
 *  `step` names where in the story. */
export function expectFrameOnItsLine(inside: ParentNode, step: string): void {
  const off = framesOffTheirLine(inside);
  if (off.length > 0) throw new Error(`${step}: ${off.join("; ")}`);
}

/** The global the story tests put their window-sizer on (`.storybook/cell.setup.ts`). */
export const WINDOW_GLOBAL = "__PURLIS_STORY_WINDOW__";

/** The global the story tests put the engine's press on (`.storybook/at-rest.setup.ts`). */
export const ENGINE_PRESS_GLOBAL = "__PURLIS_STORY_ENGINE_PRESS__";

/**
 * **A press with the engine's own pointer** (#5063), which a story's `userEvent` is not: that one
 * only dispatches events, and leaves no `:hover` behind. The pointer stays on `element` for the
 * rest of the story. Says whether it pressed: only a story test can, never Storybook's own page,
 * where the pointer is the person's.
 */
export async function pressWithTheEnginesPointer(element: Element): Promise<boolean> {
  const press = (globalThis as Record<string, unknown>)[ENGINE_PRESS_GLOBAL];
  if (typeof press !== "function") {
    if (cellInTest() !== undefined)
      throw new Error("a story test has no engine's press (.storybook/at-rest.setup.ts)");
    return false;
  }
  await (press as (element: Element) => Promise<void>)(element);
  return true;
}

/** The global the story tests put the engine's keyboard on (`.storybook/at-rest.setup.ts`). */
export const ENGINE_KEYS_GLOBAL = "__PURLIS_STORY_ENGINE_KEYS__";

/**
 * **Keys on the engine's own keyboard** (#5993), which a story's `userEvent` is not: that one only
 * dispatches events, and does nothing the browser does for a key it has no copy of, such as ↑ and
 * ↓ moving a box of lines' caret a line. `keys` are written as `userEvent.keyboard`'s are. Says
 * whether it pressed them: only a story test can, never Storybook's own page.
 */
export async function keysOnTheEnginesKeyboard(keys: string): Promise<boolean> {
  const press = (globalThis as Record<string, unknown>)[ENGINE_KEYS_GLOBAL];
  if (typeof press !== "function") {
    if (cellInTest() !== undefined)
      throw new Error("a story test has no engine's keyboard (.storybook/at-rest.setup.ts)");
    return false;
  }
  await (press as (keys: string) => Promise<void>)(keys);
  return true;
}

/** The global the story tests put the engine's wheel on (`.storybook/at-rest.setup.ts`). */
export const ENGINE_WHEEL_GLOBAL = "__PURLIS_STORY_ENGINE_WHEEL__";

/** How far a wheel turns, in px: down or to the right when more than 0. */
export type WheelTurn = { x: number; y?: number } | { x?: number; y: number };

/**
 * **The engine's own wheel, turned over `element`** (#10940), at its centre: a `WheelEvent` a
 * script dispatches scrolls nothing, so only this one says which box takes it. Says whether it
 * turned: only a story test can, never Storybook's own page, where the wheel is the person's.
 */
export async function turnTheEnginesWheel(element: Element, by: WheelTurn): Promise<boolean> {
  const turn = (globalThis as Record<string, unknown>)[ENGINE_WHEEL_GLOBAL];
  if (typeof turn !== "function") {
    if (cellInTest() !== undefined)
      throw new Error("a story test has no engine's wheel (.storybook/at-rest.setup.ts)");
    return false;
  }
  await (turn as (element: Element, by: WheelTurn) => Promise<void>)(element, by);
  return true;
}

/** The short window the operator's complaint was of (#3389): about 500 px tall. */
export const SHORT_WINDOW = { width: 800, height: 500 } as const;

/** A window short enough that 6vh is under 24 px, so the dialog's top is held by the floor. */
export const SHORTEST_WINDOW = { width: 800, height: 360 } as const;

/**
 * **The story's window is `height` px tall** (and `width` px wide), for the rest of its `play`:
 * a story that checks where something sits against a short window, such as a dialog's fixed
 * top and the 24 px it keeps clear of the bottom (#3510). The window is put back to its size
 * after the story. Says whether it was resized: only a story test can, never Storybook's own
 * page, where the window is the person's.
 */
export async function inAWindow(width: number, height: number): Promise<boolean> {
  const size = (globalThis as Record<string, unknown>)[WINDOW_GLOBAL];
  if (typeof size !== "function") {
    // In a story test the window is always resizable: a sizer missing there is a broken setup,
    // which would quietly check the tall window again.
    if (cellInTest() !== undefined)
      throw new Error("a story test has no window sizer (.storybook/cell.setup.ts)");
    return false;
  }
  await (size as (width: number, height: number) => Promise<void>)(width, height);
  await waitFor(() => {
    if (window.innerHeight !== height) throw new Error("not resized yet");
  });
  await nextFrame();
  return true;
}

/**
 * **A story taller than its window is pictured whole** (#10265): a component's `afterEach`, which
 * runs after the story's `play` and before its picture. The browser draws only what its window
 * holds, so the rest of a taller frame came out blank and its baseline checked nothing there. The
 * window grows to the frame only here, so `play` checks the focus in the window a person has.
 *
 * **And with no pointer on it.** `userEvent.click` leaves a pointer that is not there on what it
 * pressed, drawn hovered until the engine's own pointer moves, which WebKit does when it will
 * (#7853): the same story was pictured with the shade on one run and without it on the next.
 */
export async function picturedWhole(): Promise<void> {
  for (const hovered of document.querySelectorAll("[data-hovered]"))
    await userEvent.unhover(hovered, { pointerEventsCheck: 0 });
  const frames = document.querySelectorAll("[data-story-frame]");
  const frame = frames[frames.length - 1];
  if (frame === undefined) return;
  const foot = Math.ceil(frame.getBoundingClientRect().bottom + window.scrollY);
  if (foot > window.innerHeight) await inAWindow(window.innerWidth, foot);
}

/** The share of the window's height a dialog's top sits below the window's top (R2, 6vh). */
const DIALOG_TOP_SHARE = 0.06;

/** How tall `length` (a token, `var(--space-7)`) is drawn in this cell, in px. */
function lengthOf(length: string): number {
  const probe = document.createElement("div");
  probe.style.position = "absolute";
  probe.style.blockSize = length;
  document.body.append(probe);
  const px = probe.getBoundingClientRect().height;
  probe.remove();
  return px;
}

/**
 * **The dialog sits where R2 anchors it** (#3389, #3510): its top at 6vh of the window, never
 * closer than `--space-7` (24 px at the default text size), and its bottom that far or more above
 * the window's bottom, so neither its header nor its footer leaves the window, however short.
 */
export function expectAnchored(dialog: Element): void {
  const clear = lengthOf("var(--space-7)");
  // An unresolved token measures 0, which would weaken both checks to nothing.
  if (!(clear > 0)) throw new Error("--space-7 measures 0 px here: the theme's tokens are not set");
  const box = dialog.getBoundingClientRect();
  const top = Math.max(clear, DIALOG_TOP_SHARE * window.innerHeight);
  const floor = window.innerHeight - clear;
  if (Math.abs(box.top - top) > 1)
    throw new Error(
      `the dialog's top is at ${box.top} px, not at ${top} px of a ${window.innerHeight} px window`,
    );
  if (box.bottom > floor + 0.5)
    throw new Error(
      `the dialog's bottom is at ${box.bottom} px, past ${floor} px of a ${window.innerHeight} px window`,
    );
}

/** The next frame drawn. */
const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

/** How long the keyboard may take to land: an engine may move it a frame or more late. */
const LANDS_WITHIN_MS = 3_000;

/**
 * **The keyboard lands on `target`** (`step` names where in the story). Waits for it, as an
 * engine moves the focus a frame or more after the key that asked for it; throws naming the step
 * and what has the focus instead, so a failure says where the keyboard went.
 *
 * It has landed once the frame after the focus moved is drawn: a collection brings the row it
 * moved the keyboard to into sight on that frame (React Aria's `useSelectableCollection` scrolls
 * in a `requestAnimationFrame`), so `expectFocusInSight` right after checks what a person sees,
 * not the list before it scrolled (#4103).
 */
export async function untilFocused(target: () => Element | null, step: string): Promise<void> {
  await untilTheKeyboard(target, step, "on", (wanted, at) => at === wanted);
}

/**
 * **The button pressed shows its work** (#10789), which it does 150 ms after the press. A story that
 * ends on a press still under way waits for it: the browser's picture of a page whose mark starts
 * turning while the picture is taken never comes back.
 */
export async function untilAtWork(button: () => Element): Promise<void> {
  await waitFor(() => expect(button()).toHaveAttribute("data-pending"));
}

/**
 * **The keyboard lands in `target`**, on it or on anything inside it (`step` names where in the
 * story): a surface that puts the keyboard on one of its own (a popover's card, a submenu) as it
 * opens. Waits and fails as `untilFocused` does (#3610).
 */
export async function untilFocusWithin(target: () => Element | null, step: string): Promise<void> {
  await untilTheKeyboard(target, step, "in", (wanted, at) => at !== null && wanted.contains(at));
}

/** Waits until `holds` says the keyboard is where `target` wants it, `on` it or `in` it, then
 *  for the next frame, which brings it into sight. */
async function untilTheKeyboard(
  target: () => Element | null,
  step: string,
  where: "on" | "in",
  holds: (wanted: Element, at: Element | null) => boolean,
): Promise<void> {
  try {
    await waitFor(
      () => {
        const wanted = target();
        if (wanted === null || !holds(wanted, document.activeElement)) throw new Error("not yet");
      },
      { timeout: LANDS_WITHIN_MS },
    );
  } catch {
    let wanted: Element | null = null;
    try {
      wanted = target();
    } catch {
      // Not drawn: said below.
    }
    const at = document.activeElement;
    const on = at === null || at === document.body ? "nothing" : describe(at);
    throw new Error(
      `${step}: the keyboard is on ${on}, not ${where} ` +
        (wanted === null ? "an element that is not drawn" : describe(wanted)),
    );
  }
  // The frame the engine scrolls the focus into sight on: its callback was asked for as the focus
  // moved, before this one, so it has run once this one does.
  await nextFrame();
}

/** How long a surface may take to arrive: WebKit draws the next frame late in a busy run. */
const SETTLES_WITHIN_MS = 3_000;

/**
 * **The surface `inside` is on has settled** (#3414): a popover or a menu done arriving (React
 * Aria's `data-entering` gone, none of its animations running) and placed, its box the same on
 * two frames running. For a story that pictures a surface while it is open, as a picture taken
 * while it fades in or moves to its place differs run to run.
 */
export async function untilSettled(inside: Element): Promise<void> {
  const surface = inside.closest('[data-scope="popover"][data-part="root"]') ?? inside;
  let was: DOMRect | undefined;
  await waitFor(
    async () => {
      if (surface.hasAttribute("data-entering")) throw new Error("still arriving");
      if (surface.getAnimations({ subtree: true }).some((one) => one.playState === "running"))
        throw new Error("still moving");
      await nextFrame();
      const box = surface.getBoundingClientRect();
      const same =
        was !== undefined &&
        box.x === was.x &&
        box.y === was.y &&
        box.width === was.width &&
        box.height === was.height;
      was = box;
      if (!same) throw new Error("still being placed");
    },
    { timeout: SETTLES_WITHIN_MS },
  );
}

/**
 * **Words in a dialog, once they are seen** (#6360): a dialog fades in as it opens, so words it
 * shows can be found while it is still transparent. This waits for the dialog's scrim to settle
 * (`untilSettled`), then reads whether the words are seen until they are, as the fade's end is
 * the engine's (stories run 42857403995).
 */
export async function untilSeenInDialog(words: Element): Promise<void> {
  await untilSettled(words.closest('[data-scope="dialog"][data-part="scrim"]') ?? words);
  await waitFor(() => expect(words).toBeVisible(), { timeout: SETTLES_WITHIN_MS });
}

/** The families whose native input is hidden inside the part that draws it (#2907). */
const CHOICE_SCOPES = ["checkbox", "radio", "switch", "segment", "option-card", "slider"]
  .map((scope) => `[data-scope="${scope}"]`)
  .join(", ");

/** **A pen that writes in `element`'s font**: a canvas context whose `measureText` says how
 *  much room the element's words take as the element draws them. */
export function penFor(element: Element): CanvasRenderingContext2D {
  const pen = document.createElement("canvas").getContext("2d");
  if (pen === null) throw new Error("no canvas to measure words with");
  const style = getComputedStyle(element);
  pen.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
  return pen;
}

/** The points of a box a person looks at: its centre and a point just inside each corner, at
 *  least `round` px in for a box whose corners are rounded that far. */
function pointsOf(box: DOMRect, round = 0): [number, number][] {
  const inset = Math.min(Math.max(2, round), box.width / 4, box.height / 4);
  return [
    [box.left + box.width / 2, box.top + box.height / 2],
    [box.left + inset, box.top + inset],
    [box.right - inset, box.top + inset],
    [box.left + inset, box.bottom - inset],
    [box.right - inset, box.bottom - inset],
  ];
}

/**
 * **The focus is in sight** (WCAG 2.2 SC 2.4.11, Focus Not Obscured): something has the focus,
 * and some part of it is on the screen and not under anything else the page draws, such as a
 * dialog's sticky footer or a toolbar. Throws, saying what has the focus and what covers it.
 */
export function expectFocusInSight(): void {
  const focused = document.activeElement;
  if (!(focused instanceof HTMLElement) || focused === document.body)
    throw new Error("nothing has the focus");
  // A choice's native input is hidden inside the part that draws it (a checkbox's row, a
  // slider's thumb, #2907): that part is what a person sees the focus on, so it is what is held
  // in sight. Only a choice family's: any other input, and anything else, is held as itself.
  const choice =
    focused instanceof HTMLInputElement ? focused.closest<HTMLElement>(CHOICE_SCOPES) : null;
  const drawn =
    choice === null ? null : (focused.closest<HTMLElement>("[data-scope][data-part]") ?? choice);
  const seen = drawn ?? focused;
  const box = seen.getBoundingClientRect();
  if (box.width === 0 || box.height === 0)
    throw new Error(`the focus is on ${describe(focused)}, which is not drawn`);
  const covering = new Set<string>();
  for (const [x, y] of pointsOf(box)) {
    if (x < 0 || y < 0 || x >= window.innerWidth || y >= window.innerHeight) continue;
    const top = document.elementFromPoint(x, y);
    if (top === null) continue;
    if (top === seen || seen.contains(top) || top.contains(seen)) return;
    covering.add(describe(top));
  }
  throw new Error(
    `the focus is on ${describe(focused)}, and none of it is in sight` +
      (covering.size > 0 ? `: it is under ${[...covering].join(", ")}` : "") +
      ` (${whereItIs(seen)})`,
  );
}

/**
 * **A menu or a tooltip is drawn whole** (R-392, #8117): its box has a size, and at each of its
 * four corners and its centre what is drawn is the surface itself, so nothing clips it (a Panel
 * isolated with `overflow: hidden`, say) and nothing is drawn over it. A tooltip under the
 * keyboard takes no pointer (`tooltip.css`), and nothing that takes none is found at a point,
 * so it takes one while it is measured. `step` names where in the story; `over`, the parts that
 * might be drawn over it (a sticky line, a bar), each probed where it crosses the surface.
 *
 * **Call it once the surface has settled** (`untilSettled`), never inside `waitFor`: a tooltip's
 * pointer is set and put back on its element, and `waitFor` runs its check again on every
 * change in the document, so a check that fails would run for ever and the story never end.
 */
export function expectDrawnWhole(
  surface: HTMLElement,
  step: string,
  over: readonly Element[] = [],
): void {
  const box = surface.getBoundingClientRect();
  if (box.width === 0 || box.height === 0) throw new Error(`${step}: it is not drawn`);
  // A rounded corner's point is taken inside its curve: a corner of radius r leaves r(1 - 1/√2)
  // of its square outside the shape, and a point there is the page behind it.
  const drawn = getComputedStyle(surface);
  // A corner is read as the length it is drawn at; one a stylesheet writes as an expression the
  // browser does not resolve here (`min(8px, 50%)`, the Purlis themes' `--radius-lg`) is taken
  // at the most it can be, half the box's shorter side.
  const most = Math.min(box.width, box.height) / 2;
  const inset = (radius: string) => {
    const px = /^\d+(\.\d+)?px$/.test(radius.trim()) ? parseFloat(radius) : most;
    return Math.ceil(Math.min(px, most) * 0.3) + 2;
  };
  const [tl, tr, bl, br] = [
    drawn.borderTopLeftRadius,
    drawn.borderTopRightRadius,
    drawn.borderBottomLeftRadius,
    drawn.borderBottomRightRadius,
  ].map(inset);
  const points: [string, number, number][] = [
    ["its top left corner", box.left + tl, box.top + tl],
    ["its top right corner", box.right - tr, box.top + tr],
    ["its bottom left corner", box.left + bl, box.bottom - bl],
    ["its bottom right corner", box.right - br, box.bottom - br],
    ["its centre", (box.left + box.right) / 2, (box.top + box.bottom) / 2],
    // Where a part that might be drawn over it (`over`) crosses it, the middle of that crossing.
    ...over.flatMap((part): [string, number, number][] => {
      const at = part.getBoundingClientRect();
      const left = Math.max(at.left, box.left);
      const right = Math.min(at.right, box.right);
      const top = Math.max(at.top, box.top);
      const bottom = Math.min(at.bottom, box.bottom);
      return left < right && top < bottom
        ? [[`where ${describe(part)} crosses it`, (left + right) / 2, (top + bottom) / 2]]
        : [];
    }),
  ];
  // Only a surface that takes no pointer is changed while it is measured.
  const takesNone = getComputedStyle(surface).pointerEvents === "none";
  const was = surface.style.pointerEvents;
  if (takesNone) surface.style.pointerEvents = "auto";
  // Under a modal, React Aria makes the rest of the window inert, and an inert element is never
  // found at a point: a part drawn over a dialog would go unseen. While measured, nothing is.
  const inert = [...document.querySelectorAll<HTMLElement>("[inert]")];
  for (const element of inert) element.inert = false;
  try {
    const cut = points.flatMap(([where, x, y]) => {
      const there = document.elementFromPoint(x, y);
      return there !== null && (there === surface || surface.contains(there))
        ? []
        : [
            `${where} is ${there === null ? "outside the window" : `under ${describe(there)}`}` +
              // What is drawn there, top first, so a failure says what lies over what.
              ` (at ${Math.round(x)},${Math.round(y)}: ${document
                .elementsFromPoint(x, y)
                .slice(0, 3)
                .map(describe)
                .join(" over ")})`,
          ];
    });
    if (cut.length > 0)
      throw new Error(
        `${step}: ${cut.join("; ")} (${boxSaid(box)}, corners ${drawn.borderRadius})`,
      );
  } finally {
    for (const element of inert) element.inert = true;
    if (takesNone) surface.style.pointerEvents = was;
  }
}

/** A box, rounded, as `x,y wxh`. */
function boxSaid(box: DOMRect): string {
  const r = Math.round;
  return `${r(box.x)},${r(box.y)} ${r(box.width)}x${r(box.height)}`;
}

/**
 * **Where an element out of sight is** (#4672): its box, the window's size and scroll, and every
 * ancestor that clips or scrolls it, with that ancestor's box and scroll. So one failure says
 * whether the window is too small, a frame did not scroll, or a frame scrolled the wrong way.
 */
function whereItIs(element: Element): string {
  const said = [
    `its box ${boxSaid(element.getBoundingClientRect())}`,
    `the window ${window.innerWidth}x${window.innerHeight} scrolled ${Math.round(window.scrollX)},${Math.round(window.scrollY)}`,
  ];
  for (let at = element.parentElement; at !== null; at = at.parentElement) {
    if (at.scrollHeight <= at.clientHeight && at.scrollWidth <= at.clientWidth) continue;
    const style = getComputedStyle(at);
    if (style.overflowX === "visible" && style.overflowY === "visible") continue;
    const part = at.getAttribute("data-part");
    const scope = at.getAttribute("data-scope");
    const name =
      (scope !== null ? `${scope}${part !== null ? `.${part}` : ""}` : null) ??
      at.getAttribute("data-testid") ??
      at.tagName.toLowerCase();
    said.push(
      `${name} ${boxSaid(at.getBoundingClientRect())} scrolled ${Math.round(at.scrollLeft)},${Math.round(at.scrollTop)} of ${at.scrollWidth}x${at.scrollHeight}`,
    );
  }
  return said.join("; ");
}

/**
 * **The focus comes into sight** (`step` names where in the story): {@link expectFocusInSight},
 * waited for as long as the keyboard may take to land. A collection's focused item is scrolled
 * in by React Aria on the frame after the keyboard moves to it (`useSelectableCollection`), and
 * WebKit can draw that frame late in a busy run (#4026): checked at once, the item was still out
 * of sight. Throws what `expectFocusInSight` says, after the step.
 */
export async function untilFocusInSight(step: string): Promise<void> {
  let why: unknown;
  try {
    await waitFor(() => expectFocusInSight(), { timeout: LANDS_WITHIN_MS });
    return;
  } catch (error) {
    why = error;
  }
  // Said after the step, with what the check last found.
  throw new Error(`${step}: ${why instanceof Error ? why.message : String(why)}`);
}

/**
 * **`element` scrolled to the middle of the pane it scrolls in**, and nothing else moved: the
 * nearest ancestor that scrolls, never the page or anything around the pane, as
 * `scrollIntoView` would, so the frame that is pictured stays where the story drew it (#5016).
 * For a story that pictures what sits under its pane's fold.
 */
export function scrollIntoItsPane(element: Element): void {
  const pane = paneOf(element);
  // A pane with nothing under its fold stays as it is: the browser holds `scrollTop` at 0.
  const [box, room] = [element.getBoundingClientRect(), pane.getBoundingClientRect()];
  pane.scrollTop += box.top - room.top - (room.height - box.height) / 2;
}

/**
 * **The pane `element` scrolls in, at its end** (`step` names where in the story), and still there
 * a frame later. For a story whose walk by Tab leaves a pane where the route left it (#8468): the
 * end is one place whatever scrolled it before. Throws, saying where the pane is, when something
 * scrolls it away.
 */
export async function scrolledToItsEnd(element: Element, step: string): Promise<void> {
  const pane = paneOf(element);
  // A scroll asked for as the keyboard moved runs first, so it is not left to run after.
  await nextFrame();
  pane.scrollTop = pane.scrollHeight;
  await nextFrame();
  const left = pane.scrollHeight - pane.clientHeight - pane.scrollTop;
  if (left > 1) throw new Error(`${step}: scrolled away from its end, by ${Math.round(left)} px`);
}

/** The nearest ancestor of `element` that scrolls. */
function paneOf(element: Element): Element {
  let pane = element.parentElement;
  while (pane !== null && !scrolls(pane)) pane = pane.parentElement;
  if (pane === null) throw new Error(`${describe(element)} is in no pane that scrolls`);
  return pane;
}

/** Whether `element` is a pane its content scrolls up and down in, overflowing now or not. */
function scrolls(element: Element): boolean {
  const { overflowY } = getComputedStyle(element);
  return overflowY === "auto" || overflowY === "scroll";
}

/** Why `part` is not wholly in sight, or `null` when every point a person looks at is. */
function outOfSight(part: Element): string | null {
  const box = part.getBoundingClientRect();
  if (box.width === 0 || box.height === 0) return `${describe(part)} is not drawn`;
  // A rounded part is hit only inside its curve: its corners are looked at as far in as it rounds.
  // A radius in px; a percentage reads as its number, held inside the box by `pointsOf`.
  const round = parseFloat(getComputedStyle(part).borderTopLeftRadius) || 0;
  for (const [x, y] of pointsOf(box, round)) {
    if (x < 0 || y < 0 || x >= window.innerWidth || y >= window.innerHeight)
      return `${describe(part)} runs past the window`;
    // The part or something inside it: an ancestor there, such as a pane that clips it, is
    // drawn where the part is not.
    const top = document.elementFromPoint(x, y);
    if (top === null || !part.contains(top))
      return `${describe(part)} is ${top === null ? "not drawn there" : `under ${describe(top)}`}`;
  }
  return null;
}

/**
 * **Each of `parts` comes wholly into sight** (`step` names where in the story): its centre and
 * each corner on the screen and not under anything else the page draws, such as a dialog's
 * sticky footer or the pane that clips it. For a story that scrolls what it pictures into view
 * before `pictureNow` (#5016), waited for as WebKit may draw the scroll late. Throws, after the
 * step, the first part out of sight and what is over it.
 */
export async function untilInSight(parts: Element[], step: string): Promise<void> {
  let why: string | null = null;
  try {
    await waitFor(
      () => {
        why = parts.map(outOfSight).find((one) => one !== null) ?? null;
        if (why !== null) throw new Error(why);
      },
      { timeout: LANDS_WITHIN_MS },
    );
  } catch {
    throw new Error(`${step}: ${why ?? "out of sight"}`);
  }
}

/**
 * **`target` comes into view** (`step` names where in the story): drawn, and neither it nor
 * anything around it hidden or wholly transparent, as `toBeVisible` reads it. Waited for, as a
 * dialog's scrim fades in from nothing (`charter-appear`) and WebKit can start that fade late in
 * a busy run (#5762): checked at once, a line drawn in a dialog not yet fading in was not
 * visible. Throws, after the step, what the check last found.
 */
export async function untilVisible(target: () => Element | null, step: string): Promise<void> {
  let why: unknown;
  try {
    await waitFor(() => expect(target()).toBeVisible(), { timeout: SETTLES_WITHIN_MS });
    return;
  } catch (error) {
    why = error;
  }
  throw new Error(`${step}: ${why instanceof Error ? why.message : String(why)}`);
}

function describe(element: Element): string {
  const name = element.getAttribute("aria-label") ?? element.textContent?.trim().slice(0, 40);
  const role = element.getAttribute("role") ?? element.tagName.toLowerCase();
  return name ? `the ${role} "${name}"` : `a ${role}`;
}

/**
 * **Tab, until the keyboard is inside `target`**, at most `steps` times. Always ends in
 * `untilFocusWithin`, landed or not, so the frame React Aria scrolls a focused row or cell into
 * sight on (`useSelectableCollection`, a frame after the focus, late in WebKit) has run before
 * the story reads where the focus is or its picture is taken (#4672, #6038).
 */
export async function tabInto(target: () => Element | null, steps = 60): Promise<void> {
  for (let step = 0; step < steps; step++) {
    const into = target();
    if (into !== null && into.contains(document.activeElement)) break;
    await userEvent.tab();
  }
  await untilFocusWithin(target, "the keyboard reaches it by Tab");
}

/**
 * **Holds a story's pin, or its root's size, for as long as the story is drawn**: `hold` runs
 * before the story's first render, and the function it gives back when the story is torn down,
 * so nothing it set leaks into the next story on the page. A strict mount's second effect holds
 * it again.
 */
function ForItsStory({ hold, children }: { hold: () => () => void; children: ReactNode }) {
  const release = useRef<(() => void) | undefined>(undefined);
  release.current ??= hold();
  useEffect(() => {
    release.current ??= hold();
    return () => {
      release.current?.();
      release.current = undefined;
    };
    // Held once for the story's life: a redraw of the decorator makes a new `hold`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return children;
}

/**
 * **What the story kit undoes after every story test** (`.storybook/cell.setup.ts`): the pin and
 * the doubled root. A decorator undoes its own when its story is torn down, but a story whose
 * first render throws is never mounted, so its decorator's effect never runs to undo them.
 */
export function unpinAfterAStory(): void {
  pinClock(undefined, false);
  document.documentElement.style.removeProperty("font-size");
}

/**
 * **The story reads `iso` as now** (#8114, R-607): a decorator that pins the time the window's
 * clock reads (`rowClock.ts`'s `clockNow`, behind `useNow` and every age the window draws), so the
 * story says the same age, and its picture is the same, on any day the run happens. The pin is
 * cleared when the story is torn down. Every story that draws an age pins a now with it. The pin
 * is the window's one clock, so it holds every story drawn beside it on a page (Storybook's docs
 * page): only the story tests, one story at a time, rely on it.
 */
export function pinnedNow(iso: string): Decorator {
  const at = Date.parse(iso);
  if (Number.isNaN(at)) throw new Error(`pinnedNow: ${iso} is not a time`);
  return (Story) =>
    createElement(ForItsStory, {
      hold: () => {
        // Held during the story's first render: nothing else is drawn again for it.
        pinClock(at, false);
        return () => pinClock(undefined);
      },
      children: createElement(Story),
    });
}

/** **Moves the pinned now on by `ms`** and redraws what reads it: a play's way to see an age
 *  grow. Only inside a story `pinnedNow` holds. */
export function advance(ms: number): void {
  // Pinned from the real clock, nothing would ever clear it.
  if (!clockPinned()) throw new Error("advance: no pinnedNow holds this story");
  pinClock(clockNow() + ms);
}

/** A decorator that draws the root's text at `px` for its story, and puts back what it was. */
export const atText =
  (px: number): Decorator =>
  (Story) =>
    createElement(ForItsStory, {
      hold: () => {
        const root = document.documentElement;
        const was = parseFloat(root.style.fontSize);
        drawWindowText(px, root);
        return () => {
          if (Number.isNaN(was)) root.style.removeProperty("font-size");
          else drawWindowText(was, root);
        };
      },
      children: createElement(Story),
    });

/**
 * **The story at 200% text** (R-464's stand-in, G-6): a decorator that draws the root's text at
 * 28 px, twice the window's 14 px (`textDefaults.ts`), for its story, and puts back what it was
 * after. The window's sizes are rem on that root (`theme/geometry.css`), so text and controls
 * double together. Check it with `expectReadableAtTwiceTheText`.
 */
export const atTwiceTheText: Decorator = atText(DEFAULT_TEXT.window * 2);

/** **The story at a phone's text** (#9763): the root at 17 px, what a phone draws body text in. */
export const atAPhonesText: Decorator = atText(PHONE_TEXT);

/** **The phone's three text sizes** (#10099, the phone design's "Type sizes"): what iOS's body
 *  style is at its default size, at the larger sizes and at the accessibility sizes, in px. */
export const PHONE_BODIES = { default: 17, larger: 21, accessibility: 28 } as const;

/** The window's body role, in px at its own root (`--font-size-md`, 13 on a root of 14). */
const BODY_ON_THE_WINDOW = 13;

/**
 * **The story at one of the phone's text sizes** (#10099): the root drawn so that the body role
 * is `body` px, as the phone design sets it from the iPhone's text size: 17 × 14 / 13 ≈ 18.3 at
 * the default size. Every role is rem on that root, so all of them follow.
 */
export const atAPhonesTextSize = (body: number): Decorator =>
  atText((body * DEFAULT_TEXT.window) / BODY_ON_THE_WINDOW);

const scrollsSideways = (element: Element): boolean => {
  const { overflowX } = getComputedStyle(element);
  return (
    (overflowX === "auto" || overflowX === "scroll") && element.scrollWidth > element.clientWidth
  );
};

/**
 * **At twice the text, nothing scrolls sideways and no row lies over another** (R-464's
 * stand-in): neither the page nor anything in it that scrolls has more width than it shows, and
 * no two of `rows`' boxes intersect. Throws naming each fault.
 */
export function expectReadableAtTwiceTheText(rows: readonly Element[]): void {
  const faults: string[] = [];
  const page = document.scrollingElement ?? document.documentElement;
  if (page.scrollWidth > page.clientWidth)
    faults.push(`the page scrolls sideways (${page.scrollWidth} px in ${page.clientWidth} px)`);
  for (const element of document.body.querySelectorAll("*")) {
    if (scrollsSideways(element)) faults.push(`${element.tagName.toLowerCase()} scrolls sideways`);
  }
  const boxes = rows.map((row) => row.getBoundingClientRect());
  boxes.forEach((one, i) => {
    boxes.slice(i + 1).forEach((other, j) => {
      const apart =
        one.right <= other.left ||
        other.right <= one.left ||
        one.bottom <= other.top ||
        other.bottom <= one.top;
      if (!apart) faults.push(`row ${i + 1} lies over row ${i + j + 2}`);
    });
  });
  if (faults.length > 0) throw new Error(`at twice the text: ${faults.join("; ")}`);
}
