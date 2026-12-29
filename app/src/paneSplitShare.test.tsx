// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { LayoutPanes } from "./LayoutPanes";
import { undoLayout } from "./layoutUndo";
import { type DropContext, dropOn } from "./paneDrop";
import { closePane, type Layout, type Tabs } from "./tabs";
import { tileAll, zoomedLayout, zoomFocusedPane } from "./tiling";

/**
 * **A split draws the share its tree holds** (#5291), whatever changed the tree, and a change
 * that turns a split as it moves its share draws too, where it once blanked the window (#10932).
 * Against the real `react-resizable-panels`, with each element given a size, since jsdom lays
 * nothing out: the fault was in when the library knows its group, which no stand-in has.
 */

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(2000);
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(2000);
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(
    new DOMRect(0, 0, 2000, 2000),
  );
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const TAB = 1;

/** A pane of a chat of its own: a drop refuses to move an empty one. */
const pane = (id: number): Layout => ({
  kind: "pane",
  pane: id,
  content: { kind: "session", session: id, chat: `chat ${id}` },
});
const split =
  (direction: "row" | "column") =>
  (share: number, a: Layout, b: Layout): Layout => ({
    kind: "split",
    direction,
    share,
    children: [a, b],
  });
const row = split("row");
const column = split("column");

const tabsOf = (layout: Layout, focused = 1): Tabs => ({
  byId: { [TAB]: { id: TAB, name: "ops", defaultName: "ops", focused, layout } },
  order: [TAB],
  inFront: TAB,
  named: { tabs: TAB, panes: 9 },
});

type Props = Parameters<typeof LayoutPanes>[0];

/** `layout` with nothing in its panes: what a pane holds is no part of how a split is drawn. */
const emptied = (layout: Layout): Layout =>
  layout.kind === "pane"
    ? { ...layout, content: { kind: "empty", workspace: "ops" } }
    : { ...layout, children: [emptied(layout.children[0]), emptied(layout.children[1])] };

/** The tab as the window draws it, its panes empty: only what one and a split read is given. */
function drawn(tabs: Tabs, shared = vi.fn()) {
  const tab = tabs.byId[TAB];
  const read = {
    plane: "/home/op/project",
    layout: emptied(zoomedLayout(tabs, TAB, tab.layout)),
    tab: TAB,
    focused: tab.focused,
    onFocus: vi.fn(),
    offerFor: () => undefined,
    closeOf: () => undefined,
    onPaneDoes: vi.fn(),
    runningIn: () => 0,
    split: { of: () => undefined, moved: vi.fn(), shared },
  };
  return (
    <StrictMode>
      <LayoutPanes {...(read as unknown as Props)} />
    </StrictMode>
  );
}

/** Each split on screen, outermost first: which way it goes and its first side's share. */
function splits(): string[] {
  return [...document.querySelectorAll<HTMLElement>("[data-group]")].map((group) => {
    const first = group.querySelector<HTMLElement>(":scope > [data-panel]");
    return `${group.style.flexDirection} ${Math.round(Number(first?.style.flexGrow))}`;
  });
}

const panesShown = () => screen.queryAllByText("Nothing in this pane yet").length;

/** Draws `before`, then `after` in its place, as the window does when the tabs change. */
function changed(before: Tabs, after: Tabs) {
  const { rerender } = render(drawn(before));
  rerender(drawn(after));
}

const ctx: DropContext = { filedIn: () => "ops", name: () => "a chat" };

/** 1 on the left at 70%, 2 over 3 on the right. */
const THREE = row(700, pane(1), column(400, pane(2), pane(3)));

describe("a split's share (#5291)", () => {
  it("is the tree's as it first draws, nested splits too", () => {
    render(drawn(tabsOf(THREE)));

    expect(splits()).toEqual(["row 70", "column 40"]);
  });

  it("takes the tree's share when only the share changes under a live group", () => {
    changed(tabsOf(row(300, pane(1), pane(2))), tabsOf(row(500, pane(1), pane(2))));

    expect(splits()).toEqual(["row 50"]);
  });

  it("stays where a separator's key put it as the tree says that share back", async () => {
    const shared = vi.fn();
    const { rerender } = render(drawn(tabsOf(row(700, pane(1), pane(2))), shared));
    fireEvent.keyDown(screen.getByRole("separator"), { key: "ArrowLeft" });
    await waitFor(() => expect(shared).toHaveBeenCalledWith("", 650));

    rerender(drawn(tabsOf(row(650, pane(1), pane(2))), shared));

    expect(splits()).toEqual(["row 65"]);
    expect(shared).toHaveBeenCalledOnce();
  });
});

describe("a split that turns as its share changes (#10932)", () => {
  it("draws Tile all over three panes, one split inside another", () => {
    const before = tabsOf(THREE);
    changed(before, tileAll(before, TAB));

    expect(panesShown()).toBe(3);
    expect(splits()).toEqual(["column 50", "row 50"]);
  });

  it("draws the Undo of a Tile all at the sizes it had", () => {
    const before = tabsOf(THREE);
    const tiled = tileAll(before, TAB);
    changed(tiled, undoLayout(tiled));

    expect(panesShown()).toBe(3);
    expect(splits()).toEqual(["row 70", "column 40"]);
  });

  it("draws a drop of a pane under the one it was beside", () => {
    const before = tabsOf(row(700, pane(1), pane(2)));
    const after = dropOn(
      before,
      { kind: "pane", tab: TAB, pane: 1 },
      { kind: "pane", tab: TAB, pane: 2, place: "bottom" },
      ctx,
      { width: 1600, height: 900 },
    );
    changed(before, after);

    expect(panesShown()).toBe(2);
    expect(splits()).toEqual(["column 50"]);
  });

  // Closing one, its chat ending, and a pane moved to another window all go this way.
  it("draws the split left when the pane beside it goes", () => {
    const before = tabsOf(THREE);
    changed(
      before,
      closePane(before, TAB, 1, () => "ops"),
    );

    expect(panesShown()).toBe(2);
    expect(splits()).toEqual(["column 40"]);
  });
});

describe("Focus this pane", () => {
  it("draws the pane alone, then its split at its sizes", () => {
    const before = tabsOf(THREE);
    const zoomed = zoomFocusedPane(before);
    const { rerender } = render(drawn(before));

    rerender(drawn(zoomed));
    expect(panesShown()).toBe(1);

    rerender(drawn(zoomFocusedPane(zoomed)));
    expect(panesShown()).toBe(3);
    expect(splits()).toEqual(["row 70", "column 40"]);
  });

  it("draws Tile all pressed while a pane is shown alone", () => {
    const zoomed = zoomFocusedPane(tabsOf(THREE));
    changed(zoomed, tileAll(zoomed, TAB));

    expect(panesShown()).toBe(3);
    expect(splits()).toEqual(["column 50", "row 50"]);
  });
});
