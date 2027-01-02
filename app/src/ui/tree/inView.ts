// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A tree drawn in part inside its view's scroll** (`drawnInPart="view"`, #11109): the Chats
 * list, whose view holds a head and each group's name over the rows as they scroll. React Aria's
 * virtualizer draws it, as it does a tree that is its own scroll; what it needs beside that is
 * here.
 *
 * - **One tree for every length.** Up to so many rows (`wholeUpTo`) each is in the
 *   page, as in a tree drawn whole; past it, the rows in sight and a few beside them. A list that
 *   comes to have more or fewer only has rows come into the page or leave it: no row that stays is
 *   drawn anew, so its place, the focus in it and what is open in it stay.
 * - **Every row has a place from the first draw.** React Aria lays out the rows near the sight
 *   alone and takes the rest to be so many rows high, and forgets each measured height when the
 *   tree changes width. The place of a row far down would move as the rows over it are drawn. Here
 *   every row is placed, at the height it was last measured at, or a row's own where it never was.
 * - **The rows in sight stay where they are** when a row above them turns out taller than it was
 *   taken to be (a finished task of two lines, met on the way up): the view is scrolled by as much,
 *   in the same frame. React Aria's own way scrolls the tree, and here the view is what scrolls.
 * - **What is asked of a row that is not in the page** is answered by the tree's rows as data:
 *   which row is under another or over it, and a row asked for by its key ({@link TreeReach}).
 */
import { useLayoutEffect } from "react";
import {
  ListLayout,
  Rect,
  type Key,
  type ListLayoutOptions,
  Size,
  type TreeItemContentRenderProps,
} from "react-aria-components";
import { scrollerOf } from "../list/scroller";

/** What a tree's rows know of it: its rows, its open ones and where the keyboard is. */
type TreeState = TreeItemContentRenderProps["state"];

type Nodes = Parameters<ListLayout<object>["update"]>[0];
type Placed = ReturnType<RowsInView["getLayoutInfo"]>;

/** A row of a tree, and not a group's name, which is a row to a reader alone. */
const ROW = '[data-scope="tree"][data-part="root"]';

/** **The list layout with every row placed**, which keeps the rows in sight where they are. */
export class RowsInView extends ListLayout<object, ListLayoutOptions> {
  /** How many rows are open in the tree, its groups' names not counted. */
  private rows = 0;
  /** What was last in sight, which a view that is hidden keeps drawn. */
  private sight: Rect | undefined;
  private tree: HTMLElement | null = null;

  /** `wholeUpTo`: the most rows drawn whole. */
  constructor(private readonly wholeUpTo: number) {
    super();
  }

  private onResized: () => void = () => {};
  /** Each row's height as it was last measured. */
  private heights = new Map<Key, number>();
  /** How much taller the rows above the sight came out, not placed yet, and placed but not
   *  scrolled by yet. */
  private owed = 0;
  private due = 0;
  private resized = false;
  /** The keyboard's row, where it was wholly in sight as rows came out at another height. */
  private kept: HTMLElement | null = null;
  /** Whether the rows have been placed anew since `kept` was taken. */
  private placed = false;

  /** The element of the tree it lays out, and who is told that a drawn row came to another
   *  height: the text's size may have changed. */
  standIn(tree: HTMLElement | null, onResized: () => void) {
    this.tree = tree;
    this.onResized = onResized;
  }

  /** Called by React Aria as a hook of the element around the rows: after each draw of them. */
  useLayoutOptions(): undefined {
    // eslint-disable-next-line react-hooks/rules-of-hooks -- a layout's own hook, which React Aria's Virtualizer calls as it draws (`Layout.useLayoutOptions`).
    useLayoutEffect(() => this.settle());
    return undefined;
  }

  private settle() {
    if (this.due !== 0 && this.tree !== null) {
      const by = this.due;
      this.due = 0;
      scrollerOf(this.tree).scrollTop += by;
    }
    // Rows in sight over the keyboard's own came out taller: it does not go out under the edge.
    if (this.placed && this.kept !== null && this.tree !== null) {
      const view = scrollerOf(this.tree);
      const under = this.kept.getBoundingClientRect().bottom - view.getBoundingClientRect().bottom;
      if (under > 0 && this.kept.isConnected) view.scrollTop += under;
      this.kept = null;
    }
    if (this.resized) {
      this.resized = false;
      this.onResized();
    }
  }

