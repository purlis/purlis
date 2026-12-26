// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import type { ChatBlocked } from "./bindings";
import { aWindow, rootOf, settled } from "./projectSwitch.testkit";
import { SETTLE_MS as ASKS_SETTLE_MS } from "./asks";
import { keepTheirOrder } from "./commandOrder";
import { followTheLanes } from "./reads";
import { countReactsCommits, drawnIn, renderedIn } from "./reactCommits.testkit";

// As `main.tsx` wires them: the lanes, then the store's following of them (`reads.ts`).
keepTheirOrder();
followTheLanes();

/**
 * **What a sandbox block draws of the Notices view.** A chat's sandbox can say the same block many
 * times a minute, and the view holds the notes of every chat in no pane, some thirty components
 * each. So a block already up draws nothing there, one of a chat in a pane draws none of the
 * standing lines, and one of a chat in no pane draws that chat's notes alone.
 *
 * Held by counts, the same on every machine (ADR 0086).
 */

countReactsCommits();

vi.mock("./SessionPane", async () => ({
  SessionPane: (await import("./countedPane.testkit")).CountedPane,
}));

// No beat runs and the clocks are held, so nothing but the block is drawn, as in
// `windowDraws.cost.test.tsx`.
vi.mock("./whileShown", async (actual) => ({
  ...(await actual<typeof import("./whileShown")>()),
  everyWhileShown: () => () => {},
  aBeatSince: () => false,
}));

beforeEach(() => {
  const now = performance.now();
  vi.spyOn(performance, "now").mockReturnValue(now);
  const today = Date.now();
  vi.spyOn(Date, "now").mockReturnValue(today);
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

const IN_A_PANE = 1;
const PANELESS = [4, 5, 6, 7, 8];

/** A block of `session`'s that asks nothing, made anew each time, as each event's payload is. */
const aBlock = (session: number): ChatBlocked => ({
  plane: rootOf(0),
  session,
  operation: "write",
  kind: "project-files",
  ours: true,
  harness: "claude",
  said: "a write to the project's own files",
  offer: "none",
  target: null,
  route: null,
  levels: [],
  held: false,
  ruled: null,
});

/** The window with {@link PANELESS} in no pane, and how to have `session`'s sandbox say its block. */
async function aWindowOfBlocks() {
  renderedIn.clear();
  const { asked, say } = await aWindow({
    projects: 1,
    chats: 8,
    workspaces: 1,
    paneless: PANELESS,
  });
  // The load is there: the view drew the notes of every chat in no pane.
  expect(drawnIn("notices", "StandingNotices"), "the standing lines").toBeGreaterThan(0);
  expect(drawnIn("notices", "ChatNotices"), "their notes").toBeGreaterThanOrEqual(PANELESS.length);
  return async (session: number) => {
    renderedIn.clear();
    await say("chat-sandbox-blocked", aBlock(session));
    // Past the asks' read a block starts, so what that read draws is counted with it.
    await act(async () => {
      await new Promise((done) => setTimeout(done, ASKS_SETTLE_MS * 4));
    });
    await settled(asked);
  };
}

describe("what a sandbox block draws of the Notices view", () => {
  it("draws nothing for a block that is up already, said again", async () => {
    const blocks = await aWindowOfBlocks();
    await blocks(PANELESS[0]);
    expect(drawnIn("notices", "SandboxBlockNotice"), "the block, first said").toBeGreaterThan(0);

    await blocks(PANELESS[0]);

    expect.soft(drawnIn("notices", "StandingNotices"), "the standing lines").toBe(0);
    expect.soft(drawnIn("notices", "ChatNotices"), "the chats' notes").toBe(0);
    expect.soft(drawnIn("notices", "Inbox"), "the view").toBe(0);
  }, 120_000);

  it("draws none of the standing lines for a block of a chat in a pane", async () => {
    const blocks = await aWindowOfBlocks();

    await blocks(IN_A_PANE);

    expect(drawnIn("PlaneView", "PlaneView"), "the window heard it").toBeGreaterThan(0);
    expect.soft(drawnIn("notices", "StandingNotices"), "the standing lines").toBe(0);
    expect.soft(drawnIn("notices", "ChatNotices"), "the chats' notes").toBe(0);
  }, 120_000);

  it("draws one chat's notes for a new block of a chat in no pane", async () => {
    const blocks = await aWindowOfBlocks();

    await blocks(PANELESS[0]);

    expect(drawnIn("notices", "SandboxBlockNotice"), "the block").toBeGreaterThan(0);
    expect(drawnIn("notices", "ChatNotices"), "the chats' notes").toBe(1);
  }, 120_000);
});
