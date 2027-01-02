// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A layout for a tree drawn in part, in a document that has none** (#11109): jsdom measures
 * everything as nothing, and React Aria's virtualizer then draws every row. Here a view is
 * `VIEW_HEIGHT` high, its tree starts `TREE_TOP` below the window's top, and a row is as high as
 * `heightOf` says, so what is in sight is what a browser would have in sight.
 *
 * It says nothing of the real geometry (the held head, a group's name, a row of two floors): the
 * stories measure that in two browsers.
 */
import { act } from "@testing-library/react";
import { vi } from "vitest";

/** The window's and the view's height, in px. */
export const VIEW_HEIGHT = 600;
/** Where the tree starts in an unscrolled view. */
export const TREE_TOP = 100;
/** A row's height, in px. */
export const ROW_HEIGHT = 32;
/** A group's name's height, in px. */
export const NAME_HEIGHT = 24;
/** How far a row's guide reaches past it, which its content's height counts and its own does not. */
const GUIDE = 2;

const heightAs = (heightOf: (row: Element) => number, row: Element) =>
  row.getAttribute("data-part") === "header" ? NAME_HEIGHT : heightOf(row);

const MEASURED = ["clientWidth", "clientHeight", "scrollWidth", "scrollHeight"] as const;

/** Lays trees out from here on, until the function it answers is called. */
export function layRowsOut(heightOf: (row: Element) => number = () => ROW_HEIGHT): () => void {
  const sizes: Record<(typeof MEASURED)[number], (element: HTMLElement) => number> = {
    clientWidth: () => 260,
    scrollWidth: () => 260,
    clientHeight: (element) => treeHeight(element) ?? VIEW_HEIGHT,
    scrollHeight: (element) => {
      const row = element.firstElementChild;
      if (row === null) return 0;
      const guide = row.getAttribute("data-part") === "root" ? GUIDE : 0;
      return heightAs(heightOf, row) + guide;
    },
  };
  for (const name of MEASURED)
    Object.defineProperty(HTMLElement.prototype, name, {
      configurable: true,
      get(this: HTMLElement) {
        return sizes[name](this);
      },
    });
  // The least a row is high, as the stylesheet has it: what one not drawn yet is taken to be.
  const style = document.createElement("style");
  style.textContent = `[role="row"] { min-height: ${ROW_HEIGHT}px }
    [data-part="header"] { min-height: ${NAME_HEIGHT}px }`;
  document.head.append(style);
  vi.stubGlobal("innerHeight", VIEW_HEIGHT);
  vi.stubGlobal("innerWidth", 1000);
  const rect = vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (
    this: Element,
  ) {
    if (this.getAttribute("data-part") === "body")
      return new DOMRect(0, TREE_TOP - scrolledBy(this), 260, treeHeight(this) ?? 0);
    const placed = this.closest<HTMLElement>('[role="presentation"][style*="top"]');
    if (placed === null) return new DOMRect(0, 0, 260, VIEW_HEIGHT);
    const height =
      this.getAttribute("role") === "row"
        ? heightAs(heightOf, this)
        : Number.parseFloat(placed.style.height);
    return new DOMRect(0, topOf(placed), 260, height);
  });
  return () => {
    rect.mockRestore();
    style.remove();
    vi.unstubAllGlobals();
    for (const name of MEASURED) Reflect.deleteProperty(HTMLElement.prototype, name);
  };
}

/** How far the view around `element` is scrolled. */
const scrolledBy = (element: Element) =>
  element.closest('[data-testid="chats-section"]')?.scrollTop ?? 0;

/** The height a tree drawn in part keeps for all its rows. */
function treeHeight(element: Element): number | undefined {
  if (element.getAttribute("data-part") !== "body") return undefined;
  const whole = element.querySelector<HTMLElement>(':scope > [role="presentation"]');
  return whole === null ? undefined : Number.parseFloat(whole.style.height) || 0;
}

/** Where a placed row stands in the window: its own top, and its group's. */
function topOf(placed: HTMLElement): number {
  const body = placed.closest('[data-part="body"]');
  let top = TREE_TOP - scrolledBy(placed);
  for (let at: HTMLElement | null = placed; at !== null && at !== body; at = at.parentElement)
    if (at.style.position === "absolute") top += Number.parseFloat(at.style.top) || 0;
  return top;
}

/** Scrolls the Chats view to `top`, as the wheel does. */
export function scrollTheView(top: number): void {
  const view = document.querySelector<HTMLElement>('[data-testid="chats-section"]');
  if (view === null) throw new Error("no Chats view");
  act(() => {
    view.scrollTop = top;
    view.dispatchEvent(new Event("scroll"));
  });
}
