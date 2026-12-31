// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PoolDiskLow, PoolDiskShown, PoolsDisk } from "../bindings";
import { forgetTheReads } from "../reads";
import { PoolDiskGroup, PoolDiskLowHere, withDisk } from "./PoolDisk";

const SHOWN: PoolDiskShown = {
  pool: "builds",
  free: "210 GB of 387 GB",
  rows: [
    { label: "Build outputs", said: "168 GB", at: null },
    { label: "Branch folders", said: "32 GB", at: null },
    { label: "Runner images", said: "not read", at: null },
  ],
  why: null,
  at: "2026-12-31T12:00:00Z",
  low: null,
  almost_full: false,
};

const LOW: PoolDiskLow = {
  pools: ["builds", "nightly"],
  said: "Disk is low on builds and nightly: 21 GB free. Older runners hold 180 GB.",
  almost_full: false,
  older: true,
  pool: "builds",
  fall: 1,
  at: null,
};

const core = (pools: PoolDiskShown[], low: PoolDiskLow[] = []) =>
  mockIPC((cmd) => (cmd === "pools_disk" ? ({ pools, low } satisfies PoolsDisk) : null), {
    shouldMockEvents: true,
  });

afterEach(() => {
  cleanup();
  forgetTheReads();
  clearMocks();
});

const ago = (minutes: number) => new Date(Date.now() - minutes * 60_000 - 5_000).toISOString();

describe("a pool's disk on its page (#10756)", () => {
  it("says what is free of how much, then what holds it in the core's order", async () => {
    core([SHOWN]);
    render(<PoolDiskGroup pool="builds" />);
    await screen.findByText("210 GB of 387 GB");
    expect(screen.getByRole("heading", { name: "Disk" })).toBeInTheDocument();
    expect(screen.getAllByRole("term").map((one) => one.textContent)).toEqual([
      "Free",
      "Build outputs",
      "Branch folders",
      "Runner images",
    ]);
    expect(screen.getAllByRole("definition").map((one) => one.textContent)).toEqual([
      "210 GB of 387 GB",
      "168 GB",
      "32 GB",
      "not read",
    ]);
  });

  it("says not read, and never a size, for a pool no look has reached", async () => {
    core([]);
    render(<PoolDiskGroup pool="builds" />);
    expect(await screen.findByText("not read")).toBeInTheDocument();
    expect(screen.queryByText(/0 B/)).toBeNull();
  });

  it("keeps the last numbers of a pool with no link, and says when they were read", async () => {
    core([{ ...SHOWN, at: ago(40), why: "purlis has no link to this runner now." }]);
    render(<PoolDiskGroup pool="builds" />);
    expect(
      await screen.findByText("Read 40 minutes ago; purlis has no link to this runner now."),
    ).toBeInTheDocument();
    expect(screen.getByText("210 GB of 387 GB")).toBeInTheDocument();
  });

  it("keeps purlis's own name as it is written where no time is said", async () => {
    core([{ ...SHOWN, at: null, why: "purlis has no link to this runner now." }]);
    render(<PoolDiskGroup pool="builds" />);
    expect(await screen.findByText("purlis has no link to this runner now.")).toBeInTheDocument();
  });

  it("says why alone where the runner was never read", async () => {
    core([
      {
        ...SHOWN,
        free: "not read",
        at: null,
        why: "this runner's version does not say what holds its disk.",
      },
    ]);
    render(<PoolDiskGroup pool="builds" />);
    expect(
      await screen.findByText("This runner's version does not say what holds its disk."),
    ).toBeInTheDocument();
  });

  it("says of one older number when it was read", async () => {
    core([{ ...SHOWN, rows: [{ label: "Caches", said: "12 GB", at: ago(125) }] }]);
    render(<PoolDiskGroup pool="builds" />);
    expect(await screen.findByText("12 GB, read 2 hours ago")).toBeInTheDocument();
  });
});

