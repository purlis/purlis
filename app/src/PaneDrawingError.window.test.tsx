// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode, useLayoutEffect } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render as renderBare, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "./App";
import type { LaidOut, OpenChat, WindowErrorSeen } from "./bindings";
import { stripNamed } from "./test-strips";

/**
 * **A drawing error takes down what it is in, and no more** (#10944), against the whole window:
 * one pane of a split throws, or the split itself, and the rest of the window stays, the part at
 * fault offers to be shown again, its chat goes on, and the core hears the error.
 */

/** What throws, and how, until a test clears it. */
const faults = vi.hoisted(() => ({
  drawing: undefined as string | undefined,
  effect: undefined as string | undefined,
  split: undefined as string | undefined,
}));

vi.mock("./SessionPane", async (original) => {
  const real = await original<typeof import("./SessionPane")>();
  const { CHAT_KEYBOARD } = await import("./actions");
  /** Chat 2's pane is the one at fault. */
  function SessionPane({ session, focused }: { session: number; focused?: boolean }) {
    if (session === 2 && faults.drawing !== undefined) throw new TypeError(faults.drawing);
    useLayoutEffect(() => {
      if (session === 2 && faults.effect !== undefined) throw new Error(faults.effect);
    });
    return (
      <div
        className={focused ? "pane focused" : "pane"}
        data-testid="pane"
        data-session={session}
        {...{ [CHAT_KEYBOARD]: "" }}
      >
        session {session}
      </div>
    );
  }
  return { ...real, SessionPane };
});

// The split names its panes as it is drawn, outside each of them: where #10932 was thrown.
vi.mock("./panePlaces", async (original) => {
  const real = await original<typeof import("./panePlaces")>();
  return {
    ...real,
    paneNamesOf: (...asked: Parameters<typeof real.paneNamesOf>) => {
      if (faults.split !== undefined) throw new Error(faults.split);
      return real.paneNamesOf(...asked);
    },
  };
});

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

/** Chat 1 on the left with the keyboard, chat 2 on the right. */
const SPLIT: LaidOut = {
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
        share: 500,
        a: { kind: "chat", chat: 1 },
        b: { kind: "chat", chat: 2 },
      },
    },
  ],
};

let reported: WindowErrorSeen[];
let asked: string[];

beforeEach(() => {
  localStorage.clear();
  Object.assign(faults, { drawing: undefined, effect: undefined, split: undefined });
  reported = [];
  asked = [];
  // React says each caught error on the console, by design.
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  const open = [chat(1), chat(2)];
  mockIPC((cmd, args) => {
    asked.push(cmd);
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
    if (cmd === "opened_chats") return open;
    if (cmd === "plane_sidebar")
      return { root: PLANE, personas: [], persona: null, unfiled: open, workspaces: [] };
    if (cmd === "reopened_layout") return SPLIT;
    if (cmd === "chat_states" || cmd === "chats_that_would_not_start") return [];
    if (cmd === "report_window_error") reported.push((args as { error: WindowErrorSeen }).error);
    return null;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

const draw = () =>
  renderBare(
    <StrictMode>
      <App />
    </StrictMode>,
  );
const sessions = () => screen.queryAllByTestId("pane").map((pane) => pane.dataset.session);
/** The window around the panes: the title bar, the chat strip and the side views. */
const expectTheRestOfTheWindow = () => {
  expect(within(stripNamed("Tabs")).getAllByRole("tab")).toHaveLength(1);
  expect(screen.getByRole("tablist", { name: "Navigation" })).toBeInTheDocument();
};

describe("an error in one pane of a split (#10944)", () => {
  it.each([
    ["as it is drawn", "drawing"],
    ["in its effect", "effect"],
  ] as const)("thrown %s, leaves the other pane, the strip and the sidebar", async (_, how) => {
    faults[how] = `chat 2 broke ${how}`;
    draw();

    expect(await screen.findByText("This pane hit an error")).toBeInTheDocument();
    expect(sessions()).toEqual(["1"]);
    expectTheRestOfTheWindow();
  });

  it("is over once Show it again draws the pane afresh, and the pane is the focused one", async () => {
    faults.drawing = "chat 2 broke for now";
    draw();
    const again = await screen.findByRole("button", { name: "Show it again" });

    faults.drawing = undefined;
    await userEvent.click(again);

    await waitFor(() => expect(sessions()).toEqual(["1", "2"]));
    expect(screen.queryByText("This pane hit an error")).toBeNull();
    expect(document.querySelector<HTMLElement>(".pane.focused")?.dataset.session).toBe("2");
  });

  it("says so again where it breaks again, and the pane can be closed", async () => {
    faults.drawing = "chat 2 broke for good";
    draw();
    await userEvent.click(await screen.findByRole("button", { name: "Show it again" }));
    expect(screen.getByText("This pane hit an error")).toBeInTheDocument();

    const right = screen.getByRole("region", { name: "Right pane" });
    await userEvent.click(within(right).getByRole("button", { name: "Close this pane" }));

    await waitFor(() => expect(screen.queryByText("This pane hit an error")).toBeNull());
    expect(sessions()).toEqual(["1"]);
  });

  it("is handed to the core once, as an error the window did not catch is", async () => {
    faults.drawing = "chat 2 broke and is reported";
    draw();
    await userEvent.click(await screen.findByRole("button", { name: "Show it again" }));

    await waitFor(() => expect(reported).toHaveLength(1));
    expect(reported[0]).toMatchObject({
      name: "TypeError",
      message: "chat 2 broke and is reported",
      rejection: false,
    });
  });

  it("ends no chat", async () => {
    faults.drawing = "chat 2 broke and goes on";
    draw();
    await screen.findByText("This pane hit an error");

    expect(asked.filter((cmd) => /^(end|close|kill|stop|hibernate)_/.test(cmd))).toEqual([]);
  });
});

describe("an error in the split itself (#10932, #10944)", () => {
  it("leaves the strip and the sidebar, and Show it again draws the split", async () => {
    faults.split = "the split broke";
    draw();

    expect(await screen.findByText("This tab's split hit an error")).toBeInTheDocument();
    expectTheRestOfTheWindow();

    faults.split = undefined;
    await userEvent.click(screen.getByRole("button", { name: "Show it again" }));
    await waitFor(() => expect(sessions()).toEqual(["1", "2"]));
  });
});
