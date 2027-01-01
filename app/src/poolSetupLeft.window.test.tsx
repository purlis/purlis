// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, it, vi } from "vitest";
import App from "./App";
import type { PoolRow, PoolSetupShown, PoolSetupStep } from "./bindings";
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
    signs_in: null,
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

/** A window on one project, with the Docker pools `pools` made and Pool setup at its first step. */
async function aWindow(pools: readonly PoolRow[] = []) {
  mockIPC(
    (cmd) => {
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (cmd === "plane_sidebar")
        return { root: PLANE, workspaces: [], personas: [], persona: null, unfiled: [] };
      if (["running_sessions", "opened_chats", "chat_states"].includes(cmd)) return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "pool_setup") return NEW;
      if (cmd === "docker_pools" && pools.length > 0) return { pools, clusters: [], native: [] };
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

/** #10265: Settings is where a pool is set up, so no tab of it is opened. */
it("sets a pool up in Settings › Pools, never in a tab, and Close setup leaves the page", async () => {
  await aWindow();
  act(() => askOpenPoolSetup(PLANE));

  const pools = await screen.findByRole("region", { name: "Pools" });
  expect(await within(pools).findByRole("heading", FIRST_STEP)).toBeVisible();
  expect(screen.queryByRole("tab", { name: /Pool setup/ })).toBeNull();

  await userEvent.click(within(pools).getByRole("button", { name: "Close setup" }));
  expect(within(pools).queryByRole("heading", FIRST_STEP)).toBeNull();
  await waitFor(() =>
    expect(within(pools).getByRole("button", { name: "Add a pool…" })).toHaveFocus(),
  );
});

/** #10265: closed beside a pool, the setup hands the keyboard to the pool shown in its place. */
it("moves the keyboard to the pool shown as a setup is closed", async () => {
  await aWindow([
    {
      name: "builds",
      image: `ghcr.io/purlis/purlis-runner@sha256:${"4f".repeat(32)}`,
      limits: { cpus: "2", memory_mib: 4096, processes: 1024, tmp_mib: 1024 },
      suspend_after: "24h",
    },
  ]);
  act(() => askOpenPoolSetup(PLANE));
  const pools = await screen.findByRole("region", { name: "Pools" });
  await within(pools).findByRole("heading", FIRST_STEP);

  await userEvent.click(within(pools).getByRole("button", { name: "Close setup" }));
  const list = within(pools).getByRole("navigation", { name: "Your pools" });
  await waitFor(() => expect(within(list).getByRole("button", { name: "builds" })).toHaveFocus());
});

/** #9952: another window's Add replaces the setup on screen here. */
it("says another window's Add in a setup that was open", async () => {
  await aWindow();
  act(() => askOpenPoolSetup(PLANE));
  await screen.findByRole("heading", FIRST_STEP);

  await addedElsewhere();

  expect(await screen.findByText(TITLE)).toBeVisible();
});

it("says nothing in a setup opened after another window's Add", async () => {
  await aWindow();
  await addedElsewhere();

  act(() => askOpenPoolSetup(PLANE));

  await screen.findByRole("heading", FIRST_STEP);
  expect(screen.queryByText(TITLE)).toBeNull();
});
