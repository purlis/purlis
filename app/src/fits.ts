// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * How many of a strip's tabs it draws, and which ones collapse into its show-more menu.
 *
 * **The strip does not scroll any more** — the operator's call on 2026-09-22, against what
 * ADR 0039 left open ("whether the row still scrolls"), and the amendment to that
 * record is where the argument lives. What does not fit is not drawn, and the show-more
 * button beside the strip is how it is reached.
 *
 * ## Why this is arithmetic and not a measurement of fifty tabs
 *
 * `offscreen.ts` — what this replaces — asked the browser which tabs were wholly inside a
 * scroller, with an `IntersectionObserver` over every tab. That is the right question to ask
 * about a strip that scrolls and the wrong one to ask about a strip that collapses: an
 * intersection is a fact about what has *already been laid out*, so using it to decide what
 * to lay out is a loop — hide a tab, its box is gone, it is not intersecting, it stays
 * hidden forever even when the space comes back.
 *
 * So the tabs are sized the way **every browser sizes its own tabs**: each one takes an equal
 * share of the strip, never narrower than [`Least`] and never wider than its strip's
 * maximum. That one rule makes "how many fit" exact arithmetic — `n` tabs fit in `width`
 * exactly when `width / n >= least` — and the only thing that has to be measured is one
 * number per strip, the strip's own width. Fifty tabs are not measured at all.
 *
 * **The sizing is the browsers'; the overflow is not, and the difference is worth being
 * accurate about.** Every browser shares the row out equally and shrinks to a floor — that
 * part an operator already knows, and it is what makes the arithmetic exact. What they do
 * *past* the floor differs and none of them does what charter does: Chrome and Safari keep
 * going and then scroll, Firefox scrolls with arrows. The show-more menu is ADR 0039's own
 * answer, argued there against exactly those.
 *
 * ## What it costs, said where it bites
 *
 * **A strip of two tabs draws two wide tabs**, because equal shares of the strip is what
 * equal shares means. That is the browser model and it is the Zed screenshot the operator
 * sent; it is not the natural-width strip charter drew before, and the difference is most
 * visible with one or two chats open.
 *
 * **A name too long for the floor is truncated** rather than widening its tab. The whole name
 * is in the tab's `title` and in the palette, which is the surface for reading rather than
 * aiming (ADR 0039).
 *
 * ## The measurement, and the window nobody is drawing
 *
 * The one number is read with `clientWidth` and kept up to date with a `ResizeObserver`, and
 * **neither needs the window to be painting**. That is not a detail: macOS gives a WKWebView
 * no rendering at all while its window is covered or the display is asleep (charter-app
 * M0.6), and the intersection measurement this replaces could not be answered at all on such
 * a runner — `panes.e2e.ts` recorded Linux seeing 3 of 51 tabs and macOS seeing 0 of 49 on
 * the same commit. `clientWidth` is a synchronous layout read; a layout is not a paint.
 *
 * **A width of zero is not a measurement, it is the absence of one**, and everything is drawn
 * then. That is what an environment with no layout gets — jsdom gives every element a
 * zero-sized box (#149) — and it is the right degradation: a strip that drew nothing because
 * nobody had told it how wide it was would be a window with no tabs in it.
 */
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { type Measured, measuredFrom } from "./madeOf";
import { onDrawn } from "./theme/theme";

/**
 * The narrowest a tab of a given strip may be drawn, in pixels at {@link LEAST_TUNED_AT} —
 * {@link leastAt} is what a strip fits by at the window text size in force.
 *
 * **These are the numbers the stylesheet fits by, and it is given them from here** — each
 * strip sets `--least` from its own value and `App.css` reads it for `min-width`. Two copies
 * of a number that has to agree is exactly how a strip comes to draw eight tabs while its
 * arithmetic says seven fit, and the disagreement is invisible until somebody has fifty.
 *
 * Three values and not one, because the three strips are three depths (the operator's
 * "PROJECT is holder of workspaces, workspaces are holder of sessions"): a project is the
 * widest thing on the window and a chat is the narrowest.
 */
export const LEAST = {
  /** A workspace: inside a project, and narrower than one. */
  workspace: 104,
  /**
   * A chat tab: the innermost, and the one there are fifty of. **160px at the 14px default
   * text** (#5341, ADR 0039 as amended 2026-11-06), which is this at the size the floors were
   * tuned at ({@link leastAt}: 149 × 14 / 13 ≈ 160): room for its mark and about fifteen
   * letters of its name, since a tab says which chat it is and whether it needs you and nothing
   * else. Its `×` takes no room at rest, and its tasks are on its pane's head. A measured value
   * replaces it without a new decision.
   */
  chat: 149,
} as const;

export type Least = (typeof LEAST)[keyof typeof LEAST];

/**
 * A chip (SI-8f): a tab in the background while its chat wraps up, drawn as the chat's icon and
 * the breathing mark with no name. It is exactly this wide, in pixels at the default text size,
 * not a share of the strip: `PlaneView` hands it to the stylesheet as `--chip` and to
 * {@link fitting} as a chip's cost, so a strip holding chips fits exactly as many tabs as its
 * room allows.
 */
export const LEAST_CHIP = 40;

/** The window text size {@link LEAST} was measured at: the root was 13px until #283. */
export const LEAST_TUNED_AT = 13;

/**
 * A floor at the window text size in force (charter-app#283).
 *
 * {@link LEAST} is in pixels at the default size, and a tab's name is in `rem`: at 20px text a
 * 104px workspace tab holds half the letters it did, and the strip would draw as many tabs as
 * before with each one ellipsised to nothing. So the floor grows and shrinks with the text, and
 * the strip draws fewer, wider tabs — which is what a bigger text size is asking for. The
 * stylesheet is handed the same scaled number, for {@link LEAST}'s reason.
 */
export function leastAt(least: number, windowText: number): number {
  return Math.round((least * windowText) / LEAST_TUNED_AT);
}

/**
 * How many tabs a strip `width` wide can draw, none of them narrower than `least`.
 *
 * **Never zero while the strip has a tab.** A window narrower than one whole tab is a
 * degenerate width, and one squeezed tab is a strip; no tabs at all is a bug that looks like
 * an empty project.
 */
export function capacity(width: number, least: number): number {
  if (width <= 0) return Infinity;
  return Math.max(1, Math.floor(width / least));
}

/**
 * Which tabs a strip draws and which collapse into its menu, in the strip's own order.
 *
 * **The order is never touched** (ADR 0039). This takes a prefix of it and hands back the
 * rest; nothing sorts, and the menu does its own sorting on what it is given.
 *
 * **The selected tab is always drawn**, which is the one exception and is not a re-ordering:
 * it is what the scroller used to do with `scrollIntoView`, and a strip whose selected tab is
 * behind a menu is a strip that cannot say where you are. It takes the place of the last tab
 * that fits, and it is drawn where the order puts it rather than at the end — a tab that
 * jumped to the right-hand edge when it was picked would be the moving target the record
 * refuses.
 */
export function fitting<T>(
  order: readonly T[],
  selected: T | undefined,
  width: number,
  least: number,
  chips?: Chips<T>,
): { shown: T[]; hidden: T[] } {
  if (width <= 0) return { shown: [...order], hidden: [] };
  // A chip takes its own width and a tab `least`; the tabs share what the chips leave, so
  // `n` tabs fit beside the chips exactly when the chips' widths and `n` floors add up to no
  // more than `width` — the same arithmetic as {@link capacity}, one cost per tab.
  const cost = (one: T) => (chips?.is(one) ? chips.width : least);
  let used = 0;
  let room = 0;
  while (room < order.length && used + cost(order[room]) <= width) used += cost(order[room++]);
  room = Math.max(1, room);
  if (order.length <= room) return { shown: [...order], hidden: [] };
  const drawn = order.slice(0, room);
  if (selected !== undefined && order.includes(selected) && !drawn.includes(selected)) {
    // It takes the place of the last tab that fits — and of as many before it as it needs,
    // where a tab is wider than the chips it replaces.
    let keep = room - 1;
    let kept = drawn.slice(0, keep).reduce((sum, one) => sum + cost(one), 0);
    while (keep > 0 && kept + cost(selected) > width) kept -= cost(drawn[--keep]);
    drawn.splice(keep, drawn.length - keep, selected);
  }
  const shown = new Set(drawn);
  return {
    shown: order.filter((one) => shown.has(one)),
    hidden: order.filter((one) => !shown.has(one)),
  };
}

/** Which of a strip's tabs are chips ({@link LEAST_CHIP}), and how wide one is drawn. */
export type Chips<T> = { is: (one: T) => boolean; width: number };

/** Which of a strip's tabs are pinned, and how wide one is drawn when it shows its icon only. */
export type Pins<T> = { is: (one: T) => boolean; iconWidth: number };

/**
 * {@link fitting}, with **pinned tabs taken out of the collapse** (ADR 0039, amended 2026-11-02):
 * every pin is drawn, and the other tabs share what the pins leave, going behind show-more as
 * {@link fitting} says, the front tab still drawn.
 *
 * **Pins go icon-only only when, at the floor, they alone would take more than half the strip**,
 * so pins can never crowd every other tab off it. While everything fits, nothing changes.
 */
export function pinnedFirst<T>(
  order: readonly T[],
  selected: T | undefined,
  width: number,
  least: number,
  pins: Pins<T>,
  chips?: Chips<T>,
): { shown: T[]; hidden: T[]; pinsIconOnly: boolean } {
  const all = fitting(order, selected, width, least, chips);
  if (all.hidden.length === 0) return { ...all, pinsIconOnly: false };
  const pinned = order.filter(pins.is);
  const pinsIconOnly = pinned.length * least > width / 2;
  const taken = pinned.length * (pinsIconOnly ? pins.iconWidth : least);
  const rest = fitting(
    order.filter((one) => !pins.is(one)),
    selected !== undefined && pins.is(selected) ? undefined : selected,
    Math.max(1, width - taken),
    least,
    chips,
  );
  const shown = new Set([...pinned, ...rest.shown]);
  return { shown: order.filter((one) => shown.has(one)), hidden: rest.hidden, pinsIconOnly };
}

/** Whether two answers of {@link pinnedFirst} draw a strip the same. */
export function fitTheSame<T>(
  one: ReturnType<typeof pinnedFirst<T>>,
  other: ReturnType<typeof pinnedFirst<T>>,
): boolean {
  const alike = (a: readonly T[], b: readonly T[]) =>
    a.length === b.length && a.every((tab, at) => tab === b[at]);
  return (
    one.pinsIconOnly === other.pinsIconOnly &&
    alike(one.shown, other.shown) &&
    alike(one.hidden, other.hidden)
  );
}

/** The room a strip's tabs share. */
export type StripRoom = {
  width: number;
  /** The room between two of its tabs, as its stylesheet draws it: each tab costs it too. */
  gap: number;
};

/**
 * Watches how wide a strip is, and how much of it its own controls have taken.
 *
 * Two elements rather than one, because every strip holds its own `+` *inside* it, right after
 * its last tab (DS-7, #1839; the project strip's buttons always were), so what is left for tabs
 * is the strip less its controls. Taking their width off first is what keeps the `+` from ever
 * being one of the things {@link fitting} collapses. The workspace and chat strips' show-more is
 * a sibling of the strip, at the right end of the row, and is not counted here.
 *
 * **Both are callback refs**, so the watch starts again when the element itself changes rather
 * than only when its contents do. `PlaneView` mounts and unmounts these strips as projects
 * come forward.
 *
 * `holds` is how many things the strip is drawing. It is not used in the arithmetic — it is
 * when to measure again, for the reason at the bottom of this function.
 */
export function useRoom(holds: number): {
  strip: Ref;
  controls: Ref;
  /** Held outside React's state: a dragged side column changes it at each pixel (#11106). */
  room: Measured<StripRoom>;
} {
  const [room] = useState(() => measuredFrom<StripRoom>({ width: 0, gap: 0 }));
  const strip = useRef<Watched>({ element: null });
  const controls = useRef<Watched>({ element: null });

  /**
   * The room there is right now, from whichever of the two elements are there.
   *
   * **Not while the strip itself is gone**, which is what a project's strips are whenever it is
   * not in front (`PlaneView`). Zero is "unmeasured", and `fitting` draws every tab for it: a
   * project with fifty chats came back to the front by drawing all fifty, measuring, and drawing
   * again — the slowest switch of FR-27's ten. So the last width is kept, the strip comes back at
   * it, and the measure on attach changes nothing unless the window was resized meanwhile.
   *
   * **Nor while it is drawn in no document**, which is what the strips of a project kept off
   * the window are (`projectShown.tsx`): nothing there has a width, and nothing is not the
   * strip's.
   */
  const measure = useCallback(() => {
    if (!strip.current.element?.isConnected) return;
    const whole = strip.current.element.clientWidth;
    const taken = controls.current.element?.offsetWidth ?? 0;
    room.is({
      width: Math.max(0, whole - taken),
      // A theme may part the tabs (#2914): read as drawn, none where nothing lays it out.
      gap: parseFloat(getComputedStyle(strip.current.element).columnGap) || 0,
    });
  }, [room]);

  // **One observer per element, taken down by the ref that put it up.** React calls a
  // callback ref with `null` when the element goes, and again on a StrictMode remount, so
  // this is the whole lifecycle: nothing is left watching an element that has gone, and
  // nothing watches one element twice.
  const stripRef = useCallback(
    (element: HTMLElement | null) => watch(strip, element, measure),
    [measure],
  );
  const controlsRef = useCallback(
    (element: HTMLElement | null) => watch(controls, element, measure),
    [measure],
  );

  // **And again whenever the strip holds a different number of things, which is what makes
  // this answerable on a window nobody is drawing.** A `ResizeObserver` is answered in the
  // engine's rendering step, and macOS gives a WKWebView no rendering while its window is
  // covered or the display is asleep (charter-app M0.6) — the measurement this replaced could
  // not be answered at all on such a runner, and `panes.e2e.ts` recorded it: Linux saw 3 of 51
  // tabs and macOS 0 of 49, same commit. A layout effect reading `clientWidth` is a
  // synchronous layout, and a layout is not a paint. It costs one forced layout on the renders
  // where the count changed — fifty of them across the fifty-tab loop, on one element.
  useLayoutEffect(measure, [holds, measure]);

  // **And again when the theme in force changes** (#2914): a theme sets the room between tabs,
  // and a new theme changes it without changing the strip's width.
  useEffect(() => onDrawn(() => measure()), [measure]);

  return { strip: stripRef, controls: controlsRef, room };
}

/**
 * Watches how wide one thing a strip holds is drawn: the plane root's tab, which is as wide as
 * its icon and its count pill and not a share of the strip (qw337). `PlaneView` takes it off the
 * workspace strip's room before the named workspaces share the rest.
 *
 * Zero until it is first measured, and what it last measured while it is not drawn, for
 * {@link useRoom}'s reasons. `holds` is when to measure again, as there: what the thing holds,
 * for a window nobody is drawing.
 */
export function useWidth(holds: unknown): { ref: Ref; width: number } {
  const [width, setWidth] = useState(0);
  const slot = useRef<Watched>({ element: null });
  const measure = useCallback(() => {
    if (!slot.current.element?.isConnected) return;
    setWidth(slot.current.element.offsetWidth);
  }, []);
  const ref = useCallback(
    (element: HTMLElement | null) => watch(slot, element, measure),
    [measure],
  );
  useLayoutEffect(measure, [holds, measure]);

  // **And again when the theme in force changes** (#2914): a theme sets the room between tabs,
  // and a new theme changes it without changing the strip's width.
  useEffect(() => onDrawn(() => measure()), [measure]);
  return { ref, width };
}

/** An element being watched, and the observer watching it. */
type Watched = { element: HTMLElement | null; watching?: ResizeObserver };

/** Points `slot` at `element`, and moves the observer with it. */
function watch(slot: { current: Watched }, element: HTMLElement | null, measure: () => void): void {
  slot.current.watching?.disconnect();
  slot.current = { element };
  if (element && typeof ResizeObserver !== "undefined") {
    const watching = new ResizeObserver(measure);
    watching.observe(element);
    slot.current.watching = watching;
  }
  // **Measured on attach, not only when the observer speaks.** A `ResizeObserver` is answered
  // in the rendering step; this read is synchronous, so a strip is the right width in the
  // frame it appears in rather than one frame later.
  measure();
}

/** What `useRoom` hands back to put on an element. */
export type Ref = (element: HTMLElement | null) => void;
