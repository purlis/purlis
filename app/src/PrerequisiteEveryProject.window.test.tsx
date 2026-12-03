// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import App from "./App";
import {
  PREREQUISITES_CHANGED,
  type OpenChat,
  type PolicyPress,
  type PolicyState,
  type Prerequisites,
} from "./bindings";
import { forgetInbox } from "./inboxRules";
import { forgetProjectViews } from "./projectViews";
import { WATCH } from "./projectPolicy.fixture";
import { forgetPolicies } from "./projectPolicy";
import { forgetPrerequisiteAnswers } from "./PrerequisiteDialog";
import { SETTLE_MS } from "./noticeSettle";
import { forgetWaits } from "./prerequisiteWaits";

/**
 * **A project behind with an open prerequisite shows a dot on its tab** (#7720; ADR 0130 §3,
 * §8), against the whole window with the core mocked: two projects open, the first in front, the
 * second's policy Broken. Its tab is named by the core's words for what is open; switching to it
 * raises the modal once, and an Accept clears both. A prerequisite is never an ask: the ✋ and
 * the Dock badge do not move for it.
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
  forgetInbox();
  forgetProjectViews();
  forgetPolicies();
  forgetPrerequisiteAnswers();
  forgetWaits();
});

const ONE = "/home/dev/one";
const TWO = "/home/dev/two";

/** The core's words for TWO's open policy prerequisite (`prerequisites::waiting_for`). */
const TWO_WAITS = /two's policy needs your answer in the purlis window on this machine/;

const chat = (plane: string, session: number): OpenChat => ({
  session,
  name: `steward ${session}`,
  cwd: `${plane}/workspaces/alpha`,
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

const BROKEN: PolicyState = { ...WATCH, unsealed: true, digest: "d2" };

/** TWO's list while its policy is Broken; ONE's is empty. */
const listOf = (plane: string, open: boolean): Prerequisites => ({
  plane,
  list:
    plane === TWO && open
      ? [
          {
            kind: "policy",
            state: "open",
            reasons: ["broken"],
            digest: "d2",
            needs_new_key: false,
            after_new_key: false,
            nothing_kept: false,
            seal_not_kept: null,
            policy: BROKEN,
          },
        ]
      : [],
});

/**
 * The core: both projects open in this window, ONE in front, TWO's policy Broken until Accept.
 * `press` is ONE's loosening press (M75-15), which opens no prerequisite (`Standing::waits`).
 */
function core(press: PolicyPress | null = null) {
  const badge: unknown[] = [];
  const accepted: unknown[] = [];
  let open = true;
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      const plane = (a.plane as string | undefined) ?? ONE;
      if (cmd === "plugin:window|set_badge_count") {
        badge.push(a.value ?? null);
        return null;
      }
      if (cmd === "plane_at_launch") return { plane: null, from: null, why: null };
      if (cmd === "planes_to_restore")
        return { windows: [{ planes: [ONE, TWO], active: 0 }], dropped: [], gone: [] };
      if (cmd === "open_plane") return { plane: a.path, ask: null };
      if (cmd === "opened_chats") return [chat(plane, 1)];
      if (cmd === "plane_sidebar")
        return structuredClone({
          root: plane,
          personas: ["steward"],
          persona: "steward",
          unfiled: [],
          workspaces: [
            {
              name: "alpha",
              path: `${plane}/workspaces/alpha`,
              vision: "",
              todos: [],
              colour: null,
              live: false,
              chats: [chat(plane, 1)],
            },
          ],
        });
      if (cmd === "asks_waiting") return { plane, asks: [], with_asking_chat: [], snoozed: [] };
      if (cmd === "project_prerequisites") return listOf(plane, open);
      if (cmd === "project_policy_state")
        return plane === TWO && open ? BROKEN : plane === ONE ? { ...WATCH, press } : WATCH;
      if (cmd === "accept_project_policy") {
        accepted.push(a);
        open = false;
        return WATCH;
      }
      if (cmd === "chat_states") return [];
      if (cmd === "stopping_chats") return [];
      if (cmd === "finished_tasks") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "running_sessions") return [];
      if (cmd === "dispatch_grants_needed") return [];
      if (cmd === "vault_refusals") return [];
      if (cmd === "owed_restarts") return [];
      if (cmd === "runners_away") return [];
      return null;
    },
    { shouldMockEvents: true },
  );
  return { badge, accepted };
}

