// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { POOL_NO_ROOM, type PoolNoRoom } from "./bindings";
import { PoolNoRoomNotice } from "./PoolNoRoomNotice";

const SAID = "No room on builds: 2 GB free. Branch folders hold 310 GB, caches 12 GB.";

function core(found: () => PoolNoRoom[]): string[] {
  const asked: string[] = [];
  mockIPC(
    (cmd) => {
      asked.push(cmd);
      return cmd === "pools_no_room" ? found() : null;
    },
    { shouldMockEvents: true },
  );
  return asked;
}

afterEach(() => {
  cleanup();
  clearMocks();
});

describe("the notice that a pool's runner had no room (#10752)", () => {
  it("draws nothing where every pool had room", async () => {
    const asked = core(() => []);
    render(<PoolNoRoomNotice onOpenPool={() => {}} />);
    await waitFor(() => expect(asked).toContain("pools_no_room"));
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("says what is free and what holds the disk, and opens the pool", async () => {
    core(() => [{ pool: "builds", said: SAID, refusal: 1 }]);
    const onOpenPool = vi.fn();
    render(<PoolNoRoomNotice onOpenPool={onOpenPool} />);
    const notice = await screen.findByRole("status");
    expect(notice).toHaveTextContent(SAID);
    expect(notice.closest("[data-cause]")).toHaveAttribute("data-cause", "pool-no-room:builds");
    await userEvent.click(screen.getByRole("button", { name: "Open pool" }));
    expect(onOpenPool).toHaveBeenCalledWith("builds");
  });

  it("stays one Notice at the next try, and goes once there is room", async () => {
    let found: PoolNoRoom[] = [{ pool: "builds", said: SAID, refusal: 1 }];
    core(() => found);
    render(<PoolNoRoomNotice onOpenPool={() => {}} />);
    await screen.findByText(SAID);

    found = [{ pool: "builds", said: "No room on builds: 1 GB free.", refusal: 2 }];
    await emit(POOL_NO_ROOM);
    await screen.findByText("No room on builds: 1 GB free.");
    expect(screen.getAllByRole("status")).toHaveLength(1);

    found = [];
    await emit(POOL_NO_ROOM);
    await waitFor(() => expect(screen.queryByRole("status")).toBeNull());
  });

  it("put away, stays so until the next refusal", async () => {
    let found: PoolNoRoom[] = [{ pool: "builds", said: SAID, refusal: 1 }];
    const asked = core(() => found);
    render(<PoolNoRoomNotice onOpenPool={() => {}} />);
    await screen.findByText(SAID);
    await userEvent.click(screen.getByRole("button", { name: /dismiss/i }));
    await waitFor(() => expect(screen.queryByRole("status")).toBeNull());

    const before = asked.length;
    await emit(POOL_NO_ROOM);
    await waitFor(() => expect(asked.length).toBeGreaterThan(before));
    expect(screen.queryByRole("status")).toBeNull();

    found = [{ pool: "builds", said: SAID, refusal: 2 }];
    await emit(POOL_NO_ROOM);
    expect(await screen.findByRole("status")).toHaveTextContent(SAID);
  });
});