  update(context: Nodes) {
    const row = context.layoutOptions?.estimatedRowHeight;
    const name = context.layoutOptions?.estimatedHeadingHeight;
    // A row's own height changed (the text's size, the density): no height measured before holds.
    if (row !== this.estimatedRowSize || name !== this.estimatedHeadingSize) {
      this.heights.clear();
      this.layoutNodes.clear();
      this.owed = 0;
    }
    super.update(context);
    this.due += this.owed;
    this.owed = 0;
    this.placed = true;
  }

  protected buildCollection(offset?: number) {
    this.requestedRect = new Rect(0, 0, Infinity, Infinity);
    const nodes = super.buildCollection(offset);
    this.requestedRect = new Rect(0, 0, this.contentSize.width, this.contentSize.height);
    this.rows = nodes.reduce((rows, { layoutInfo, children = [] }) => {
      if (layoutInfo.type !== "section") return rows + 1;
      return rows + children.filter((child) => child.layoutInfo.type !== "header").length;
    }, 0);
    return nodes;
  }

  /** The rows drawn for `rect`, what is in sight: all of them in a tree of few. */
  getVisibleLayoutInfos(rect: Rect) {
    if (rect.area > 0) this.sight = rect.copy();
    // Nothing is in sight before the tree is measured.
    if (this.sight === undefined) return super.getVisibleLayoutInfos(rect);
    if (this.rows > this.wholeUpTo) return super.getVisibleLayoutInfos(this.sight);
    const { width, height } = this.contentSize;
    return super.getVisibleLayoutInfos(new Rect(0, 0, width, height));
  }

  /** By its height alone: a hidden tree has no width, and keeps its rows. */
  isVisible(node: Parameters<ListLayout<object>["isVisible"]>[0], rect: Rect): boolean {
    const at = node.layoutInfo.rect;
    return (at.y < rect.maxY && at.maxY > rect.y) || super.isVisible(node, rect);
  }

  protected buildItem(...of: Parameters<ListLayout<object>["buildItem"]>) {
    return this.asMeasured(of[0].key, () => super.buildItem(...of));
  }

  protected buildSectionHeader(...of: Parameters<ListLayout<object>["buildSectionHeader"]>) {
    return this.asMeasured(of[0].key, () => super.buildSectionHeader(...of));
  }

  /** A row placed anew, as high as it was last measured where the layout forgot it. */
  private asMeasured<T extends { layoutInfo: NonNullable<Placed>; validRect: Rect }>(
    key: Key,
    build: () => T,
  ): T {
    const known = this.layoutNodes.has(key) ? undefined : this.heights.get(key);
    const built = build();
    if (known !== undefined) {
      built.layoutInfo.rect.height = known;
      built.validRect = built.layoutInfo.rect.copy();
    }
    return built;
  }

  updateItemSize(key: Key, content: Size): boolean {
    const was = this.getLayoutInfo(key)?.rect.copy();
    const size = new Size(content.width, this.heightOf(key) ?? content.height);
    const changed = super.updateItemSize(key, size);
    this.heights.set(key, size.height);
    if (changed && was !== undefined) {
      if (was.maxY <= this.sightTop()) this.owed += size.height - was.height;
      this.kept ??= this.keyboardInSight();
      this.placed = false;
      this.resized = true;
    }
    return changed;
  }

  /** How high the drawn row `key` is itself: what React Aria measures, its content, counts the
   *  guide that reaches past it to the next, and no part of a pixel. */
  private heightOf(key: Key): number | undefined {
    const row = this.tree?.querySelector(`${ROW}[data-key="${CSS.escape(String(key))}"]`);
    return row?.getBoundingClientRect().height || undefined;
  }

  /** The keyboard's row, where the view shows the whole of it. */
  private keyboardInSight(): HTMLElement | null {
    const row = this.tree?.ownerDocument.activeElement?.closest<HTMLElement>(ROW);
    if (!this.tree || !row || !this.tree.contains(row)) return null;
    const at = row.getBoundingClientRect();
    const view = scrollerOf(this.tree).getBoundingClientRect();
    return at.top >= view.top && at.bottom <= view.bottom + 1 ? row : null;
  }

