// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { HomeWaits } from "./bindings";
import { HomeWaitsNotice, LOOKED_AT_EVERY_MS, QUIET_FOR_MS } from "./HomeWaitsNotice";

/** **Why a paired phone shows none of a project's chats for now** (#10619): said past a short while,
 *  with the session host's own words, until that host has answered. */

const PLANE = "/planes/one";

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
  cleanup();
  clearMocks();
});

/** The core, faked at its command boundary: since when it waits and why, and how many phones are
 *  paired. */
function aCore(now: { waits: HomeWaits | null; phones: number }) {
  mockIPC((cmd) => {
    if (cmd === "home_waits") return now.waits;
    if (cmd === "phones_shown")
      return { phones: Array.from({ length: now.phones }, () => ({})), route: null, pairing: null };
    return null;
  });
}

const passes = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const notice = () => screen.queryByText(/A paired phone shows nothing of this project's chats/);
const since = () => Math.floor(Date.now() / 1000);

describe("a project whose session host has not said what it masks", () => {
  it("is said once it takes a while, with why, until the host has answered", async () => {
    const now = { waits: { since: since(), why: "its link ended" } as HomeWaits | null, phones: 1 };
    aCore(now);
    render(<HomeWaitsNotice plane={PLANE} />);
    await passes(LOOKED_AT_EVERY_MS);
    expect(notice()).toBeNull();

    await passes(QUIET_FOR_MS);
    expect(notice()).toHaveTextContent(/mask in them: its link ended\. purlis asks it again/);

    now.waits = null;
    await passes(LOOKED_AT_EVERY_MS);
    expect(notice()).toBeNull();
  });

  it("is not said where no phone is paired", async () => {
    aCore({ waits: { since: since() - 600, why: null }, phones: 0 });
    render(<HomeWaitsNotice plane={PLANE} />);
    await passes(LOOKED_AT_EVERY_MS);
    expect(notice()).toBeNull();
  });
});
