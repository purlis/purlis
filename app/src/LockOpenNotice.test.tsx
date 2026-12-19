// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { commands, type RepoLockUnread, type RepoUnlocked } from "./bindings";
import {
  LOCK_NOT_READ_MARK,
  LOCK_OPEN_MARK,
  LockOpenMark,
  LockUnreadMark,
  LockOpenNotice,
  OPEN_REPO_LOCKS,
  SEEN_AFTER_MS,
  acceptSaid,
  lockOpenSaid,
} from "./LockOpenNotice";
import { windowOnlyResult } from "./uiRpcLink";
import { DEPLOY_KEYS_SAYS, gapOf } from "./settings/lockRows.testkit";
import { hearSettingsShown, type SettingsAt } from "./settings/show";

/** What the core last told of chat 4's repos, which the test sets and the pane re-reads. */
const held = vi.hoisted(() => ({
  unlocked: [] as RepoUnlocked[],
  lockUnread: [] as RepoLockUnread[],
}));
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
        () => select({ noticed: { 4: { unlocked: held.unlocked, lockUnread: held.lockUnread } } }),
      ),
  };
});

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

/** Every `lock_warning_shown` the window asked, from here on. */
function seenAsked(): unknown[] {
  const asked: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "lock_warning_shown") asked.push(args);
    return null;
  });
  return asked;
}

/** Lets `ms` go by on the fake clock. */
const goBy = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

/** The window hidden, or drawn again. */
const windowIs = (state: DocumentVisibilityState) =>
  act(() => {
    vi.spyOn(document, "visibilityState", "get").mockReturnValue(state);
    document.dispatchEvent(new Event("visibilitychange"));
  });

/** A webview whose observer says what the test tells it of the pane being in sight. */
class Told {
  static tell: (inSight: boolean) => void = () => undefined;
  constructor(private readonly told: IntersectionObserverCallback) {}
  observe(target: Element) {
    Told.tell = (isIntersecting) =>
      this.told(
        [{ target, isIntersecting } as IntersectionObserverEntry],
        this as unknown as IntersectionObserver,
      );
    Told.tell(true);
  }
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return [];
  }
}

/** A webview whose observer sees every element out of sight: a pane not drawn. */
class OutOfSight {
  constructor(private readonly told: IntersectionObserverCallback) {}
  observe(target: Element) {
    this.told(
      [{ target, isIntersecting: false, intersectionRatio: 0 } as IntersectionObserverEntry],
      this as unknown as IntersectionObserver,
    );
  }
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return [];
  }
}

const SEEN = { plane: "/p", seen: { forge: "github", host: "github.com", repo: "acme/api" } };

