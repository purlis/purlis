// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { POOL_DISK, type PoolDiskLow, type PoolsDisk } from "./bindings";
import { PoolDiskNotice } from "./PoolDiskNotice";
import { forgetTheReads } from "./reads";

const LOW: PoolDiskLow = {
  pools: ["builds"],
  said: "Disk is low on builds: 21 GB free. Older runners hold 180 GB.",
  almost_full: false,
  older: true,
  pool: "builds",
  fall: 1,
  at: null,
};

function core(low: () => PoolDiskLow[]): string[] {
  const asked: string[] = [];
  mockIPC(
    (cmd) => {
      asked.push(cmd);
      return cmd === "pools_disk" ? ({ pools: [], low: low() } satisfies PoolsDisk) : null;
    },
    { shouldMockEvents: true },
  );
  return asked;
}

afterEach(() => {
  cleanup();
  forgetTheReads();
  clearMocks();
});

describe("the notice that a pool's disk is low (#10756)", () => {
  it("draws nothing while every disk has room", async () => {
    const asked = core(() => []);
    render(<PoolDiskNotice onOpenPool={() => {}} />);
    await waitFor(() => expect(asked).toContain("pools_disk"));
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("names the largest holder before anything fails, with that holder's own way out", async () => {
    core(() => [LOW]);
    const onOpenPool = vi.fn();
    render(<PoolDiskNotice onOpenPool={onOpenPool} />);
    const notice = await screen.findByRole("status");
    expect(notice).toHaveTextContent(LOW.said);
    expect(notice.closest("[data-cause]")).toHaveAttribute("data-cause", "pool-disk-low:builds");
    await userEvent.click(screen.getByRole("button", { name: "Show older runners" }));
    expect(onOpenPool).toHaveBeenCalledWith("builds", "older");
  });

  it("opens the pool where its older runners are not what holds the most", async () => {
    const said = "Disk is almost full on builds: 3 GB free. Build outputs hold 168 GB.";
    core(() => [{ ...LOW, said, almost_full: true, older: false }]);
    const onOpenPool = vi.fn();
    render(<PoolDiskNotice onOpenPool={onOpenPool} />);
    await screen.findByText(said);
    await userEvent.click(screen.getByRole("button", { name: "Open pool" }));
    expect(onOpenPool).toHaveBeenCalledWith("builds", "overview");
  });

  it("says when it was read once no runner says it now", async () => {
    core(() => [{ ...LOW, at: new Date(Date.now() - 40 * 60_000 - 5_000).toISOString() }]);
    render(<PoolDiskNotice onOpenPool={() => {}} />);
    expect(await screen.findByRole("status")).toHaveTextContent(`${LOW.said} Read 40 minutes ago.`);
  });

  it("put away, stays so until the disk falls further, and goes once it has room", async () => {
    let low = [LOW];
    const asked = core(() => low);
    render(<PoolDiskNotice onOpenPool={() => {}} />);
    await screen.findByText(LOW.said);
    await userEvent.click(screen.getByRole("button", { name: /dismiss/i }));
    await waitFor(() => expect(screen.queryByRole("status")).toBeNull());

    const before = asked.length;
    await emit(POOL_DISK);
    await waitFor(() => expect(asked.length).toBeGreaterThan(before));
    expect(screen.queryByRole("status")).toBeNull();

    low = [{ ...LOW, said: "Disk is low on builds: 16 GB free.", fall: 2 }];
    await emit(POOL_DISK);
    expect(await screen.findByRole("status")).toHaveTextContent("16 GB free");

    low = [];
    await emit(POOL_DISK);
    await waitFor(() => expect(screen.queryByRole("status")).toBeNull());
  });
});