function open(press: PolicyPress | null = null) {
  const held = core(press);
  mockWindows("main");
  render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
  return held;
}

const tab = (plane: string) => {
  const found = document.querySelector<HTMLElement>(`[role="tab"][data-directory="${plane}"]`);
  if (found === null) throw new Error(`no project tab for ${plane}`);
  return found;
};

const hand = () =>
  within(screen.getByRole("tablist", { name: "Attention" })).getByRole("tab", { name: /^Asks/ });

describe("a project behind with an open prerequisite (#7720)", () => {
  it("shows a dot on its tab, named by the core's words, and none on the project in front", async () => {
    open();
    await waitFor(() => expect(tab(TWO)).toHaveAccessibleDescription(TWO_WAITS));
    expect(tab(TWO).querySelector('[data-part="prerequisite"]')).not.toBeNull();
    expect(tab(ONE).querySelector('[data-part="prerequisite"]')).toBeNull();
    // Behind, it raises nothing: the modal waits until it is in front.
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("raises the modal once it is switched to, and an Accept clears the modal and the dot", async () => {
    const { accepted } = open();
    await waitFor(() => expect(tab(TWO)).toHaveAccessibleDescription(TWO_WAITS));

    await userEvent.click(tab(TWO));
    const alert = await screen.findByRole("alertdialog", {
      name: "two's policy needs your answer",
    });
    expect(screen.getAllByRole("alertdialog")).toHaveLength(1);
    // In front, its tab shows no dot: the modal and the Notice say it.
    expect(tab(TWO).querySelector('[data-part="prerequisite"]')).toBeNull();

    // The dialog family's settle guard takes no press that comes too soon after it opens.
    await act(() => new Promise((done) => setTimeout(done, SETTLE_MS + 50)));
    await userEvent.click(within(alert).getByRole("button", { name: "Accept" }));
    await waitFor(() => expect(accepted).toEqual([{ plane: TWO, shown: "d2" }]));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    // The core evaluates the list again after the press and tells every window.
    await act(() => emit(PREREQUISITES_CHANGED, listOf(TWO, false)));

    await userEvent.click(tab(ONE));
    await waitFor(() => expect(tab(ONE)).toHaveAttribute("aria-selected", "true"));
    expect(tab(TWO)).not.toHaveAccessibleDescription(TWO_WAITS);
    expect(tab(TWO).querySelector('[data-part="prerequisite"]')).toBeNull();
  });

  it("moves neither the ✋ count nor the Dock badge", async () => {
    const { badge } = open();
    await waitFor(() => expect(tab(TWO)).toHaveAccessibleDescription(TWO_WAITS));
    await waitFor(() => expect(badge.length).toBeGreaterThan(0));

    expect(hand()).toHaveAccessibleName("Asks");
    expect(badge.every((value) => value === null)).toBe(true);
    expect(tab(TWO)).not.toHaveAccessibleDescription(/waiting/);
  });
});

describe("a loosening press on the project in front (M75-15)", () => {
  it("stands a past-the-cap press's Notice among the window's standing lines, with Accept, though no prerequisite opens", async () => {
    const { accepted } = open({
      reason: "past-the-cap",
      rules: [{ id: "guards-merge-ban", kind: "loosens", what: "removed" }],
      modes: [],
      limits: [],
      local: [],
      other: [],
      commit: { sha: "0123abcd".repeat(5), subject: "Drop the merge ban", author: "Ada <ada@x>" },
      lost: null,
    });
    // The window's standing lines, where the policy prerequisite's Notice stands too (#7720).
    const notice = await waitFor(() => {
      const found = document.querySelector<HTMLElement>(
        '.inbox-notices [data-cause="policy-press"]',
      );
      if (found === null) throw new Error("no press Notice among the standing lines");
      return found;
    });
    expect(within(notice).getByText(/A commit went past the most/)).toBeTruthy();
    expect([...notice.querySelectorAll("button")].map((one) => one.textContent)).toContain(
      "Accept",
    );
    // ONE's list is empty: the press raises no modal and no prerequisite Notice of its own.
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(document.querySelector(`[data-cause="policy-prerequisite:${ONE}"]`)).toBeNull();
    expect(accepted).toEqual([]);
  });
});
