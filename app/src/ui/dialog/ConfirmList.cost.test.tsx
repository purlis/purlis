// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { countReactsCommits, renderedBy } from "../../reactCommits.testkit";
import { pinClock } from "../../rowClock";
import { ConfirmList } from "./ConfirmList";
import type { Going } from "./confirmWords";

/**
 * **What the confirm list costs the window** (#8118, R-001; ADR 0086's W1 and W2): with 35
 * going, the renders of its parts by name as it opens and as a scroll changes what is below its
 * box, and the listeners it adds, none of them an item's. Exact counts, each recorded in the
 * pull request for K0 to collect.
 */

countReactsCommits();

/** A row's height in the layout below, in px. */
const ROW = 28;

const GOES: Going[] = Array.from({ length: 35 }, (_, at) => ({
  id: `folder-${at + 1}`,
  name: `A chat removes finished branch folders when nothing real would be lost (${at + 1})`,
  repo: at < 25 ? "purlis" : "site",
  branch: at % 3 === 0 ? "deleted" : "kept",
  size: { state: "known", total: (35 - at) * 1e8, measured_at: 1_800_000_000, stale: false },
}));

/**
 * **A layout for jsdom, which has none**: the list's box eight rows high, its items one under
 * another as it scrolls, and the "N more" line at its foot.
 */
function layOut() {
  const box = (top: number, height: number) =>
    ({
      top,
      bottom: top + height,
      height,
      left: 0,
      right: 600,
      width: 600,
      x: 0,
      y: top,
    }) as DOMRect;
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const list = this.closest<HTMLElement>('[role="grid"]');
    if (this.matches('[role="grid"]')) return box(0, 8 * ROW);
    if (list === null) return box(0, 0);
    if (this.matches("[data-confirm-more]")) return box(7 * ROW, ROW);
    if (this.matches("[data-confirm-item]")) {
      const at = [...list.querySelectorAll("[data-confirm-item]")].indexOf(this);
      return box(at * ROW - list.scrollTop, ROW);
    }
    return box(0, 0);
  });
}

const draws = (name: string) => renderedBy.get(name) ?? 0;

