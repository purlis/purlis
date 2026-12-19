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
  dispatch: { brief: BRIEF, pool: "docker-local", starting: null },
};

function card(asks: Shown[] = [POOL_MOVE]) {
  return render(inbox(asks));
}

/** The Asks list holding `asks`. */
function inbox(asks: Shown[]) {
  return (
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
    />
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

/**
 * **After Approve, its card shows the start until the runner answers** (#9606): each step in
 * plain words, then what it started, or why it stopped waiting. It never says the dispatch
 * "waits no more" while its start runs.
 */
describe("a pool dispatch's start, in its card (#9606)", () => {
  it("says each step of its start after Approve, then what it started", async () => {
    let answer: (said: string) => void = () => {};
    const approved = new Promise<string>((resolve) => (answer = resolve));
    const calls: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "approve_runner_dispatch_keeping") return approved;
      if (cmd === "start_chat_step") return { name: "code_send", sent: null };
      return null;
    });
    const user = userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
    card([{ ...POOL_MOVE, dispatch: { brief: BRIEF, pool: "docker-local", starting: null } }]);

    read();
    await user.click(screen.getByRole("button", { name: "Approve" }));

    expect(await screen.findByText("Sending the code to docker-local…")).toBeInTheDocument();
    const start = (calls.find((one) => one.cmd === "approve_runner_dispatch_keeping")?.args ??
      {}) as { start?: unknown };
    expect(typeof start.start).toBe("string");
    expect(calls.find((one) => one.cmd === "start_chat_step")?.args).toEqual({
      start: start.start,
    });
    await act(async () => answer("Started chat 12."));
    expect(await screen.findByText(/Started chat 12\./)).toBeInTheDocument();
  });

  it("says why its start stopped waiting, with what to do", async () => {
    const why =
      "Not started: its code is 3,100 MiB, over pool docker-local's limit of 2,048 MiB. Raise the limit to 3,200 MiB in the pool's settings, then dispatch it again.";
    mockIPC((cmd) => (cmd === "approve_runner_dispatch_keeping" ? why : null));
    const user = userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
    card([{ ...POOL_MOVE, dispatch: { brief: BRIEF, pool: "docker-local", starting: null } }]);

    read();
    await user.click(screen.getByRole("button", { name: "Approve" }));

    expect(await screen.findByText(/Raise the limit to 3,200 MiB/)).toHaveTextContent(why);
    expect(screen.queryByText(/waits no more/)).toBeNull();
  });

  it("shows a start under way with nothing to press, whichever window approved it", async () => {
    mockIPC((cmd) => (cmd === "start_chat_step" ? { name: "first_link", sent: null } : null));
    card([
      {
        ...POOL_MOVE,
        options: [],
        dispatch: { brief: BRIEF, pool: "docker-local", starting: "01STARTING" },
      },
    ]);

    expect(await screen.findByText("Linking to docker-local…")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Approve" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Refuse" })).toBeNull();
  });
});

describe("a pool dispatch's start, as it goes (#9928)", () => {
  it("shows the code sent as a bar, with its rate, the time it needs and when it gives up", async () => {
    mockIPC((cmd) =>
      cmd === "start_chat_step"
        ? {
            name: "code_send",
            sent: {
              mib: 120,
              of_mib: 412,
              of_kib: 421_888,
              all: false,
              kib_per_second: 2048,
              needs_secs: 146,
            },
            gives_up_secs: 540,
          }
        : null,
    );
    card([
      {
        ...POOL_MOVE,
        options: [],
        dispatch: { brief: BRIEF, pool: "docker-local", starting: "01STARTING" },
      },
    ]);

    const bar = await screen.findByRole("progressbar", { name: "Code sent" });
    expect(bar).toHaveAttribute("aria-valuenow", "120");
    expect(bar).toHaveAttribute("aria-valuemax", "412");
    // The MiB are the bar's to say, once; the line beside it says the pace.
    const pace = screen.getByText(/^at 2\.0 MiB\/s, about 2 min 26 s to go/);
    expect(pace).not.toHaveTextContent(/of 412 MiB/);
    expect(screen.getByText(/gives up in 9 min/)).toBeInTheDocument();
  });

  it("shows no bar for a step that sends nothing", async () => {
    mockIPC((cmd) =>
      cmd === "start_chat_step" ? { name: "hold_project", sent: null, gives_up_secs: null } : null,
    );
    card([
      {
        ...POOL_MOVE,
        options: [],
        dispatch: { brief: BRIEF, pool: "docker-local", starting: "01STARTING" },
      },
    ]);

    expect(await screen.findByText("Holding the project…")).toBeInTheDocument();
    expect(screen.queryByRole("progressbar")).toBeNull();
  });
});

