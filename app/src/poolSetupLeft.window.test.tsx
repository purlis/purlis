// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, it, vi } from "vitest";
import App from "./App";
import type { PoolSetupShown, PoolSetupStep } from "./bindings";
import { askOpenPoolSetup, POOL_SETUP_STARTED } from "./poolSetupAsked";
import { forgetPools, forgetPoolSetupStarts } from "./pools";

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

const PLANE = "/home/dev/plane";

/** A new pool's setup, at its first step. */
const NEW: PoolSetupShown = {
  kind: "docker",
  pool: null,
  name: null,
  at: "where",
  noticed: false,
  others: [],
  recommended: "docker",
  contexts: {
    names: [],
    recommended: null,
    chosen: null,
    pools: [],
    joining: false,
    pinned: null,
    key_changed: false,
    kubeconfig: null,
  },
  steps: [
    {
      id: "where",
      name: "Where chats run",
      state: "current",
      line: null,
      findings: ["Docker is ready."],
      next: null,
      skippable: false,
      see: null,
      checks: [],
    } as unknown as PoolSetupStep,
  ],
};
const FIRST_STEP = { name: "Where should your chats run?" };
const TITLE = "Pool setup was started over in another window";

afterEach(() => {
  cleanup();
  clearMocks();
  act(() => forgetPoolSetupStarts());
  forgetPools();
});

/** A window on one project, with no pool made and Pool setup at its first step. */
async function aWindow() {
  mockIPC(
    (cmd) => {
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (cmd === "plane_sidebar")
        return { root: PLANE, workspaces: [], personas: [], persona: null, unfiled: [] };
      if (["running_sessions", "opened_chats", "chat_states"].includes(cmd)) return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "pool_setup") return NEW;
      return null;
    },
    { shouldMockEvents: true },
  );
  render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
  await screen.findByRole("button", { name: "New chat" });
}

const addedElsewhere = () =>
  act(() =>
    emit(POOL_SETUP_STARTED, {
      window: "window-2",
      left: { pool: null, name: "builds", kind: "docker" },
    }),
  );

const poolSetupTab = () => screen.findByRole("tab", { name: /Pool setup/ });

/** #9952: a tab behind another is not drawn, and its setup was replaced all the same. */
it("says another window's Add in a Pool setup tab that was open behind another", async () => {
  await aWindow();
  act(() => askOpenPoolSetup(PLANE));
  const tab = await poolSetupTab();
  await screen.findByRole("heading", FIRST_STEP);
  await userEvent.click(screen.getByRole("button", { name: "New tab" }));
  await waitFor(() => expect(tab).toHaveAttribute("aria-selected", "false"));

  await addedElsewhere();
  await userEvent.click(await poolSetupTab());

  expect(await screen.findByText(TITLE)).toBeVisible();
});

it("says nothing in a Pool setup tab opened after another window's Add", async () => {
  await aWindow();
  await addedElsewhere();

  act(() => askOpenPoolSetup(PLANE));

  await screen.findByRole("heading", FIRST_STEP);
  expect(screen.queryByText(TITLE)).toBeNull();
});
