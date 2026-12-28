// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import type { ChatNoticed, DiskFullShown } from "./bindings";
import { diskFullOf, noticed, nothingKnown, type ChatStates } from "./chatState";
import { DiskFullMark, DiskFullNotice, forgetDiskFullDismissals } from "./DiskFull";

/** What the core last told of the project's chats, which the test sets and the parts read. */
const held = vi.hoisted(() => ({ states: null as unknown }));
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
        () => select(held.states),
      ),
  };
});

const SAID = "The disk this task works on is almost full: 1 GB free. Its commands may fail.";
const FULL: DiskFullShown = { said: SAID, at: "2026-12-27T20:00:00Z" };

/** The core's telling of chat 4, as it comes. */
const told = (disk_full: DiskFullShown | null): ChatNoticed => ({
  plane: "/p",
  session: 4,
  stuck: null,
  left_work: null,
  mode: null,
  sign_in: [],
  unlocked: [],
  lock_unread: [],
  undeclared: null,
  memory_ended: null,
  disk_full,
});

const tell = (full: DiskFullShown | null) =>
  act(() => {
    held.states = noticed(held.states as ChatStates, told(full));
    for (const on of listeners) on();
  });

held.states = nothingKnown;

afterEach(() => {
  cleanup();
  held.states = nothingKnown;
  forgetDiskFullDismissals();
});

const notice = () => screen.queryByRole("status", { name: "Disk almost full" });

describe("a task's disk that is almost full (#9010)", () => {
  it("is kept from the core's telling until it has room again, and for its own chat only", () => {
    const full = noticed(nothingKnown, told(FULL));
    expect(diskFullOf(full, 4)).toEqual(FULL);
    expect(diskFullOf(full, 5)).toBeUndefined();
    expect(noticed(full, told({ ...FULL }))).toBe(full);
    expect(diskFullOf(noticed(full, told(null)), 4)).toBeUndefined();
  });

  it("is said on its pane, and comes down once the disk has room", () => {
    render(<DiskFullNotice plane="/p" session={4} />);
    expect(notice()).toBeNull();
    tell(FULL);
    expect(notice()).toHaveTextContent(`${SAID} The chat that asked for it was told too.`);
    tell(null);
    expect(notice()).toBeNull();
  });

  it("stays dismissed for that fall, and comes back at the next one", async () => {
    tell(FULL);
    const first = render(<DiskFullNotice plane="/p" session={4} />);
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(notice()).toBeNull();
    first.unmount();
    render(<DiskFullNotice plane="/p" session={4} />);
    expect(notice()).toBeNull();
    tell(null);
    tell({ ...FULL, at: "2026-12-27T21:00:00Z" });
    expect(notice()).not.toBeNull();
  });

  it("is marked on its row while it lasts", () => {
    render(<DiskFullMark session={4} />);
    expect(screen.queryByRole("img")).toBeNull();
    tell(FULL);
    expect(screen.getByRole("img", { name: SAID })).toBeInTheDocument();
    tell(null);
    expect(screen.queryByRole("img")).toBeNull();
  });
});
