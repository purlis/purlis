// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "./App";
import type { LaidOut, OpenChat } from "./bindings";

/**
 * **Tile all, pressed in the whole window** (#10932): over a restored tab of three chats, one
 * split inside another and the outer one uneven, it took the window down. `paneSplitShare.test.tsx`
 * holds the other changes that turn a split.
 */

vi.mock("./SessionPane", async (original) => ({
  ...(await original<typeof import("./SessionPane")>()),
  SessionPane: ({ session }: { session: number }) => <div data-testid="pane">chat {session}</div>,
}));

const PLANE = "/home/dev/plane";

const chat = (session: number): OpenChat => ({
  session,
  name: `ide.${session}`,
  cwd: `${PLANE}/workspaces/ide`,
  harness: null,
  in_front: false,
  resumed: null,
  fresh: null,
  profile: null,
  persona: null,
  unreported: null,
  card: null,
  guessed: null,
  pinned: false,
  label: null,
  from: null,
});

/** 1 on the left at 70%, 2 over 3 on the right. */
const laid: LaidOut = {
  strip: null,
  tabs: [
    {
      workspace: null,
      pinned: false,
      window: 0,
      front: true,
      focused: "a",
      tree: {
        kind: "split",
        direction: "row",
        share: 700,
        a: { kind: "chat", chat: 1 },
        b: {
          kind: "split",
          direction: "column",
          share: 500,
          a: { kind: "chat", chat: 2 },
          b: { kind: "chat", chat: 3 },
        },
      },
    },
  ],
};

beforeEach(() => {
  localStorage.clear();
  mockIPC((cmd) => {
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
    if (cmd === "opened_chats") return [1, 2, 3].map(chat);
    if (cmd === "reopened_layout") return laid;
    if (cmd === "chat_states") return [];
    if (cmd === "chats_that_would_not_start") return [];
    return null;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
});

/** The panes on screen, each by the chat in it. */
const shown = () => screen.queryAllByTestId("pane").map((pane) => pane.textContent);

/** Which way each split of the tab goes, outermost first: each has a first side. */
const directions = () =>
  [...document.querySelectorAll('[data-panel][id^="pane-"][id$="a"]')].map(
    (side) => side.closest<HTMLElement>("[data-group]")?.style.flexDirection,
  );

it("shows every chat of the tab as a tile", async () => {
  render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
  await waitFor(() => expect(shown()).toEqual(["chat 1", "chat 2", "chat 3"]));
  expect(directions()).toEqual(["row", "column"]);

  await userEvent.click(screen.getByLabelText(/^Tile all/));

  await waitFor(() => expect(directions()).toEqual(["column", "row"]));
  expect(shown()).toEqual(["chat 1", "chat 2", "chat 3"]);
});
