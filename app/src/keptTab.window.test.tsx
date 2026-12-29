// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "./App";
import type { LaidTab, OpenChat } from "./bindings";
import { letGoOfKeptTerminals } from "./keptTerminals";
import { stripNamed } from "./test-strips";

/**
 * **A press on the strip, away from a tab of three panes and back, starts no terminal** (#8820),
 * against the whole window: what the window mounts in one go is what `keptTerminals.ts` counts
 * as shown together. The other counts are `SessionPane.keptTab.test.tsx`'s.
 */

// The renderer loads WebGL code jsdom has no context for; the pane draws with the DOM meanwhile.
vi.mock("./renderer", async (real) => ({
  ...(await real<typeof import("./renderer")>()),
  draw: () => new Promise(() => {}),
}));

// jsdom has no `matchMedia`, and xterm asks it for the display's pixel ratio as it opens.
vi.stubGlobal("matchMedia", (query: string) => ({
  matches: false,
  media: query,
  addEventListener: () => {},
  removeEventListener: () => {},
  addListener: () => {},
  removeListener: () => {},
}));

const chat = (session: number): OpenChat => ({
  session,
  name: `ide.${session}`,
  cwd: "/home/dev/plane/workspaces/ide",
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

const tab = (tree: LaidTab["tree"], front: boolean): LaidTab => ({
  workspace: null,
  pinned: false,
  window: 0,
  front,
  focused: front ? "a" : "",
  tree,
});

/** 1 on the left, 2 over 3 on the right. */
const threePanes: LaidTab["tree"] = {
  kind: "split",
  direction: "row",
  share: 500,
  a: { kind: "chat", chat: 1 },
  b: {
    kind: "split",
    direction: "column",
    share: 500,
    a: { kind: "chat", chat: 2 },
    b: { kind: "chat", chat: 3 },
  },
};

/** 4 beside 5. */
const twoPanes: LaidTab["tree"] = {
  kind: "split",
  direction: "row",
  share: 500,
  a: { kind: "chat", chat: 4 },
  b: { kind: "chat", chat: 5 },
};

/** The chats whose terminal was started, in order, and the ones whose was let go of. */
let started: number[] = [];
let released: number[] = [];

beforeEach(() => {
  localStorage.clear();
  started = [];
  released = [];
  mockIPC((cmd, args) => {
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "plane_at_launch")
      return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
    if (cmd === "opened_chats") return [1, 2, 3, 4, 5].map(chat);
    if (cmd === "reopened_layout")
      return {
        strip: null,
        tabs: [tab(threePanes, true), tab(twoPanes, false)],
      };
    if (cmd === "chat_states") return [];
    if (cmd === "chats_that_would_not_start") return [];
    if (cmd === "watch_session") {
      started.push((args as { session: number }).session);
      return { view: started.length, columns: 80, rows: 24, scrollback: 5000, newline: null };
    }
    if (cmd === "unwatch_session") released.push((args as { session: number }).session);
    return null;
  });
});

afterEach(() => {
  cleanup();
  // While this file's IPC mock still answers: letting go of a terminal closes its view.
  letGoOfKeptTerminals();
  clearMocks();
});

/** Waits until `count` panes are drawn, each with a terminal in it. */
const drawn = (count: number) =>
  waitFor(() => {
    const panes = screen.getAllByTestId("pane");
    expect(panes).toHaveLength(count);
    for (const pane of panes) expect(pane.querySelector(".xterm")).not.toBeNull();
  });

/** The window once the tab of three panes was shown and left for the tab of two. Strict mode
 *  mounts each pane twice, so only what comes after is counted. */
async function leftForTheTabOfTwo() {
  render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
  await drawn(3);
  const [three, two] = within(stripNamed("Tabs")).getAllByRole("tab");
  await userEvent.click(two);
  await drawn(2);
  await waitFor(() => expect(started).toEqual(expect.arrayContaining([4, 5])));
  started.length = 0;
  released.length = 0;
  return { three };
}

it("keeps all three terminals of the tab over a press away and back", async () => {
  const { three } = await leftForTheTabOfTwo();

  await userEvent.click(three);
  await drawn(3);

  expect(started).toEqual([]);
  expect(released).toEqual([]);
});

it("lets go of a closed pane's terminal, and of none of the tab before", async () => {
  const { three } = await leftForTheTabOfTwo();

  await userEvent.click(screen.getAllByRole("button", { name: "Close this pane" })[1]);
  await drawn(1);
  await waitFor(() => expect(released).toEqual([5]));
  await userEvent.click(three);
  await drawn(3);

  expect(started).toEqual([]);
  expect(released).toEqual([5]);
});
