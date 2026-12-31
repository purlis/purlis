// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import type { MemoryEndedShown } from "./bindings";
import { forgetMemoryEndedDismissals, MemoryEndedNotice } from "./MemoryEndedNotice";

/** What the core last told of chat 4's ended process, which the test sets and the pane reads. */
const held = vi.hoisted(() => ({ ended: null as MemoryEndedShown | null }));
const listeners = vi.hoisted(() => new Set<() => void>());

vi.mock("./chatState", async (importOriginal) => {
  const { useSyncExternalStore } = await import("react");
  return {
    ...(await importOriginal<typeof import("./chatState")>()),
    useChatsHere: () => ({}),
    useChatsSelect: (_chats: unknown, select: (states: unknown) => unknown) =>
      useSyncExternalStore(
        (on) => {
          listeners.add(on);
          return () => listeners.delete(on);
        },
        () => select({ noticed: { 4: { memoryEnded: held.ended } } }),
      ),
  };
});

const RUSTC: MemoryEndedShown = {
  total: "44.0 GB",
  process: {
    program: "rustc",
    used: "12.0 GB",
    chat_used: "24.0 GB",
    share: "13.0 GB",
    chats: 3,
  },
  times: 1,
};

const tell = (ended: MemoryEndedShown | null) =>
  act(() => {
    held.ended = ended;
    for (const on of listeners) on();
  });

afterEach(() => {
  cleanup();
  held.ended = null;
  forgetMemoryEndedDismissals();
});

describe("MemoryEndedNotice (#10429)", () => {
  it("says nothing while nothing was ended", () => {
    render(<MemoryEndedNotice plane="/p" session={4} />);
    expect(screen.queryByRole("status")).toBeNull();
    expect(document.body.textContent).toBe("");
  });

  it("says which process, what it used, the chat's share and the runner's total", () => {
    held.ended = RUSTC;
    render(<MemoryEndedNotice plane="/p" session={4} />);
    expect(document.body.textContent).toContain(
      "purlis ended this chat's rustc, because the runner was running out of memory. " +
        "It used 12.0 GB. This chat used 24.0 GB in all, and its share is 13.0 GB: " +
        "the runner has 44.0 GB for 3 chats.",
    );
  });

  it("says of one the system ended only that it did, and that it does not say whose", () => {
    held.ended = { ...RUSTC, process: null };
    render(<MemoryEndedNotice plane="/p" session={4} />);
    expect(document.body.textContent).toContain(
      "The system ended a process on this runner, because it was out of memory (44.0 GB). " +
        "It does not say whose.",
    );
    expect(document.body.textContent).not.toContain("this chat's");
  });

  it("names no program where the runner gave no plain name", () => {
    const process = { used: "1.0 GB", chat_used: "2.0 GB", share: "1.5 GB", chats: 1 };
    held.ended = { ...RUSTC, process: { ...process, program: null } };
    render(<MemoryEndedNotice plane="/p" session={4} />);
    expect(document.body.textContent).toContain("purlis ended this chat's process, because");
    expect(document.body.textContent).toContain("for 1 chat.");
  });

  it("stays put away on its pane's return, until another is ended", async () => {
    held.ended = RUSTC;
    const first = render(<MemoryEndedNotice plane="/p" session={4} />);
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(/12.0 GB/)).toBeNull();
    first.unmount();
    render(<MemoryEndedNotice plane="/p" session={4} />);
    expect(screen.queryByText(/12.0 GB/)).toBeNull();
    tell({ ...RUSTC, times: 2 });
    expect(await screen.findByText(/12.0 GB/)).toBeTruthy();
  });
});
