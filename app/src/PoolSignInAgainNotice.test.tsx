// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { POOL_SIGN_INS_WANTED, type PoolSignInAgain } from "./bindings";
import { PoolSignInAgainNotice } from "./PoolSignInAgainNotice";

function core(wanted: () => PoolSignInAgain[]): string[] {
  const asked: string[] = [];
  mockIPC(
    (cmd) => {
      asked.push(cmd);
      return cmd === "pools_sign_in_again" ? wanted() : null;
    },
    { shouldMockEvents: true },
  );
  return asked;
}

afterEach(() => {
  cleanup();
  clearMocks();
});

describe("the notice that a pool's new runner needs its profiles signed in again (#10174)", () => {
  it("draws nothing where no pool has a profile to sign in again", async () => {
    const asked = core(() => []);
    render(<PoolSignInAgainNotice onOpenPools={() => {}} />);
    await waitFor(() => expect(asked).toContain("pools_sign_in_again"));
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("names the pool and each profile, and offers Pools settings", async () => {
    core(() => [{ pool: "builds", profiles: ["claude", "work", "codex"], ended: [] }]);
    const onOpenPools = vi.fn();
    render(<PoolSignInAgainNotice onOpenPools={onOpenPools} />);
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Pool builds has a new runner, and new chats start there. Sign in again on it: claude, work and codex.",
    );
    await userEvent.click(screen.getByRole("button", { name: "Open Pools settings" }));
    expect(onOpenPools).toHaveBeenCalled();
  });

  it("says once for a pool that a sign-in ended, whatever number of chats stopped (#10438)", async () => {
    core(() => [{ pool: "builds", profiles: [], ended: ["claude", "work"] }]);
    render(<PoolSignInAgainNotice onOpenPools={() => {}} />);
    const notice = await screen.findByRole("status");
    expect(notice).toHaveTextContent(
      "Sign-ins on pool builds ended, so chats on them stop there. Sign in again: claude and work.",
    );
    expect(notice).not.toHaveTextContent("has a new runner");
    expect(screen.getAllByRole("status")).toHaveLength(1);
  });

  it("says both in one Notice where a pool has both", async () => {
    core(() => [{ pool: "builds", profiles: ["codex"], ended: ["claude"] }]);
    render(<PoolSignInAgainNotice onOpenPools={() => {}} />);
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Pool builds has a new runner, and new chats start there. Sign in again on it: codex. A sign-in on pool builds ended, so chats on it stop there. Sign in again: claude.",
    );
    expect(screen.getAllByRole("status")).toHaveLength(1);
  });

  it("appears as an update remakes a runner, and goes once its profiles are signed in", async () => {
    let wanted: PoolSignInAgain[] = [];
    const asked = core(() => wanted);
    render(<PoolSignInAgainNotice onOpenPools={() => {}} />);
    await waitFor(() => expect(asked).toContain("pools_sign_in_again"));

    wanted = [{ pool: "builds", profiles: ["claude"], ended: [] }];
    await emit(POOL_SIGN_INS_WANTED);
    expect(await screen.findByRole("status")).toHaveTextContent("Sign in again on it: claude.");

    wanted = [];
    await emit(POOL_SIGN_INS_WANTED);
    await waitFor(() => expect(screen.queryByRole("status")).toBeNull());
  });
});
