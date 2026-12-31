// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import App from "./App";
import { CLOSE_HANDED, type WindowDraft } from "./bindings";
import { FROM_A_LINK_SAYS } from "./EndingChat";
import { findResult } from "./actionResult.testkit";

/**
 * **A close that keeps a chat's theme drafts, as the window asks it** (#2332, #2708, #2761): who
 * draws each kept theme is asked in turn, and a link's close of a chat with drafts is asked here.
 * The window reading what a mocked core answers; the engine's Keep is `drafts.rs`'s.
 */

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

/** The kept theme whose question cannot be drawn. */
const fault = vi.hoisted(() => ({ folder: undefined as string | undefined }));
vi.mock("./ThemeDraftStrip", async (original) => {
  const real = await original<typeof import("./ThemeDraftStrip")>();
  function KeepAsk(props: Parameters<typeof real.KeepAsk>[0]) {
    if (fault.folder === props.folder) throw new Error("the question broke");
    return <real.KeepAsk {...props} />;
  }
  return { ...real, KeepAsk };
});

afterEach(() => {
  fault.folder = undefined;
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

const PLANE = "/home/dev/plane";

const SIDEBAR = {
  root: PLANE,
  workspaces: [
    {
      name: "alpha",
      path: `${PLANE}/workspaces/alpha`,
      vision: "Ship it",
      todos: [],
      chats: [],
    },
  ],
  personas: ["steward"],
  persona: "steward",
  unfiled: [],
};

const START_OPTIONS = {
  profiles: [
    {
      name: "claude",
      kind: "claude",
      shown: "claude",
      source: "built-in",
      is_default: true,
      approval: null,
    },
  ],
  refused: [],
  personas: ["steward"],
  persona: "steward",
  persona_profiles: {},
  ignore_fix: null,
  declares_none: true,
};

const draft = (folder: string, session: number): WindowDraft => ({
  folder,
  session,
  chat: `steward ${session}`,
  workspace: null,
  kept_to: "project",
  replaces: false,
  changed: false,
  drawn: true,
  broken: [],
  refused: [],
  review: null,
  kept_refused: false,
});

const OTHER = "/home/dev/other";

/** Answers every command; chat 1, the one opened, has the theme drafts `folders`. With `both`,
 *  the window starts holding two projects, this one in front. */
function core(
  folders: readonly string[],
  both = false,
  /** Held until it settles: what the core answers about the drafts waits on it. */
  drafts?: Promise<void>,
): { asked: { cmd: string; args: unknown }[] } {
  const asked: { cmd: string; args: unknown }[] = [];
  let opened = 0;
  mockIPC(
    (cmd, args) => {
      asked.push({ cmd, args });
      if (cmd === "plane_at_launch")
        return both
          ? { plane: null, from: null, why: null }
          : { plane: PLANE, from: PLANE, why: null };
      if (cmd === "planes_to_restore" && both)
        return { windows: [{ planes: [PLANE, OTHER], active: 0 }], dropped: [] };
      if (cmd === "open_plane") return { plane: (args as { path: string }).path, ask: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      if (cmd === "running_sessions") return [];
      if (cmd === "opened_chats") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "start_details") return [];
      if (cmd === "start_options" || cmd === "start_options_first") return START_OPTIONS;
      if (cmd === "start_chat") return { session: ++opened };
      if (cmd === "smart_close_offer") return { available: false, why: null, close_first: true };
      if (cmd === "smart_closing") return [];
      if (cmd === "theme_drafts_of_chat") {
        const these =
          (args as { session: number }).session === 1
            ? folders.map((folder) => draft(folder, 1))
            : [];
        return drafts === undefined ? these : drafts.then(() => these);
      }
      if (cmd === "theme_draft_keep") return `${(args as { folder: string }).folder} is kept`;
      return null;
    },
    { shouldMockEvents: true },
  );
  return { asked };
}

/**
 * New chat in the empty pane in front (#4758): a chat fills an empty pane (#5289), so where a chat
 * shows already the strip's `+` opens a new tab first, and the chat gets a tab of its own as it
 * did when `+` started one. The sidebar's `+` is called New chat too, so the empty pane's is
 * asked for by where it is.
 */
async function pressNewChat() {
  const empty = await screen.findByTestId("empty-pane").catch(() => undefined);
  if (empty === undefined)
    await userEvent.click(await screen.findByRole("button", { name: "New tab" }));
  await userEvent.click(
    within(await screen.findByTestId("empty-pane")).getByRole("button", { name: "New chat" }),
  );
}

async function openAChat() {
  await pressNewChat();
  await userEvent.click(await screen.findByRole("button", { name: "Start chat" }));
  await screen.findByRole("button", { name: "More for steward 1" });
}

/**
 * Presses chat steward 1's End… in its pane's ⋯ (#4753): the one row that ends a chat, so the
 * one that asks about its drafts. A close ends nothing (#4756). Waits for no question: one test
 * holds the question back.
 */
async function pressEnd() {
  await userEvent.click(screen.getByRole("button", { name: "More for steward 1" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "End…" }));
}

/** Answers the close dialog on screen: Keep its drafts, then Close. */
async function keepAndClose() {
  const asking = await screen.findByRole("alertdialog");
  await userEvent.click(within(asking).getByRole("radio", { name: /^Keep/ }));
  await userEvent.click(within(asking).getByRole("button", { name: "Close" }));
}

const asked = (log: { cmd: string; args: unknown }[], cmd: string) =>
  log.filter((one) => one.cmd === cmd).map((one) => one.args);

describe("a close that keeps several theme drafts", () => {
  it("asks who draws each kept theme, one after the other", async () => {
    const { asked: log } = core(["dusk", "dawn"]);
    render(<App />);
    await openAChat();
    await pressEnd();
    await keepAndClose();

    await waitFor(() =>
      expect(
        asked(log, "theme_draft_keep").map((one) => (one as { folder: string }).folder),
      ).toEqual(["dusk", "dawn"]),
    );
    const first = await screen.findByRole("alertdialog", { name: "Who draws dusk?" });
    await userEvent.click(within(first).getByRole("button", { name: "Only for me" }));
    const second = await screen.findByRole("alertdialog", { name: "Who draws dawn?" });
    await userEvent.click(within(second).getByRole("button", { name: "Only for me" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(asked(log, "theme_choose").map((one) => (one as { theme: string }).theme)).toEqual([
      "dusk",
      "dawn",
    ]);
  });

  it("goes on to the next, choosing nothing, when one could not be drawn and is closed (#11011)", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    fault.folder = "dusk";
    const { asked: log } = core(["dusk", "dawn"]);
    render(<App />);
    await openAChat();
    await pressEnd();
    await keepAndClose();

    const broke = await screen.findByRole("dialog", { name: "This dialog hit an error" });
    await userEvent.click(within(broke).getByRole("button", { name: "Close" }));

    expect(await screen.findByRole("alertdialog", { name: "Who draws dawn?" })).toBeInTheDocument();
    expect(asked(log, "theme_choose")).toEqual([]);
  });
});

describe("a link's close of a chat with theme drafts", () => {
  it("is asked here, saying a link asked, Keep or Revert first", async () => {
    const { asked: log } = core(["dusk"]);
    render(<App />);
    await openAChat();
    await act(() => emit(CLOSE_HANDED, { plane: PLANE, sessions: [1] }));

    const asking = await screen.findByRole("alertdialog", { name: "End chat steward 1…?" });
    expect(asking.textContent).toContain(FROM_A_LINK_SAYS);
    // It starts on Cancel: a stray Return closes nothing a link asked for.
    await waitFor(() =>
      expect(within(asking).getByRole("button", { name: "Cancel" })).toHaveFocus(),
    );
    // Nothing closes until the drafts are answered here.
    expect(within(asking).getByRole("button", { name: "Close" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    expect(asked(log, "close_session")).toEqual([]);
    await keepAndClose();
    await waitFor(() => expect(asked(log, "theme_draft_keep")).toHaveLength(1));
  });

  it("never changes a close question already on screen, and says it was not asked", async () => {
    const { asked: log } = core(["dusk"]);
    render(<App />);
    await openAChat();
    await pressEnd();
    const asking = await screen.findByRole("alertdialog");
    const raised = asked(log, "show_window_holding").length;
    await act(() => emit(CLOSE_HANDED, { plane: PLANE, sessions: [1] }));
    await act(async () => {});
    expect(screen.getAllByRole("alertdialog")).toEqual([asking]);
    expect(asking.textContent).not.toContain(FROM_A_LINK_SAYS);
    expect(asked(log, "show_window_holding")).toHaveLength(raised);
    expect(await findResult(/while a question was on screen, so it was not asked/)).toBeTruthy();
  });

  it("never changes a question on screen in another project, nor brings its own forward", async () => {
    const { asked: log } = core(["dusk"], true);
    render(<App />);
    await openAChat();
    await pressEnd();
    const asking = await screen.findByRole("alertdialog");
    const raised = asked(log, "show_window_holding").length;
    await act(() => emit(CLOSE_HANDED, { plane: OTHER, sessions: [1] }));
    await act(async () => {});
    expect(screen.getAllByRole("alertdialog")).toEqual([asking]);
    expect(asking.textContent).not.toContain(FROM_A_LINK_SAYS);
    expect(asked(log, "show_window_holding")).toHaveLength(raised);
  });

  it("never opens over a dialog up in another project, nor brings its own forward", async () => {
    const { asked: log } = core(["dusk"], true);
    render(<App />);
    await openAChat();
    // The start of a new chat: a dialog, not an alert dialog.
    await pressNewChat();
    const starting = await screen.findByRole("dialog");
    const raised = asked(log, "show_window_holding").length;
    await act(() => emit(CLOSE_HANDED, { plane: OTHER, sessions: [1] }));
    await act(async () => {});
    expect(screen.getByRole("dialog")).toBe(starting);
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(asked(log, "show_window_holding")).toHaveLength(raised);
  });

  it("never opens over a dialog up in the same project", async () => {
    const { asked: log } = core(["dusk"]);
    render(<App />);
    await openAChat();
    await pressNewChat();
    const starting = await screen.findByRole("dialog");
    const raised = asked(log, "show_window_holding").length;
    await act(() => emit(CLOSE_HANDED, { plane: PLANE, sessions: [1] }));
    await act(async () => {});
    expect(screen.getByRole("dialog")).toBe(starting);
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(asked(log, "show_window_holding")).toHaveLength(raised);
  });

  it("is not asked while the person's own close is still being asked about", async () => {
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    const { asked: log } = core(["dusk"], false, held);
    render(<App />);
    await openAChat();
    await pressEnd();
    // The person's close is asking the core what it ends: no question is drawn yet.
    expect(screen.queryByRole("alertdialog")).toBeNull();
    const raised = asked(log, "show_window_holding").length;
    await act(() => emit(CLOSE_HANDED, { plane: PLANE, sessions: [1] }));
    await act(async () => answer());
    const asking = await screen.findByRole("alertdialog", { name: "End chat steward 1…?" });
    await act(async () => {});
    expect(screen.getAllByRole("alertdialog")).toEqual([asking]);
    expect(asking.textContent).not.toContain(FROM_A_LINK_SAYS);
    expect(asked(log, "show_window_holding")).toHaveLength(raised);
  });

  it("brings the window forward when it asks", async () => {
    const { asked: log } = core(["dusk"]);
    render(<App />);
    await openAChat();
    const raised = asked(log, "show_window_holding").length;
    await act(() => emit(CLOSE_HANDED, { plane: PLANE, sessions: [1] }));
    await screen.findByRole("alertdialog", { name: "End chat steward 1…?" });
    expect(asked(log, "show_window_holding").slice(raised)).toEqual([{ plane: PLANE }]);
  });

  it("asks nothing for several chats at once, and says to end each here (#4756)", async () => {
    // End… is one chat's, so a link naming two is not asked as one question.
    core(["dusk"]);
    render(<App />);
    await openAChat();
    await act(() => emit(CLOSE_HANDED, { plane: PLANE, sessions: [1, 7] }));
    expect(await findResult(/cannot be asked about together here/)).toBeTruthy();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("is not asked in a project this window does not hold", async () => {
    core(["dusk"]);
    render(<App />);
    await openAChat();
    await act(() => emit(CLOSE_HANDED, { plane: "/home/dev/other", sessions: [1] }));
    await act(async () => {});
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });
});
