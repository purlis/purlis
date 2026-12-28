// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { OlderRemoval, OlderStanding, PoolOlder } from "../bindings";
import { OlderRunners } from "./OlderRunners";

const older = (runner: string, standing: OlderStanding, left: string[] = []): PoolOlder => ({
  runner,
  standing,
  left,
});

let asked: unknown[] = [];
let read = 0;
let came: (OlderRemoval | { refused: string })[] = [];

beforeEach(() => {
  asked = [];
  read = 0;
  came = [];
  mockIPC((cmd, args) => {
    if (cmd === "docker_pool_remove_older_runner") {
      asked.push(args);
      const now = came.shift() ?? { state: "removed", left: null };
      if ("refused" in now) throw now.refused;
      return now;
    }
    if (cmd === "docker_pool_version") read += 1;
    return null;
  });
});
afterEach(() => {
  cleanup();
  clearMocks();
});

const draw = (...all: PoolOlder[]) => render(<OlderRunners pool="builds" older={all} />);
const press = async (name: string, where: HTMLElement = document.body) =>
  userEvent.click(await within(where).findByRole("button", { name }));
const ask = (name: string) => screen.findByRole("alertdialog", { name });

describe("a pool's older runners (#10184)", () => {
  it.each<[string, OlderStanding, string, string]>([
    ["running", { state: "draining", chats: 2 }, "Running", "2 chats still run there"],
    [
      "running with one chat",
      { state: "draining", chats: 1 },
      "Running",
      "1 chat still runs there",
    ],
    [
      "running with none counted",
      { state: "draining", chats: null },
      "Running",
      "Goes once nothing on it is left to bring back",
    ],
    ["stopped", { state: "stopped" }, "Stopped", "Waits for purlis to check it"],
    ["held", { state: "held" }, "Held", "Holds its chats' conversations"],
    [
      "unchecked",
      { state: "not_checked", left: "stopped" },
      "Not checked",
      "Stopped before purlis could check it",
    ],
    [
      "only its home left",
      { state: "not_checked", left: "home_only" },
      "Not checked",
      "Only its saved home is left",
    ],
    [
      "not read",
      { state: "not_read" },
      "Not read",
      "Docker did not say whether it runs, so it can't be removed now",
    ],
  ])("lists one that is %s with its state", (_, standing, word, line) => {
    draw(older("builds-old", standing));
    const list = screen.getByRole("grid", { name: "Older runners of pool builds" });
    const row = within(list).getByRole("row", { name: "builds-old" });
    expect(within(row).getByText(word)).toBeInTheDocument();
    expect(within(row).getByText(line)).toBeInTheDocument();
  });

  it("asks before it removes one that runs, naming what goes, and removes that one", async () => {
    draw(
      older("builds-old", { state: "draining", chats: 0 }, ["a stash in alpha"]),
      older("builds-older", { state: "stopped" }),
    );
    await press("Remove runner builds-old");
    const first = await ask("Remove runner builds-old?");
    expect(first).toHaveAccessibleDescription(
      /Its container and home are removed from your Docker, with any conversation there not yet brought back\. Its sign-ins move to the pool's runner first\..*a stash in alpha.*Pool builds and its runner now stay/,
    );
    expect(asked).toEqual([]);

    await press("Remove runner", first);
    await waitFor(() => expect(read).toBe(1));
    expect(asked).toEqual([
      { runner: "builds-old", shown: ["a stash in alpha"], unchecked: false, discarding: false },
    ]);
  });

  it("shows the one being removed at work, and takes no press on any until it is done", async () => {
    let done: (now: OlderRemoval) => void = () => undefined;
    mockIPC((cmd, args) => {
      if (cmd !== "docker_pool_remove_older_runner") return null;
      asked.push(args);
      return new Promise<OlderRemoval>((settle) => {
        done = settle;
      });
    });
    draw(older("builds-1", { state: "stopped" }), older("builds-2", { state: "stopped" }));
    await press("Remove runner builds-1");
    await press("Remove runner", await screen.findByRole("alertdialog"));
    const work = await screen.findByRole("button", { name: "Remove runner builds-1 Working…" });
    const other = screen.getByRole("button", { name: "Remove runner builds-2" });
    expect(work).toHaveAttribute("aria-busy", "true");
    expect(work.querySelector(".spinning")).not.toBeNull();
    expect(other).toHaveAttribute("aria-disabled", "true");
    expect(other).not.toHaveAttribute("aria-busy");
    await userEvent.click(other);
    await userEvent.click(work);
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(asked).toHaveLength(1);
    done({ state: "removed", left: null });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Remove runner builds-2" })).not.toHaveAttribute(
        "aria-disabled",
      ),
    );
  });

  it("removes nothing on Cancel, and leaves the keyboard on its button", async () => {
    draw(older("builds-old", { state: "draining", chats: 0 }));
    await press("Remove runner builds-old");
    await press("Cancel", await ask("Remove runner builds-old?"));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Remove runner builds-old" })).toHaveFocus(),
    );
    expect(asked).toEqual([]);
  });

  it("says that one which does not run goes unchecked", async () => {
    draw(older("builds-old", { state: "not_checked", left: "home_only" }));
    await press("Remove runner builds-old");
    const first = await ask("Remove runner builds-old?");
    expect(first).toHaveAccessibleDescription(/any work only it holds is lost with it/);
    expect(first).not.toHaveAccessibleDescription(/sign-ins/);
    await press("Remove runner", first);
    await waitFor(() => expect(asked).toHaveLength(1));
    expect(asked[0]).toMatchObject({ unchecked: true, discarding: false });
  });

  it("asks again before conversations it found go", async () => {
    came = [{ state: "holds_conversations", unread: null }];
    draw(older("builds-old", { state: "draining", chats: 0 }));
    await press("Remove runner builds-old");
    await press("Remove runner", await ask("Remove runner builds-old?"));
    const again = await ask("Discard runner builds-old's conversations?");
    expect(again).toHaveAccessibleDescription(/nothing was removed yet.*Bring back conversations/);
    expect(asked).toHaveLength(1);
    await press("Discard conversations", again);
    await waitFor(() => expect(asked).toHaveLength(2));
    expect(asked[1]).toMatchObject({ runner: "builds-old", discarding: true });
  });

  it("says that one holds work purlis can't bring back, not that it goes by itself", () => {
    draw(older("builds-old", { state: "draining", chats: 0 }, ["a stash in alpha"]));
    expect(screen.getByText("Holds work purlis can't bring back")).toBeInTheDocument();
    expect(screen.queryByText(/^Goes once/)).toBeNull();
  });

  it("offers no Remove… of one Docker does not say runs or not", () => {
    draw(older("builds-old", { state: "not_read" }));
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("says how to keep conversations where the runner holds work too", async () => {
    came = [{ state: "holds_conversations", unread: null }];
    draw(older("builds-old", { state: "draining", chats: 0 }, ["a stash in alpha"]));
    await press("Remove runner builds-old");
    await press("Remove runner", await ask("Remove runner builds-old?"));
    const again = await ask("Discard runner builds-old's conversations?");
    expect(again).toHaveAccessibleDescription(/press Resume on each of those chats/);
    expect(again).not.toHaveAccessibleDescription(/Bring back/);
  });

  it("says why its home was not read, and asks again", async () => {
    came = [{ state: "holds_conversations", unread: "no space left on device" }];
    draw(older("builds-old", { state: "draining", chats: 0 }));
    await press("Remove runner builds-old");
    await press("Remove runner", await ask("Remove runner builds-old?"));
    const again = await ask("Remove runner builds-old unread?");
    expect(again).toHaveAccessibleDescription(/couldn't read.*no space left on device/);
    await press("Cancel", again);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(asked).toHaveLength(1);
  });

  it("asks twice of one held for its conversations", async () => {
    draw(older("builds-old", { state: "held" }));
    await press("Remove runner builds-old");
    await press("Discard…", await ask("Discard runner builds-old's conversations?"));
    expect(asked).toEqual([]);
    await press("Discard conversations", await ask("Discard them for good?"));
    await waitFor(() => expect(asked).toHaveLength(1));
    expect(asked[0]).toMatchObject({ discarding: true });
  });

  it("says why one stays, until it is dismissed, and reads the list again", async () => {
    came = [{ refused: "1 chat still runs on runner builds-old, so it stays until it ends." }];
    draw(older("builds-old", { state: "draining", chats: 0 }));
    await press("Remove runner builds-old");
    await press("Remove runner", await ask("Remove runner builds-old?"));
    await screen.findByText(/1 chat still runs on runner builds-old/);
    expect(read).toBe(1);
    await userEvent.click(screen.getByRole("button", { name: /Dismiss/ }));
    expect(screen.queryByText(/was not removed/)).toBeNull();
  });
});