describe("a pool dispatch's card, as the review asked (#9922, #9606)", () => {
  it("lists what it would start, never cut: who it runs as, where, and its profile", () => {
    mockIPC(() => null);
    card([
      {
        ...POOL_MOVE,
        dispatch: {
          brief: BRIEF,
          pool: "docker-local",
          starting: null,
          facts: {
            persona: "steward",
            name: "n".repeat(120),
            works: "smart-ide",
            runs_on: "Pool docker-local, as the chat asks",
            profile: "work",
            long: true,
            handoff: false,
          },
        },
      },
    ]);

    const facts = screen.getByRole("group", { name: "What it would start" });
    expect(facts).toHaveTextContent("Runs assteward");
    expect(facts).toHaveTextContent("Works insmart-ide");
    expect(facts).toHaveTextContent("Runs onPool docker-local, as the chat asks");
    expect(facts).toHaveTextContent("Profilework");
    expect(facts).toHaveTextContent("Runslong-running");
    expect(facts).toHaveTextContent(
      "the chat that asked can send it more instructions, read what it says, and get its report",
    );
    expect(facts).not.toHaveTextContent("hands the chat's work off");
  });

  it("says a hand-off hands the chat's work off, with nothing to report back", () => {
    mockIPC(() => null);
    card([
      {
        ...POOL_MOVE,
        dispatch: {
          brief: BRIEF,
          pool: "docker-local",
          starting: null,
          facts: {
            persona: "steward",
            name: "",
            works: "workspace runners",
            runs_on: "Pool docker-local, as the chat asks",
            profile: null,
            long: false,
            handoff: true,
          },
        },
      },
    ]);

    const facts = screen.getByRole("group", { name: "What it would start" });
    expect(facts).toHaveTextContent("It hands the chat's work off.");
    expect(facts).not.toHaveTextContent("get its report");
    expect(facts).not.toHaveTextContent("Task");
    expect(facts).toHaveTextContent("Profilenone this machine offers");
  });

  it("still says what it started once its card has left the list", async () => {
    let answer: (said: string) => void = () => {};
    const approved = new Promise<string>((resolve) => (answer = resolve));
    mockIPC((cmd) => (cmd === "approve_runner_dispatch_keeping" ? approved : null));
    const user = userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
    const { rerender } = card();

    read();
    await user.click(screen.getByRole("button", { name: "Approve" }));
    rerender(inbox([]));
    await act(async () => answer("Started chat 12."));

    expect(await screen.findByText(/Started chat 12\./)).toBeInTheDocument();
  });

  it("still says why it didn't start once its card has left the list", async () => {
    let answer: (said: string) => void = () => {};
    const approved = new Promise<string>((resolve) => (answer = resolve));
    mockIPC((cmd) => (cmd === "approve_runner_dispatch_keeping" ? approved : null));
    const user = userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
    const { rerender } = card();

    read();
    await user.click(screen.getByRole("button", { name: "Approve" }));
    rerender(inbox([]));
    await act(async () =>
      answer(
        "Not started: pool docker-local refused the sign-in. Sign in again in Settings › Pools.",
      ),
    );

    expect(await screen.findByText(/Sign in again in Settings › Pools\./)).toBeInTheDocument();
  });
});
