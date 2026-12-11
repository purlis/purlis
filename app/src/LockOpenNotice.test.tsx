// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { RepoUnlocked } from "./bindings";
import {
  LockOpenMark,
  LockOpenNotice,
  OPEN_REPO_LOCKS,
  acceptSaid,
  lockOpenSaid,
} from "./LockOpenNotice";
import { DEPLOY_KEYS_SAYS, gapOf } from "./settings/lockRows.testkit";

/** What the core last told of chat 4's repos, which the test sets and the pane re-reads. */
const held = vi.hoisted(() => ({ unlocked: [] as RepoUnlocked[] }));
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
        () => select({ noticed: { 4: { unlocked: held.unlocked } } }),
      ),
  };
});

const askSettingsLink = vi.hoisted(() => vi.fn());
vi.mock("./settings/links", () => ({ askSettingsLink }));

const TAGS = "No active ruleset protects every tag.";

function unlocked(over: Partial<RepoUnlocked> = {}): RepoUnlocked {
  return {
    forge: "github",
    host: "github.com",
    repo: "acme/api",
    open: [gapOf(DEPLOY_KEYS_SAYS, false)],
    can_accept: true,
    warn: true,
    ...over,
  };
}

const tell = (...now: RepoUnlocked[]) =>
  act(() => {
    held.unlocked = now;
    for (const on of listeners) on();
  });

afterEach(() => {
  cleanup();
  clearMocks();
  held.unlocked = [];
  askSettingsLink.mockClear();
});

describe("LockOpenNotice", () => {
  it("says nothing while every repo of the chat's route is locked", () => {
    render(<LockOpenNotice plane="/p" session={4} />);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("warns of an open repo with its gaps, and says the chat goes on", () => {
    held.unlocked = [unlocked()];
    render(<LockOpenNotice plane="/p" session={4} />);
    expect(screen.getByText(lockOpenSaid(unlocked()))).toBeTruthy();
    expect(lockOpenSaid(unlocked())).toContain("A new write deploy key reopens this.");
    expect(lockOpenSaid(unlocked())).toContain("The chat goes on.");
  });

  it("is said on the pane of the day's first chat alone", () => {
    held.unlocked = [unlocked({ warn: false })];
    render(<LockOpenNotice plane="/p" session={4} />);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("opens Settings at Repo locks", async () => {
    held.unlocked = [unlocked()];
    render(<LockOpenNotice plane="/p" session={4} />);
    await userEvent.click(screen.getByRole("button", { name: OPEN_REPO_LOCKS }));
    expect(askSettingsLink).toHaveBeenCalledWith("/p", { group: "project.lock" });
  });

  it("accepts every gap it names through the window's accept press", async () => {
    const two = unlocked({ open: [gapOf(DEPLOY_KEYS_SAYS, false), gapOf(TAGS, false)] });
    held.unlocked = [two];
    const keys: string[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "lock_gap_accept") {
        keys.push((args as { gap: { key: string } }).gap.key);
        return [];
      }
      return null;
    });
    render(<LockOpenNotice plane="/p" session={4} />);
    await userEvent.click(screen.getByRole("button", { name: acceptSaid(two) }));
    await waitFor(() => expect(keys).toEqual([`key:${DEPLOY_KEYS_SAYS}`, `key:${TAGS}`]));
    expect(acceptSaid(two)).toBe("Accept these 2 gaps for this repo");
    expect(acceptSaid(unlocked())).toBe("Accept this gap for this repo");
  });

  it("offers no accept where the repo's id was not read, only the way to Settings", () => {
    held.unlocked = [unlocked({ can_accept: false })];
    render(<LockOpenNotice plane="/p" session={4} />);
    expect(screen.queryByRole("button", { name: acceptSaid(unlocked()) })).toBeNull();
    expect(screen.getByRole("button", { name: OPEN_REPO_LOCKS })).toBeTruthy();
  });

  it("goes once the core says the repo is locked", () => {
    held.unlocked = [unlocked()];
    render(<LockOpenNotice plane="/p" session={4} />);
    expect(screen.getByText(lockOpenSaid(unlocked()))).toBeTruthy();
    tell();
    expect(screen.queryByText(lockOpenSaid(unlocked()))).toBeNull();
  });
});

describe("LockOpenMark", () => {
  it("says on the pane head which repos are not fully locked, warned of or not", () => {
    held.unlocked = [unlocked({ warn: false }), unlocked({ repo: "acme/web", warn: false })];
    render(<LockOpenMark session={4} />);
    expect(
      screen.getByRole("img", {
        name: "acme/api, acme/web are not fully locked against this chat.",
      }),
    ).toBeTruthy();
  });

  it("is not drawn where every repo is locked", () => {
    render(<LockOpenMark session={4} />);
    expect(screen.queryByRole("img")).toBeNull();
  });
});