afterEach(() => {
  cleanup();
  clearMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
  vi.restoreAllMocks();
  held.unlocked = [];
  held.lockUnread = [];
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

  it("opens Settings at Repo locks, from this chat", async () => {
    held.unlocked = [unlocked()];
    render(<LockOpenNotice plane="/p" session={4} />);
    const heard: SettingsAt[] = [];
    const stop = hearSettingsShown((at) => heard.push(at));
    await userEvent.click(screen.getByRole("button", { name: OPEN_REPO_LOCKS }));
    stop();
    expect(heard).toEqual([
      {
        level: "project",
        plane: "/p",
        link: { group: "project.lock" },
        origin: { plane: "/p", chat: 4 },
      },
    ]);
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

  it("uses up the repo's day once it stayed in sight for 3 seconds, and tells it once", async () => {
    vi.useFakeTimers();
    const asked = seenAsked();
    held.unlocked = [unlocked()];
    render(<LockOpenNotice plane="/p" session={4} />);
    await goBy(SEEN_AFTER_MS - 1);
    expect(asked).toEqual([]);
    await goBy(1);
    expect(asked).toEqual([SEEN]);
    tell(unlocked());
    await goBy(SEEN_AFTER_MS);
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await goBy(0);
    expect(asked).toEqual([SEEN]);
    expect(SEEN_AFTER_MS).toBe(3_000);
  });

  it("uses up nothing in sight for a second in a window then hidden, and counts over", async () => {
    vi.useFakeTimers();
    const asked = seenAsked();
    held.unlocked = [unlocked()];
    render(<LockOpenNotice plane="/p" session={4} />);
    await goBy(1_000);
    windowIs("hidden");
    await goBy(SEEN_AFTER_MS * 2);
    expect(asked).toEqual([]);
    windowIs("visible");
    await goBy(SEEN_AFTER_MS - 1);
    expect(asked).toEqual([]);
    await goBy(1);
    expect(asked).toEqual([SEEN]);
  });

  it("uses up nothing in a pane that left sight after a second, and counts over", async () => {
    vi.useFakeTimers();
    vi.stubGlobal("IntersectionObserver", Told);
    const asked = seenAsked();
    held.unlocked = [unlocked()];
    render(<LockOpenNotice plane="/p" session={4} />);
    await goBy(1_000);
    act(() => Told.tell(false));
    await goBy(SEEN_AFTER_MS * 2);
    expect(asked).toEqual([]);
    act(() => Told.tell(true));
    await goBy(SEEN_AFTER_MS - 1);
    expect(asked).toEqual([]);
    await goBy(1);
    expect(asked).toEqual([SEEN]);
  });

  it("dismissed at once uses up the day", async () => {
    vi.useFakeTimers();
    const asked = seenAsked();
    held.unlocked = [unlocked()];
    render(<LockOpenNotice plane="/p" session={4} />);
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await goBy(0);
    expect(asked).toEqual([SEEN]);
  });

  it("drawn out of sight uses up nothing until the person dismisses it", async () => {
    vi.useFakeTimers();
    vi.stubGlobal("IntersectionObserver", OutOfSight);
    const asked = seenAsked();
    held.unlocked = [unlocked()];
    render(<LockOpenNotice plane="/p" session={4} />);
    await goBy(SEEN_AFTER_MS * 2);
    expect(asked).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await goBy(0);
    expect(asked).toEqual([SEEN]);
  });

  it("on a linked device offers no accept and uses up nothing", async () => {
    vi.useFakeTimers();
    const was = { accept: commands.lockGapAccept, seen: commands.lockWarningShown };
    Object.assign(commands, {
      lockGapAccept: windowOnlyResult,
      lockWarningShown: windowOnlyResult,
    });
    try {
      const asked = seenAsked();
      held.unlocked = [unlocked()];
      render(<LockOpenNotice plane="/p" session={4} />);
      expect(screen.getByText(lockOpenSaid(unlocked()))).toBeTruthy();
      expect(screen.queryByRole("button", { name: acceptSaid(unlocked()) })).toBeNull();
      expect(screen.getByRole("button", { name: OPEN_REPO_LOCKS })).toBeTruthy();
      await goBy(SEEN_AFTER_MS * 2);
      expect(asked).toEqual([]);
    } finally {
      Object.assign(commands, { lockGapAccept: was.accept, lockWarningShown: was.seen });
    }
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

  it("says the repo is not fully locked, never that it is unlocked", () => {
    held.unlocked = [unlocked({ warn: false })];
    render(<LockOpenMark session={4} />);
    expect(screen.getByText(LOCK_OPEN_MARK)).toBeTruthy();
    expect(LOCK_OPEN_MARK).toBe("Not fully locked");
  });

  it("is not drawn where every repo is locked", () => {
    render(<LockOpenMark session={4} />);
    expect(screen.queryByRole("img")).toBeNull();
  });
});

const NOT_ADMIN =
  "GitHub shows a ruleset's bypass list only to someone who can edit it, and your sign-in cannot here.";

describe("LockUnreadMark (#9507)", () => {
  it("says on the pane head that a repo's lock was not read, with why on its title", () => {
    held.lockUnread = [
      { forge: "github", host: "github.com", repo: "acme/api", why: NOT_ADMIN },
      { forge: "github", host: "github.com", repo: "acme/web", why: NOT_ADMIN },
    ];
    render(<LockUnreadMark session={4} />);
    expect(screen.getByText(LOCK_NOT_READ_MARK)).toBeTruthy();
    expect(LOCK_NOT_READ_MARK).toBe("Lock not read");
    expect(
      screen.getByRole("img", {
        name: `purlis could not read the lock of acme/api. ${NOT_ADMIN} purlis could not read the lock of acme/web. ${NOT_ADMIN}`,
      }),
    ).toBeTruthy();
  });

  it("is not drawn where every repo's lock was read", () => {
    held.unlocked = [unlocked({ warn: false })];
    render(<LockUnreadMark session={4} />);
    expect(screen.queryByRole("img")).toBeNull();
  });
});
