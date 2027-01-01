// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { emit, listen } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import App from "./App";
import type { OpenChat, Shown } from "./bindings";
import { forgetInbox } from "./inboxRules";
import { aTabForEachChat } from "./laidOut.testkit";
import { ASKS_CHANGED } from "./permissionAsks";
import { forgetProjectViews } from "./projectViews";
import type { WindowSaid } from "./windows";

/**
 * **Wherever an ask is shown, it is the registry's, now** (#11108), against the whole window
 * with the core mocked. The asks are held apart from what draws the window, so these hold what
 * that must never change: each ask that comes is listed and counted by itself, in its order; it
 * is counted in a hidden window too; the other windows are told each time; a torn-off tab shows
 * the same; one that ended can be answered no more; and an answer goes to its own ask.
 */

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane" data-session={session}>
      session {session}
    </div>
  ),
}));

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
  forgetInbox();
  forgetProjectViews();
});

const ONE = "/home/dev/one";

const chat = (session: number): OpenChat => ({
  session,
  name: `steward ${session}`,
  cwd: `${ONE}/workspaces/alpha`,
  harness: null,
  in_front: session === 1,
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

const CHATS = [chat(1), chat(2), chat(3)];

/** A permission prompt chat `session` holds on its hook, asked at `since`. */
const permission = (session: number, ask: string, says: string, since: number): Shown => ({
  session,
  ask,
  says,
  options: [
    { id: "allow", label: "Allow", allows: true },
    { id: "deny", label: "Deny", allows: false },
  ],
  source: "permission",
  chain: [`steward ${session}`],
  since,
  answer: { via: "hook" },
});

const FIRST = permission(2, "a-1", "Run cargo test", 100);
const SECOND = permission(3, "a-2", "Run npm test", 200);
/** Word for word the first one's request, from another chat. */
const ALIKE = permission(3, "a-3", "Run cargo test", 300);
const REPLY: Shown = {
  session: 1,
  ask: "question:1",
  says: "Waiting on your reply",
  options: [],
  source: "question",
  chain: ["steward 1"],
  since: 50,
  last_message: "Shall I ship it?",
  answer: { via: "in-its-pane" },
};

/** The window on a core whose project waits on `held.asks`, which a test changes. */
function open({ tabWindow }: { tabWindow?: number } = {}) {
  const held: { asks: Shown[] } = { asks: [] };
  const badge: unknown[] = [];
  const answered: { session: unknown; ask: unknown; option: unknown }[] = [];
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      if (cmd === "answer_ask") {
        answered.push({ session: a.session, ask: a.ask, option: a.option });
        return null;
      }
      if (cmd === "plugin:window|set_badge_count") {
        badge.push(a.value ?? null);
        return null;
      }
      if (cmd === "tab_window_handed")
        return tabWindow === undefined ? null : { plane: ONE, number: tabWindow };
      if (cmd === "plane_at_launch") return { plane: ONE, from: ONE, why: null };
      if (cmd === "planes_to_restore")
        return { windows: [{ planes: [ONE], active: 0 }], dropped: [], gone: [] };
      if (cmd === "open_plane") return { plane: a.path, ask: null };
      if (cmd === "opened_chats") return CHATS;
      if (cmd === "reopened_layout") {
        const laid = aTabForEachChat(CHATS, () => "alpha");
        return tabWindow === undefined
          ? laid
          : {
              ...laid,
              tabs: laid.tabs.map((tab) => (tab.front ? { ...tab, window: tabWindow } : tab)),
            };
      }
      if (cmd === "plane_sidebar")
        return structuredClone({
          root: ONE,
          personas: ["steward"],
          persona: "steward",
          unfiled: [],
          workspaces: [
            {
              name: "alpha",
              path: `${ONE}/workspaces/alpha`,
              vision: "",
              todos: [],
              colour: null,
              live: false,
              chats: CHATS,
            },
          ],
        });
      if (cmd === "asks_waiting") return { plane: ONE, asks: held.asks, with_asking_chat: [] };
      if (cmd === "charter_windows") return ["main", "window-1"];
      if (
        [
          "chat_states",
          "stopping_chats",
          "finished_tasks",
          "chats_that_would_not_start",
          "running_sessions",
          "dispatch_grants_needed",
          "vault_refusals",
          "owed_restarts",
          "runners_away",
        ].includes(cmd)
      )
        return [];
      return null;
    },
    { shouldMockEvents: true },
  );
  mockWindows(tabWindow === undefined ? "main" : "window-1");
  render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
  /** The project waits on `asks` now, and the core says so. */
  const waits = async (...asks: Shown[]) => {
    held.asks = asks;
    await act(() => emit(ASKS_CHANGED, { plane: ONE, asks }));
  };
  return { waits, badge, answered };
}

