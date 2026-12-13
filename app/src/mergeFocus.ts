// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect } from "react";
import { commands, type MergeFocus } from "./bindings";
import { contentsOf, workOf, type Content, type Tabs } from "./tabs";
import { zoomedOf } from "./tiling";

/**
 * **What the window tells the forge poller it shows** (W3b, #735; R-228): the merge watch, and
 * the item cache's fill it drives, poll each forge account at the pace this sets (`forge::poll`'s
 * `Focus`): every minute for an open Work view, every five for a visible workspace, every fifteen
 * for anything else. Until a window says, nothing is polled at all.
 *
 * - **A Work view open** is `work`, **a project in front** is `workspace`, **anything else the
 *   window draws** (the opener, Settings alone) is `elsewhere`.
 * - **Every window hidden is the core's own reading** (`planewatch::windows().any_shown()`): no
 *   window sends `hidden`, since one window going behind another app must not stop the polling
 *   another window shows.
 * - **Several windows**: the window the person is in says last, so each says again when it gains
 *   the focus.
 */
/**
 * **Whether a Work view is drawn** among the panes of the tab in front, `drawn` (W6): a Work tab
 * in front, or a Work view in a pane beside a chat. A Work tab behind another is not drawn.
 */
export function showsAWorkView(drawn: readonly Content[]): boolean {
  return drawn.some((content) => content.kind === "view" && workOf(content.view) !== undefined);
}

/**
 * **Whether the tab in front of `tabs` draws a Work view** ({@link showsAWorkView}): of its panes,
 * the one zoomed to fill it alone while a zoom holds (`tiling.zoomedOf`), else every pane.
 */
export function workViewInFront(tabs: Tabs): boolean {
  const front = tabs.inFront;
  if (front === undefined) return false;
  const zoomed = zoomedOf(tabs, front);
  return showsAWorkView(
    contentsOf(tabs, front)
      .filter(({ pane }) => zoomed === undefined || pane === zoomed)
      .map(({ content }) => content),
  );
}

export function mergeFocusOf(shown: {
  workView: boolean;
  project: string | undefined;
}): MergeFocus {
  if (shown.workView) return "work";
  return shown.project === undefined ? "elsewhere" : "workspace";
}

/** Tells the poller `focus`; a refusal changes nothing the window shows, so it is let go. */
function tell(focus: MergeFocus): void {
  void commands.mergeWatchFocus(focus).catch(() => undefined);
}

/**
 * Tells the poller `focus` now, and again each time this window gains the focus. Answers how to
 * stop.
 */
export function sayMergeFocus(focus: MergeFocus): () => void {
  tell(focus);
  const again = () => tell(focus);
  window.addEventListener("focus", again);
  return () => window.removeEventListener("focus", again);
}

/** {@link sayMergeFocus} for the window's root, said again whenever `focus` changes. */
export function useMergeFocus(focus: MergeFocus): void {
  useEffect(() => sayMergeFocus(focus), [focus]);
}
