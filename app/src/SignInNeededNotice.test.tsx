// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import type { SignInNeeded } from "./bindings";
import { SignInNeededNotice } from "./SignInNeededNotice";
import { hearSettingsShown, type SettingsAt } from "./settings/show";

/** What the core last told of chat 4's sign-in, which the test sets and the pane re-reads. */
const held = vi.hoisted(() => ({ needed: [] as SignInNeeded[] }));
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
        () => select({ noticed: { 4: { signIn: held.needed } } }),
      ),
  };
});

const tell = (...needed: SignInNeeded[]) =>
  act(() => {
    held.needed = needed;
    for (const on of listeners) on();
  });

afterEach(() => {
  cleanup();
  held.needed = [];
});

describe("SignInNeededNotice", () => {
  it("says nothing while the chat's sign-in is fine", () => {
    render(<SignInNeededNotice plane="/p" session={4} />);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("opens Settings at Accounts on Sign in, from this chat", async () => {
    held.needed = [{ host: "github.com", ended: false }];
    render(<SignInNeededNotice plane="/p" session={4} />);
    const heard: SettingsAt[] = [];
    const stop = hearSettingsShown((at) => heard.push(at));
    await userEvent.click(screen.getByRole("button", { name: "Sign in" }));
    stop();
    expect(heard).toEqual([
      {
        level: "you",
        plane: "/p",
        link: { group: "you.accounts" },
        origin: { plane: "/p", chat: 4 },
      },
    ]);
  });

  it("is put away by Dismiss and brought back by a new cause", async () => {
    held.needed = [{ host: "github.com", ended: false }];
    render(<SignInNeededNotice plane="/p" session={4} />);
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(/github\.com/)).toBeNull();

    tell({ host: "github.com", ended: true });
    expect(await screen.findByText(/Your sign-in to github\.com has ended/)).toBeTruthy();
  });

  it("tells a state again when it comes back after a dismissal and a change", async () => {
    held.needed = [{ host: "github.com", ended: false }];
    render(<SignInNeededNotice plane="/p" session={4} />);
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(/github\.com/)).toBeNull();

    tell({ host: "github.com", ended: true });
    expect(await screen.findByText(/Your sign-in to github\.com has ended/)).toBeTruthy();

    tell({ host: "github.com", ended: false });
    expect(await screen.findByText(/no sign-in to github\.com/)).toBeTruthy();
  });

  it("draws a Notice per host, and only the signed-in host's goes", () => {
    held.needed = [
      { host: "github.com", ended: false },
      { host: "gitlab.com", ended: true },
    ];
    render(<SignInNeededNotice plane="/p" session={4} />);
    expect(screen.getByText(/no sign-in to github\.com/)).toBeTruthy();
    expect(screen.getByText(/sign-in to gitlab\.com has ended/)).toBeTruthy();
    tell({ host: "github.com", ended: false });
    expect(screen.getByText(/no sign-in to github\.com/)).toBeTruthy();
    expect(screen.queryByText(/gitlab\.com/)).toBeNull();
  });

  it("goes when the core takes the sign-in down", () => {
    held.needed = [{ host: "github.com", ended: false }];
    render(<SignInNeededNotice plane="/p" session={4} />);
    expect(screen.getByText(/no sign-in to github\.com/)).toBeTruthy();
    tell();
    expect(screen.queryByText(/github\.com/)).toBeNull();
  });
});