describe("a low disk on the page of a pool on it (#10756)", () => {
  it("is drawn on each pool of that disk, is no second live region, and leads where it helps", async () => {
    core([], [LOW]);
    const onShow = vi.fn();
    render(<PoolDiskLowHere pool="nightly" tab="overview" onShow={onShow} />);
    const notice = await screen.findByText(LOW.said);
    // The window's Notice of the same disk was announced already.
    expect(screen.queryByRole("status")).toBeNull();
    expect(notice.closest("[data-cause]")).toHaveAttribute("data-cause", "pool-disk-low:builds");
    await userEvent.click(screen.getByRole("button", { name: "Show older runners" }));
    expect(onShow).toHaveBeenCalledWith("builds", "older");
  });

  it("offers no way to the disk where it is shown already, and does on the other tabs", async () => {
    core([], [{ ...LOW, older: false }]);
    const onShow = vi.fn();
    const at = (pool: string, tab: "overview" | "settings") => (
      <PoolDiskLowHere pool={pool} tab={tab} onShow={onShow} />
    );
    const { rerender } = render(at("builds", "overview"));
    await screen.findByText(LOW.said);
    expect(screen.queryByRole("button")).toBeNull();
    rerender(at("builds", "settings"));
    await userEvent.click(screen.getByRole("button", { name: "Show disk" }));
    expect(onShow).toHaveBeenCalledWith("builds", "overview");
    // What holds the most is another pool's, so its page is still somewhere to go.
    rerender(at("nightly", "overview"));
    expect(screen.getByRole("button", { name: "Show disk" })).toBeInTheDocument();
  });

  it("offers no way to the older runners on their own tab, and does on the others", async () => {
    core([], [LOW]);
    const at = (tab: "overview" | "older") => (
      <PoolDiskLowHere pool="builds" tab={tab} onShow={() => {}} />
    );
    const { rerender } = render(at("older"));
    await screen.findByText(LOW.said);
    expect(screen.queryByRole("button")).toBeNull();
    rerender(at("overview"));
    expect(screen.getByRole("button", { name: "Show older runners" })).toBeInTheDocument();
  });

  it("is not drawn on a pool of another disk", async () => {
    core([SHOWN], [LOW]);
    const { container } = render(
      <>
        <PoolDiskGroup pool="builds" />
        <div data-testid="far">
          <PoolDiskLowHere pool="far" tab="overview" onShow={() => {}} />
        </div>
      </>,
    );
    await screen.findByText("210 GB of 387 GB");
    expect(within(container).getByTestId("far")).toBeEmptyDOMElement();
  });
});

describe("a pool's line in the list while its disk is low (#10756)", () => {
  const low = { ...SHOWN, low: "Disk low, 21 GB free" };

  it("says so in place of a line that needs nothing", () => {
    expect(withDisk({ tone: "ok", says: "Linked" }, low)).toEqual({
      tone: "wait",
      says: "Disk low, 21 GB free",
    });
    const full = { ...SHOWN, low: "Disk almost full, 3 GB free", almost_full: true };
    expect(withDisk({ tone: "ok", says: "Linked" }, full)).toEqual({
      tone: "bad",
      says: "Disk almost full, 3 GB free",
    });
  });

  it("says it after what the pool needs already, whose mark stays", () => {
    expect(withDisk({ tone: "wait", says: "Sign-in needed" }, low)).toEqual({
      tone: "wait",
      says: "Sign-in needed. Disk low, 21 GB free",
    });
    expect(withDisk({ tone: "run", says: "Changing its runner…" }, low).says).toBe(
      "Changing its runner… Disk low, 21 GB free",
    );
  });

  it("changes nothing while there is room, or nothing was read", () => {
    const linked = { tone: "ok", says: "Linked" } as const;
    expect(withDisk(linked, SHOWN)).toBe(linked);
    expect(withDisk(linked, undefined)).toBe(linked);
  });
});
