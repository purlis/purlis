// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { recorded, undoLayout } from "./layoutUndo";
import {
  chatOf,
  closeChat,
  closeLayout,
  closeTab,
  type FiledIn,
  noTabs,
  noteUsed,
  openTab,
  selectTab,
  type Tabs,
} from "./tabs";

/**
 * **Closing the tab in front goes back to the tab you came from** (#11176). The window calls
 * `noteUsed` on every change, which is what these do after each one.
 */

/** Chats under 100 work in `alpha`, the rest in `beta`. */
const filed: FiledIn = (session) => (session < 100 ? "alpha" : "beta");

const open = (tabs: Tabs, session: number) => noteUsed(openTab(tabs, session));
const strip = (...sessions: number[]) => sessions.reduce(open, noTabs());
const of = (tabs: Tabs, session: number) => {
  const id = tabs.order.find((tab) => chatOf(tabs, tab) === session);
  if (id === undefined) throw new Error(`no tab for chat ${session}`);
  return id;
};
const go = (tabs: Tabs, session: number) => noteUsed(selectTab(tabs, of(tabs, session)));
const close = (tabs: Tabs, session: number) => noteUsed(closeTab(tabs, of(tabs, session), filed));
const front = (tabs: Tabs) => (tabs.inFront === undefined ? undefined : chatOf(tabs, tabs.inFront));

describe("closing the tab in front (#11176)", () => {
  it("brings back the tab that was in front before it, not its neighbour", () => {
    const tabs = go(strip(1, 2, 3), 1);

    expect(front(close(open(tabs, 4), 4))).toBe(1);
  });

  it("walks back through the history as tabs are closed in a row", () => {
    let tabs = go(go(go(strip(1, 2, 3, 4), 2), 4), 1);

    tabs = close(tabs, 1);
    expect(front(tabs)).toBe(4);
    tabs = close(tabs, 4);
    expect(front(tabs)).toBe(2);
    tabs = close(tabs, 2);
    expect(front(tabs)).toBe(3);
  });

  it("passes over a tab closed meanwhile, which moved nothing in front", () => {
    let tabs = go(go(go(strip(1, 2, 3, 4), 1), 2), 4);

    tabs = close(tabs, 2);
    expect(front(tabs)).toBe(4);
    expect(front(close(tabs, 4))).toBe(1);
  });

  it("takes the tab beside it when none was in front before", () => {
    // As after a restart: the tabs are put back, and only the front one has been in front.
    const put = [1, 2, 3].reduce((tabs, session) => openTab(tabs, session), noTabs());
    const tabs = noteUsed(selectTab(put, of(put, 3)));

    expect(front(close(tabs, 3))).toBe(2);
  });

  it("never leaves the workspace for the tab it came from (ADR 0036)", () => {
    const tabs = open(go(strip(1, 2, 101), 101), 3);

    expect(front(close(tabs, 3))).toBe(2);
  });

  it("goes back the same way when purlis itself closes the chat in front", () => {
    const tabs = go(go(strip(1, 2, 3), 1), 3);

    expect(front(noteUsed(closeChat(tabs, 3, filed)))).toBe(1);
  });

  it("goes back by Close tab too, and closing it again after Undo goes back again", () => {
    const tabs = go(go(strip(1, 2, 3), 1), 3);
    const id = of(tabs, 3);

    const closed = noteUsed(recorded(tabs, closeLayout(tabs, id, filed), "Closed 3."));
    expect(front(closed)).toBe(1);
    const back = noteUsed(undoLayout(closed));
    expect(front(back)).toBe(3);
    expect(front(close(back, 3))).toBe(1);
  });
});
