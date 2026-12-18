// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { Inbox } from "./Inbox";
import { forgetInbox } from "./inboxRules";
import { forgetProjectViews } from "./projectViews";
import type { Shown } from "./bindings";
import { SETTLE_MS } from "./TaskBlocksNotice";

/**
 * **A pool dispatch is answered in its card** (#9922): its brief is in the card, folded, and
 * Approve, its keeps and Refuse are pressed there. Nothing opens a page of its own.
 */

// The clock alone is the test's: an Approve waits for its row to settle (`SETTLE_MS`).
beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "performance"] });
  vi.setSystemTime(new Date("2026-12-19T12:00:00Z"));
});

/** The person reads what is drawn for longer than an Approve waits. */
const read = () => act(() => vi.advanceTimersByTime(SETTLE_MS + 1));

afterEach(() => {
  cleanup();
  clearMocks();
  forgetInbox();
  forgetProjectViews();
  vi.useRealTimers();
});

const PLANE = "/home/dev/plane";
const BRIEF = "Probe the runner end to end.\nThen report what each step took.";

const POOL_MOVE: Shown = {
  session: 8,
  ask: "runner-dispatch:3",
  says: "Asks to start the task 'Remote probe 4' as steward on pool docker-local (works in smart-ide): Probe the runner end to end. Then…",
  options: [
    { id: "approve", label: "Approve", allows: true },
    { id: "approve-chat", label: "Approve, and let this chat use pool docker-local", allows: true },
    {
      id: "approve-persona",
      label: "Approve, and let steward in smart-ide use pool docker-local",
      allows: true,
    },
    { id: "refuse", label: "Refuse", allows: false },
  ],
  source: "pool-move",
  chain: ["steward 8"],
  answer: { via: "runner-dispatch", id: 3 },
  since: Math.floor(Date.parse("2026-12-19T11:59:00Z") / 1000),
  dispatch: { brief: BRIEF },
};

function card(asks: Shown[] = [POOL_MOVE]) {
  return render(
    <Inbox
      part="asks"
      plane={PLANE}
      asks={asks}
      here="smart-ide"
      workspaceOf={() => "smart-ide"}
      workspaceNamed={(key) => key}
      chat={{ session: 8, name: "steward 8", tasks: 1 }}
      askedBy={() => undefined}
      oneWorkspace
      onGo={() => {}}
      onLeave={() => {}}
    />,
  );
}

describe("a pool dispatch's card (#9922)", () => {
  it("holds its brief folded, and shows it whole when opened", async () => {
    mockIPC(() => null);
    const user = userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
    card();

    const fold = screen.getByRole("button", { name: "Brief" });
    expect(fold).toHaveAttribute("aria-expanded", "false");
    await user.click(fold);

    expect(fold).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText(/Then report what each step took\./)).toBeVisible();
  });

  it("is approved there with the keep pressed, and opens no page of its own", async () => {
    const calls: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "approve_runner_dispatch_keeping") return "Started chat 12.";
      return null;
    });
    const opened = vi.fn();
    window.addEventListener("purlis-open-runner-dispatch", opened);
    const user = userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
    card();
    expect(screen.queryByRole("button", { name: "Open" })).toBeNull();

    read();
    await user.click(
      screen.getByRole("button", { name: "Approve, and let this chat use pool docker-local" }),
    );

    await waitFor(() =>
      expect(calls.find((one) => one.cmd === "approve_runner_dispatch_keeping")?.args).toEqual(
        expect.objectContaining({ plane: PLANE, id: 3, keep: "chat" }),
      ),
    );
    window.removeEventListener("purlis-open-runner-dispatch", opened);
    expect(opened).not.toHaveBeenCalled();
  });

  it("is refused there", async () => {
    const calls: string[] = [];
    mockIPC((cmd) => {
      calls.push(cmd);
      return null;
    });
    const user = userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
    card();

    read();
    await user.click(screen.getByRole("button", { name: "Refuse" }));

    await waitFor(() => expect(calls).toContain("refuse_runner_dispatch"));
  });
});