beforeEach(() => {
  layOut();
  renderedBy.clear();
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function open() {
  render(
    <ConfirmList
      title="Put folders away?"
      description="Each folder is removed and its branch is kept, so it can be cut again from the branch."
      act="Put away"
      goes={GOES}
      stays={[]}
      bytes={GOES.reduce((sum, one) => sum + (one.size.state === "known" ? one.size.total : 0), 0)}
      unmeasured={0}
      onAct={() => Promise.resolve()}
      onClose={() => undefined}
      returnTo={[]}
    />,
  );
}

describe("the confirm list's cost, at 35 going (W1, W2)", () => {
  it("draws each item a fixed number of times as it opens, whatever the count", async () => {
    open();
    await screen.findByRole("row", { name: /^28 more: scroll the list$/ });
    expect({
      ConfirmList: draws("ConfirmList"),
      Items: draws("Items"),
      ItemRow: draws("ItemRow"),
    }).toEqual({ ConfirmList: 1, Items: 1, ItemRow: 35 });
  });

  it("draws no item again as a scroll changes what is below the box", async () => {
    open();
    const list = await screen.findByRole("grid", { name: /^Goes\b/ });
    await screen.findByRole("row", { name: "28 more: scroll the list" });
    renderedBy.clear();
    act(() => {
      list.scrollTop = 7 * ROW;
      list.dispatchEvent(new Event("scroll"));
    });
    await screen.findByRole("row", { name: "21 more: scroll the list" });
    expect({
      ConfirmList: draws("ConfirmList"),
      Items: draws("Items"),
      ItemRow: draws("ItemRow"),
    }).toEqual({ ConfirmList: 0, Items: 1, ItemRow: 0 });
  });

  it("draws no item again as the clock moves, none of its sizes saying an age", async () => {
    pinClock(1_800_000_000_000);
    try {
      open();
      await screen.findByRole("row", { name: "28 more: scroll the list" });
      renderedBy.clear();
      act(() => pinClock(1_800_000_060_000));
      expect(draws("ItemRowAt")).toBe(0);
    } finally {
      pinClock(undefined);
    }
  });

  it("draws each item's name a fixed number of times as its room is told its width", async () => {
    // The room's observer says a width as a browser's does, after the list is laid out.
    class Told {
      constructor(private readonly told: ResizeObserverCallback) {}
      observe(target: Element) {
        const entry = { target, contentRect: { width: 560 } } as unknown as ResizeObserverEntry;
        queueMicrotask(() => act(() => this.told([entry], this as unknown as ResizeObserver)));
      }
      unobserve() {}
      disconnect() {}
    }
    vi.stubGlobal("ResizeObserver", Told);
    try {
      open();
      await screen.findByRole("row", { name: /^28 more: scroll the list$/ });
      await waitFor(() =>
        expect(document.querySelectorAll('[data-part="cut-words"][data-fitted]')).toHaveLength(35),
      );
      expect({
        ConfirmList: draws("ConfirmList"),
        Items: draws("Items"),
        ItemRow: draws("ItemRow"),
        ItemRowAt: draws("ItemRowAt"),
        RowRoom: draws("RowRoom"),
      }).toEqual({ ConfirmList: 1, Items: 1, ItemRow: 35, ItemRowAt: 140, RowRoom: 4 });
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("watches each list's room with one observer, never an item's", async () => {
    // Each list's name room (`CutRoom`) is watched once; nothing in an item is watched.
    const watched: Element[] = [];
    class Watch {
      observe(target: Element) {
        watched.push(target);
      }
      unobserve() {}
      disconnect() {}
    }
    vi.stubGlobal("ResizeObserver", Watch);
    try {
      render(
        <ConfirmList
          title="Remove what can go?"
          description="Finished folders are removed."
          act="Remove"
          goes={GOES}
          stays={[{ id: "kept-1", name: "A kept folder", repo: "purlis", reason: "Not finished" }]}
          bytes={0}
          unmeasured={0}
          onAct={() => Promise.resolve()}
          onClose={() => undefined}
          returnTo={[]}
        />,
      );
      await screen.findByRole("grid", { name: /^Stays\b/ });
      const rooms = new Set(watched.filter((one) => one.matches('[data-part="cut-room"]')));
      expect(rooms.size).toBe(2);
      expect(watched.filter((one) => one.closest("[data-confirm-item]") !== null)).toEqual([]);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("adds no listener for an item, and one of its own for each list's scroll", async () => {
    // Added less taken away: React's strict mode takes every effect down and puts it back once.
    const held = new Map<EventTarget, number>();
    const add = EventTarget.prototype.addEventListener;
    const remove = EventTarget.prototype.removeEventListener;
    vi.spyOn(EventTarget.prototype, "addEventListener").mockImplementation(function (
      this: EventTarget,
      ...rest: Parameters<EventTarget["addEventListener"]>
    ) {
      if (this instanceof Element && this.closest("[data-confirm-item]") !== null)
        throw new Error(`an item listens for ${rest[0]}`);
      if (rest[0] === "scroll") held.set(this, (held.get(this) ?? 0) + 1);
      return add.apply(this, rest);
    });
    vi.spyOn(EventTarget.prototype, "removeEventListener").mockImplementation(function (
      this: EventTarget,
      ...rest: Parameters<EventTarget["removeEventListener"]>
    ) {
      if (rest[0] === "scroll") held.set(this, (held.get(this) ?? 0) - 1);
      return remove.apply(this, rest);
    });
    open();
    const list = await screen.findByRole("grid", { name: /^Goes\b/ });
    // Its own, which says what is below the box, and the one every list of the family holds
    // (React Aria's grid's).
    expect(held.get(list)).toBe(2);
  });
});
