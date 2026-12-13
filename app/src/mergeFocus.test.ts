// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { mergeFocusOf, sayMergeFocus, showsAWorkView, workViewInFront } from "./mergeFocus";
import {
  changesView,
  noTabs,
  openTab,
  openViewBesidePane,
  workView,
  type Content,
  type Tabs,
  type ViewRef,
} from "./tabs";

function told(): unknown[] {
  const sent: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "merge_watch_focus") sent.push((args as { focus: unknown }).focus);
    return null;
  });
  return sent;
}

describe("what the window tells the forge poller it shows (W3b, #735)", () => {
  afterEach(() => clearMocks());

  it("maps a Work view, a project in front and anything else to their focus", () => {
    expect(mergeFocusOf({ workView: true, project: "p" })).toBe("work");
    expect(mergeFocusOf({ workView: true, project: undefined })).toBe("work");
    expect(mergeFocusOf({ workView: false, project: "p" })).toBe("workspace");
    expect(mergeFocusOf({ workView: false, project: undefined })).toBe("elsewhere");
  });

  it("reads a Work view among the panes in front as one, and nothing else as one (W6)", () => {
    const view = (shown: ViewRef): Content => ({ kind: "view", view: shown, workspace: "alpha" });
    const chat: Content = { kind: "session", session: 3, chat: "3" };
    expect(showsAWorkView([view(workView("alpha"))])).toBe(true);
    expect(showsAWorkView([chat, view(workView("alpha"))])).toBe(true);
    expect(showsAWorkView([chat, view(changesView("alpha"))])).toBe(false);
    expect(showsAWorkView([])).toBe(false);
    // An extension's view of the same name is the extension's, not purlis's Work view.
    expect(showsAWorkView([view({ from: "acme", view: "work", key: "alpha" })])).toBe(false);
  });

  it("says it at once, again when the window gains the focus, and no more once stopped", () => {
    const sent = told();
    const stop = sayMergeFocus("workspace");
    expect(sent).toEqual(["workspace"]);
    window.dispatchEvent(new Event("focus"));
    expect(sent).toEqual(["workspace", "workspace"]);
    stop();
    window.dispatchEvent(new Event("focus"));
    expect(sent).toEqual(["workspace", "workspace"]);
  });

  it("reads a Work view beside a chat as drawn, unless the chat's pane is zoomed alone (W6)", () => {
    const chat = openTab(noTabs(), 3, "3");
    const id = chat.order[0];
    const chatPane = chat.byId[id].focused;
    const beside = openViewBesidePane(
      chat,
      chatPane,
      workView("alpha"),
      "Work · alpha",
      "alpha",
      "row",
    );
    const workPane = beside.byId[id].focused;
    expect(workPane).not.toBe(chatPane);
    expect(workViewInFront(beside)).toBe(true);
    expect(workViewInFront(chat)).toBe(false);

    const zoomedTo = (pane: number): Tabs => ({
      ...beside,
      byId: { ...beside.byId, [id]: { ...beside.byId[id], focused: pane, zoomed: pane } },
    });
    expect(workViewInFront(zoomedTo(chatPane))).toBe(false);
    expect(workViewInFront(zoomedTo(workPane))).toBe(true);
    // A zoom no longer holds once the focus has moved off its pane: both panes are drawn.
    const moved: Tabs = {
      ...beside,
      byId: { ...beside.byId, [id]: { ...beside.byId[id], focused: workPane, zoomed: chatPane } },
    };
    expect(workViewInFront(moved)).toBe(true);
  });

  it("never says hidden: every window hidden is the core's own reading", () => {
    const sent = told();
    for (const workView of [true, false])
      for (const project of ["p", undefined]) sayMergeFocus(mergeFocusOf({ workView, project }))();
    expect(sent).not.toContain("hidden");
  });
});