  /** The top of what the view shows of the rows, under what it holds over them, in the tree. */
  private sightTop(): number {
    const row = this.tree?.querySelector(ROW);
    if (!this.tree || !row) return 0;
    const held = Number.parseFloat(getComputedStyle(row).scrollMarginTop) || 0;
    return (
      scrollerOf(this.tree).getBoundingClientRect().top +
      held -
      this.tree.getBoundingClientRect().top
    );
  }
}

/** **A way to a row that may not be in the page** (#11109): what an owner asks the tree for. */
export interface TreeReach {
  /** Puts the tree's Tab stop on the row `key`, which draws it wherever it is; false where the
   *  tree has no such row open. In the page after the next draw. */
  draw: (key: Key) => boolean;
}

/**
 * **A tree's rows as data**, whichever of them are in the page: its state, as its drawn rows hand
 * it over, and where its Tab stop is.
 */
export class RowsAsData {
  private state: TreeState | undefined;
  /** The row its Tab stop was last asked onto. */
  private askedOnto: Key | undefined;
  /** Each open row's place, from 1, a group's name counted as the row it is. */
  private places: { of: TreeState["collection"]; at: Map<Key, number> } | undefined;

  /** The tree's state as a row of it was just drawn with. */
  take(state: TreeState) {
    this.state = state;
  }

  /** Whether the tree has `key` among its open rows. */
  private has(key: Key): boolean {
    const state = this.state;
    let node = state?.collection.getItem(key);
    if (state === undefined || !node) return false;
    while (node?.parentKey != null) {
      node = state.collection.getItem(node.parentKey);
      if (node?.type === "item" && !state.expandedKeys.has(node.key)) return false;
    }
    return true;
  }

  /** The keyboard's place, and its stop, moved to `key`. */
  draw(key: Key): boolean {
    if (!this.has(key)) return false;
    this.state?.selectionManager.setFocusedKey(key);
    return true;
  }

  /**
   * **The tree's Tab stop**: on `asked` once for each row it is asked onto, as it is there, and
   * never taken from where the keyboard left it.
   */
  keepTheStop(asked: Key | undefined) {
    const manager = this.state?.selectionManager;
    if (manager === undefined || asked === undefined) return;
    if (asked === this.askedOnto || !this.has(asked)) return;
    this.askedOnto = asked;
    if (!manager.isFocused && manager.focusedKey !== asked) manager.setFocusedKey(asked);
  }

  /** The first row under the keyboard's own, or the row it is under. */
  beside(which: "child" | "parent"): Key | undefined {
    const at = this.state?.selectionManager.focusedKey;
    const rows = this.state?.collection;
    if (at == null || rows === undefined) return undefined;
    if (which === "parent") {
      const over = rows.getItem(at)?.parentKey;
      return over != null && rows.getItem(over)?.type === "item" ? over : undefined;
    }
    let next = rows.getKeyAfter(at);
    while (next != null && rows.getItem(next)?.type !== "item") next = rows.getKeyAfter(next);
    return next != null && rows.getItem(next)?.parentKey === at ? next : undefined;
  }

  /** Says the place of the row around `within`, and how many rows its tree has, to a reader:
   *  the open ones, as it counts them in a tree drawn whole. */
  sayPlaces(within: Element | null) {
    const row = within?.closest('[role="row"]');
    const tree = row?.closest('[role="treegrid"]');
    const rows = this.state?.collection;
    if (!row || !tree || rows === undefined) return;
    if (this.places?.of !== rows) {
      const at = new Map<Key, number>();
      for (let key = rows.getFirstKey(); key != null; key = rows.getKeyAfter(key)) {
        const type = rows.getItem(key)?.type;
        if (type === "item" || type === "header") at.set(key, at.size + 1);
      }
      this.places = { of: rows, at };
    }
    const said = row.getAttribute("data-key") ?? "";
    const place = this.places.at.get(said) ?? this.places.at.get(Number(said));
    say(tree, "aria-rowcount", this.places.at.size);
    if (place !== undefined) say(row, "aria-rowindex", place);
  }
}

function say(element: Element, name: string, count: number) {
  if (element.getAttribute(name) !== String(count)) element.setAttribute(name, String(count));
}