const hand = () =>
  within(screen.getByRole("tablist", { name: "Attention" })).getByRole("tab", { name: /^Asks/ });
const counts = (count: number) =>
  waitFor(() =>
    expect(hand()).toHaveAccessibleName(
      count === 0
        ? "Asks"
        : count === 1
          ? /^Asks 1 thing waits on you/
          : new RegExp(`^Asks ${count} things wait on you`),
    ),
  );
/** The rows of Asks, by what each says, from the top. */
const rows = () =>
  [...document.querySelectorAll<HTMLElement>('[role="row"].inbox-ask')].map(
    (row) => row.textContent ?? "",
  );
/** Every ask of the project is listed, whatever chat is in front. */
const underProject = async () =>
  userEvent.click(await screen.findByRole("radio", { name: /^Project/ }));

describe("the asks a window shows are the registry's, now (#11108)", () => {
  it("lists and counts each of two asks that come at once, the longest wait first", async () => {
    const { waits, badge } = open();
    await screen.findByRole("tabpanel", { name: "Asks" });
    await waits(SECOND, FIRST);
    await counts(2);
    await underProject();
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(rows()[0]).toContain("Run cargo test");
    expect(rows()[1]).toContain("Run npm test");
    await waitFor(() => expect(badge.at(-1)).toBe(2));
  });

  it("counts two chats' requests that say the same as two", async () => {
    const { waits, badge } = open();
    await screen.findByRole("tabpanel", { name: "Asks" });
    await waits(FIRST);
    await counts(1);
    await waits(FIRST, ALIKE);
    await counts(2);
    await waitFor(() => expect(badge.at(-1)).toBe(2));
  });

  it("counts an ask that comes while the window is hidden, before it is shown again", async () => {
    const { waits, badge } = open();
    await screen.findByRole("tabpanel", { name: "Asks" });
    await counts(0);
    vi.spyOn(document, "hidden", "get").mockReturnValue(true);
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    act(() => void document.dispatchEvent(new Event("visibilitychange")));
    await waits(FIRST);
    await waitFor(() => expect(badge.at(-1)).toBe(1));
    await counts(1);
    await waits();
    await waitFor(() => expect(badge.at(-1)).toBeNull());
    await counts(0);
  });

  it("tells the other windows each ask as it comes and as it goes", async () => {
    const { waits } = open();
    const told: WindowSaid[] = [];
    await listen<WindowSaid>("window-said", (event) => void told.push(event.payload));
    const last = () => told.at(-1)?.asks?.find((one) => one.plane === ONE);
    await screen.findByRole("tabpanel", { name: "Asks" });
    await waits(FIRST);
    await waitFor(() => expect(last()?.asks?.map((one) => one.ask)).toEqual(["a-1"]));
    await waits(FIRST, SECOND);
    await waitFor(() => expect(last()?.asks?.map((one) => one.ask)).toEqual(["a-1", "a-2"]));
    await waits(SECOND);
    await waitFor(() => expect(last()?.asks?.map((one) => one.ask)).toEqual(["a-2"]));
    expect(last()?.count).toBe(1);
  });

  it("answers the ask pressed and no other, and offers nothing for one that ended", async () => {
    const { waits, answered } = open();
    await screen.findByRole("tabpanel", { name: "Asks" });
    await waits(FIRST, SECOND);
    await underProject();
    await waitFor(() => expect(rows()).toHaveLength(2));
    // The first ends elsewhere, and the second moves up into its place.
    await waits(SECOND);
    await waitFor(() => expect(rows()).toHaveLength(1));
    const row = document.querySelector<HTMLElement>('[role="row"].inbox-ask') as HTMLElement;
    expect(row).toHaveTextContent("Run npm test");
    // Past the moment a row that has just moved takes no press (`noticeSettle.ts`).
    await waitFor(
      async () => {
        await userEvent.click(within(row).getByRole("button", { name: /^Deny/ }));
        expect(answered).toHaveLength(1);
      },
      { timeout: 6_000, interval: 300 },
    );
    expect(answered).toEqual([{ session: 3, ask: "a-2", option: "deny" }]);
    await waits();
    await waitFor(() => expect(rows()).toHaveLength(0));
  }, 20_000);

  it("shows a torn-off tab the ask its chat waits on, and takes it away as it ends", async () => {
    const { waits, badge } = open({ tabWindow: 1 });
    await screen.findByTestId("pane");
    await waits(REPLY);
    await waitFor(() =>
      expect(document.querySelector(".waiting-strip")).toHaveTextContent("Shall I ship it?"),
    );
    await waits();
    await waitFor(() => expect(document.querySelector(".waiting-strip")).toBeNull());
    // The Dock's number is its project window's to say, once.
    expect(badge).toEqual([]);
  });
});
