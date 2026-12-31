// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What scrolls in a dialog is a stop of the keyboard's** (#11105, WCAG 2.1.1): the dialog's body
 * (`Dialog.tsx`), and a box inside it that scrolls by itself ({@link ScrollBox}). It is one only
 * while there is more in it than it shows, so a dialog that fits has no stop with nothing to do.
 * `tabOrder.ts` knows it by `data-scroll-stop`: Tab lands on it, and a dialog never opens on it.
 */
import { useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";

/** How much taller than its box what it holds may measure and still fit: the two are rounded to
 *  whole px apart from each other, at a text size or a zoom that is not a whole one. */
const ROUNDING = 1;

/**
 * **Whether `box` scrolls now**: read as it is drawn, whenever what it holds changes, and whenever
 * its size or that of anything directly in it does (the window's height, a fold opened).
 */
function useScrolls(
  box: RefObject<HTMLElement | null>,
  /** Called just before the answer is no, while the box is still a stop. */
  fits: () => void,
): boolean {
  const [scrolls, setScrolls] = useState(false);
  const fitting = useRef(fits);
  useLayoutEffect(() => {
    fitting.current = fits;
  });
  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    const read = () => {
      const now = element.scrollHeight - element.clientHeight > ROUNDING;
      if (!now) fitting.current();
      setScrolls(now);
    };
    read();
    const sized = typeof ResizeObserver === "undefined" ? undefined : new ResizeObserver(read);
    sized?.observe(element);
    let watched = new Set<Element>();
    const watch = () => {
      const now = new Set<Element>(element.children);
      for (const gone of watched) if (!now.has(gone)) sized?.unobserve(gone);
      for (const one of now) if (!watched.has(one)) sized?.observe(one);
      watched = now;
    };
    watch();
    const held = new MutationObserver(() => {
      watch();
      read();
    });
    held.observe(element, { childList: true, subtree: true, characterData: true });
    return () => {
      held.disconnect();
      sized?.disconnect();
    };
  }, [box]);
  return scrolls;
}

/** What an element is given to be such a stop. */
const STOP = { tabIndex: 0, "data-scroll-stop": "" } as const;
export type ScrollStop = typeof STOP;

/**
 * **What makes `box` a stop while it scrolls**, for its element: nothing while it does not. If it
 * comes to fit with the keyboard on it, the keyboard goes to the dialog itself, where a dialog
 * puts it when what had it can no longer take it, not to the page behind. It goes before the box
 * stops being a stop: an engine may take the keyboard off an element that no longer is one.
 */
export function useScrollStop(box: RefObject<HTMLElement | null>): ScrollStop | undefined {
  const scrolls = useScrolls(box, () => {
    const element = box.current;
    if (element === null || document.activeElement !== element) return;
    element.closest<HTMLElement>('[data-scope="dialog"][data-part="root"]')?.focus();
  });
  return scrolls ? STOP : undefined;
}

type Named =
  | { "aria-label": string; "aria-labelledby"?: never }
  | { "aria-label"?: never; "aria-labelledby": string };

/**
 * **A box in a dialog that scrolls by itself**: long text or a long list, held to a height by its
 * own class. Named for what it holds. A `List`, a `Table` and a field scroll with keys of their
 * own and need none.
 */
export function ScrollBox({
  as: Box = "div",
  className,
  "data-testid": testId,
  children,
  ...named
}: Named & {
  /** What it is: a `section` keeps its name while it fits, the others are plain boxes then. */
  as?: "div" | "pre" | "section";
  className?: string;
  "data-testid"?: string;
  children: ReactNode;
}) {
  const box = useRef<HTMLElement>(null);
  const stop = useScrollStop(box);
  const says = Box === "section" ? named : stop && { role: "group", ...named };
  return (
    <Box
      ref={(element: HTMLElement | null) => {
        box.current = element;
      }}
      className={className}
      data-testid={testId}
      {...stop}
      {...says}
    >
      {children}
    </Box>
  );
}
