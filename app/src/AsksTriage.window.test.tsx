// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { Inbox, MOVED_JUST_NOW } from "./Inbox";
import type { Elsewhere } from "./InboxElsewhere";
import { SETTLE_MS } from "./TaskBlocksNotice";
import { forgetInbox } from "./inboxRules";
import { forgetProjectViews } from "./projectViews";
import { forgetAsksScope, pickAsksScope } from "./asksScope";
import { chatGroup, chatGroupOrNone } from "./test-inbox";
import { beginTriage, endTriage, landOnFirst, triaging } from "./asksTriage";
import type { Shown } from "./bindings";
import { onAMac } from "./mac";
import type { Snoozing } from "./AsksSnooze";

/**
 * **Keyboard triage** (ADR 0121 decision 9, #6016), against Asks drawn on its own: begun as ⌘⇧I
 * begins it (`beginTriage` from where the keyboard was, then the first ask's lead), the keyboard
 * goes from ask to ask as each is answered, has keys for later, go to chat, snooze and stop, and
 * goes back where it was once Asks is empty or the person leaves. The settle guard still decides
 * every press, and a grant never takes the keyboard as it lands.
 */

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "performance"] });
});

afterEach(() => {
  cleanup();
  clearMocks();
  forgetInbox();
  forgetProjectViews();
  forgetAsksScope(PLANE);
  endTriage();
  forgetAsksScope(PLANE);
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** The person reads what is drawn for longer than an Allow waits. */
const read = () => act(() => vi.advanceTimersByTime(SETTLE_MS + 1));

const PLANE = "/home/dev/plane";

const permission = (session: number, ask: string, says: string): Shown => ({
  session,
  ask,
  says,
  options: [
    { id: "allow", label: "Allow", allows: true },
    { id: "deny", label: "Deny", allows: false },
  ],
  source: "permission",
  chain: [`steward ${session}`],
  answer: { via: "hook" },
});

/** A chat waiting on the person's reply: answered behind its Answer. */
const question = (session: number): Shown => ({
  session,
  ask: `reply:${session}`,
  says: "Which branch?",
  options: [],
  source: "question",
  chain: [`steward ${session}`],
  answer: { via: "in-its-pane" },
});

function core() {
  const calls: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: args as Record<string, unknown> });
    return null;
  });
  return calls;
}

const answered = (calls: { cmd: string }[]) => calls.filter(({ cmd }) => cmd === "answer_ask");

type Drawn = {
  /** Where the keyboard was before ⌘⇧I: a chat's terminal, as far as Asks knows. */
  before: HTMLElement;
  onGo: ReturnType<typeof vi.fn>;
  onLeave: ReturnType<typeof vi.fn>;
  onStop: ReturnType<typeof vi.fn>;
  snooze: ReturnType<typeof vi.fn>;
  again: (asks: readonly Shown[]) => void;
};

/** Draws Asks beside where the keyboard was, and begins triage as ⌘⇧I does. `more` is what the
 *  window hands Asks beside: the chat in focus, the workspace in front, what waits elsewhere. */
function triage(asks: readonly Shown[], more: Partial<Parameters<typeof Inbox>[0]> = {}): Drawn {
  const onGo = vi.fn();
  const onLeave = vi.fn();
  const onStop = vi.fn();
  const snooze = vi.fn(async () => undefined);
  const snoozing = { snooze, wake: vi.fn(), snoozed: [] } as unknown as Snoozing;
  const props = { plane: PLANE, onGo, onLeave, onStop, snoozing, ...more };
  const drawn = render(
    <>
      <textarea aria-label="Chat steward 1" />
      <Inbox part="asks" {...props} asks={asks} />
    </>,
  );
  const before = screen.getByRole("textbox", { name: "Chat steward 1" });
  act(() => before.focus());
  read();
  act(() => {
    beginTriage(document.activeElement);
    landOnFirst(document.querySelector(".inbox-list") as HTMLElement);
  });
  return {
    before,
    onGo,
    onLeave,
    onStop,
    snooze,
    again: (next) =>
      drawn.rerender(
        <>
          <textarea aria-label="Chat steward 1" />
          <Inbox part="asks" {...props} asks={next} />
        </>,
      ),
  };
}

/** A triage key, as this keyboard types it: ⌘⌥ and the letter on a Mac, Alt+Shift elsewhere,
 *  read by its place. */
const key = (letter: "L" | "G" | "S" | "X") =>
  userEvent.keyboard(
    onAMac()
      ? `{Meta>}{Alt>}[Key${letter}]{/Alt}{/Meta}`
      : `{Alt>}{Shift>}[Key${letter}]{/Shift}{/Alt}`,
  );

const focused = () => document.activeElement as HTMLElement;

describe("⌘⇧I lands on the first ask (#6016)", () => {
  it("lands on the first ask's Answer where it is answered behind one", () => {
    core();
    triage([question(3), permission(4, "01J0B", "Run cargo build")]);
    expect(focused()).toHaveAccessibleName("Answer steward 3");
  });

  it("lands on a decision's answer that grants nothing, never its Allow (#2980)", () => {
    core();
    triage([permission(3, "01J0A", "Run cargo test")]);
    expect(focused()).toHaveAccessibleName("Deny");
    expect(chatGroup("steward 3").contains(focused())).toBe(true);
  });
});

describe("answering moves the keyboard to the next ask (#6016)", () => {
  it("goes on to the next ask's lead once the one answered is gone", async () => {
    const calls = core();
    const first = permission(3, "01J0A", "Run cargo test");
    const second = permission(4, "01J0B", "Run cargo build");
    const { again } = triage([first, second]);
    await userEvent.keyboard("{Enter}");
    expect(answered(calls)).toHaveLength(1);
    again([second]);
    expect(chatGroup("steward 4").contains(focused())).toBe(true);
    expect(focused()).toHaveAccessibleName("Deny");
  });

  it("comes round to the first ask once the last is answered", async () => {
    const calls = core();
    const first = permission(3, "01J0A", "Run cargo test");
    const last = permission(4, "01J0B", "Run cargo build");
    const { again } = triage([first, last]);
    await key("L");
    expect(chatGroup("steward 4").contains(focused())).toBe(true);
    await userEvent.keyboard("{Enter}");
    expect(answered(calls)).toHaveLength(1);
    again([first]);
    await waitFor(() => expect(chatGroup("steward 3").contains(focused())).toBe(true));
    expect(focused()).toHaveAccessibleName("Deny");
  });

  it("refuses an Allow pressed just after the keyboard moved onto its row, as a click is", async () => {
    const calls = core();
    const first = permission(3, "01J0A", "Run cargo test");
    const second = permission(4, "01J0B", "Run cargo build");
    const { again } = triage([first, second]);
    await userEvent.keyboard("{Enter}");
    again([second]);
    // One → to the Allow beside the Deny the keyboard landed on, at once.
    const allow = within(chatGroup("steward 4")).getByRole("button", { name: "Allow" });
    act(() => allow.focus());
    await userEvent.keyboard("{Enter}");
    expect(within(chatGroup("steward 4")).getByRole("status")).toHaveTextContent(MOVED_JUST_NOW);
    expect(answered(calls)).toHaveLength(1);
  });

  it("goes back where the keyboard was before ⌘⇧I once Asks is empty", async () => {
    core();
    const only = permission(3, "01J0A", "Run cargo test");
    const { again, before, onLeave } = triage([only]);
    await userEvent.keyboard("{Enter}");
    again([]);
    expect(focused()).toBe(before);
    expect(onLeave).not.toHaveBeenCalled();
    expect(triaging()).toBe(false);
  });

  it("never goes on into another project's asks, which its own Asks answers (ADR 0121, amended 2026-11-12)", async () => {
    core();
    const elsewhere: Elsewhere = {
      asking: [],
      quiet: [],
      onPress: vi.fn(),
      waitingHere: [{ plane: "/home/dev/ops", project: "ops", count: 2 }],
    };
    const only = permission(3, "01J0A", "Run cargo test");
    const { again, before } = triage([only], { elsewhere });
    await userEvent.keyboard("{Enter}");
    again([]);
    expect(focused()).toBe(before);
    expect(screen.queryByRole("button", { name: /^Go to project/ })).toBeNull();
  });
});

/** Chat 3 has focus and dispatched 4; chat 5 is 3's sibling. All three work in alpha. */
const PARENT: Record<number, number> = { 3: 1, 4: 3, 5: 1 };
const IN_VIEW = {
  chat: { session: 3, name: "steward 3", tasks: 1 },
  askedBy: (session: number) => PARENT[session],
  here: "alpha",
  workspaceOf: () => "alpha",
};

describe("triage walks the scope in view (ADR 0121, amended 2026-11-12, decision 8)", () => {
  const sibling = permission(5, "01J0E", "Run npm ci");
  const mine = permission(3, "01J0A", "Run cargo test");
  const task = permission(4, "01J0B", "Run cargo build");

  it("lands on the first of Chat's asks, and puts off round Chat's alone", async () => {
    core();
    triage([sibling, mine, task], IN_VIEW);
    const first = focused();
    expect(first).toHaveAccessibleName("Deny");
    expect(chatGroupOrNone("steward 5")).toBeNull();
    await key("L");
    expect(focused()).not.toBe(first);
    expect(chatGroupOrNone("steward 5")?.contains(focused()) ?? false).toBe(false);
    await key("L");
    expect(focused()).toBe(first);
  });

  it("goes on past the last of Chat's asks to the first once it is answered", async () => {
    const calls = core();
    const { again } = triage([sibling, mine, task], IN_VIEW);
    const firstChat = chatGroup("steward 3").contains(focused()) ? "steward 3" : "steward 4";
    await key("L");
    const last = firstChat === "steward 3" ? task : mine;
    await userEvent.keyboard("{Enter}");
    expect(answered(calls)).toHaveLength(1);
    again([sibling, ...[mine, task].filter((one) => one !== last)]);
    await waitFor(() => expect(chatGroup(firstChat).contains(focused())).toBe(true));
    expect(focused()).toHaveAccessibleName("Deny");
  });

  it("goes back where the keyboard was once Chat is answered, never on into Workspace's", async () => {
    core();
    const { again, before } = triage([sibling, mine], IN_VIEW);
    expect(chatGroup("steward 3").contains(focused())).toBe(true);
    await userEvent.keyboard("{Enter}");
    again([sibling]);
    expect(focused()).toBe(before);
    expect(triaging()).toBe(false);
  });

  it("walks Workspace's asks where Chat has none and Workspace is picked", async () => {
    core();
    pickAsksScope(PLANE, "workspace");
    triage([sibling, permission(6, "01J0F", "Run ls")], {
      ...IN_VIEW,
      workspaceOf: (session) => (session === 6 ? "beta" : "alpha"),
    });
    expect(chatGroup("steward 5").contains(focused())).toBe(true);
    expect(chatGroupOrNone("steward 6")).toBeNull();
    await key("L");
    expect(chatGroup("steward 5").contains(focused())).toBe(true);
  });
});

describe("triage's keys (#6016)", () => {
  it("puts an ask off for later: the next ask's lead, and round again past the last", async () => {
    const calls = core();
    triage([question(3), permission(4, "01J0B", "Run cargo build")]);
    await key("L");
    expect(chatGroup("steward 4").contains(focused())).toBe(true);
    await key("L");
    expect(focused()).toHaveAccessibleName("Answer steward 3");
    expect(answered(calls)).toHaveLength(0);
  });

  it("goes to the ask's chat, and triage ends there", async () => {
    core();
    const { onGo } = triage([permission(3, "01J0A", "Run cargo test")]);
    await key("G");
    expect(onGo).toHaveBeenCalledWith(3);
    expect(triaging()).toBe(false);
  });

  it("snoozes the ask's chat", async () => {
    core();
    const { snooze } = triage([permission(3, "01J0A", "Run cargo test")]);
    await key("S");
    expect(snooze).toHaveBeenCalledTimes(1);
  });

  it("stops the ask's chat", async () => {
    core();
    const { onStop } = triage([permission(3, "01J0A", "Run cargo test")]);
    await key("X");
    expect(onStop).toHaveBeenCalledWith(3);
  });

  it("does nothing on a letter alone (I-11)", async () => {
    const calls = core();
    const { onGo, onStop, snooze } = triage([permission(3, "01J0A", "Run cargo test")]);
    const on = focused();
    await userEvent.keyboard("lgsx");
    expect(focused()).toBe(on);
    expect(onGo).not.toHaveBeenCalled();
    expect(onStop).not.toHaveBeenCalled();
    expect(snooze).not.toHaveBeenCalled();
    expect(answered(calls)).toHaveLength(0);
  });

  it("goes back where the keyboard was before ⌘⇧I on Escape", async () => {
    core();
    const { before, onLeave } = triage([permission(3, "01J0A", "Run cargo test")]);
    await userEvent.keyboard("{Escape}");
    expect(focused()).toBe(before);
    expect(onLeave).not.toHaveBeenCalled();
  });
});

/** A merge chat `session`'s hook held (R-114): a hold, high-risk, of the Merge class (Q239). */
const hold = (session: number): Shown => ({
  session,
  ask: `merge:${session}:o/r#12@0123456789abcdef0123456789abcdef01234567`,
  says: "Merge request 12 of o/r at 0123456789ab? There is no undo.",
  options: [
    { id: "merge", label: "Merge", allows: true },
    { id: "dont-merge", label: "Don't merge", allows: false },
  ],
  source: "merge-hold",
  chain: [`steward ${session}`],
  answer: {
    via: "merge-hold",
    repo: "o/r",
    number: 12,
    head: "0123456789abcdef0123456789abcdef01234567",
    facts: {
      title: "Add the parser",
      author: "octo",
      base: "main",
      checks: "PASSED",
      by_required: false,
      required_unread: false,
      required_refused: null,
      unconfirmed: [],
      app_unchecked: false,
      waiting: [],
      failed: [],
      unknown: [],
      other_red: [],
      changed: null,
      question: 1,
      read_at: 1_763_000_000,
      ruleset: "none",
      ruleset_why: null,
      lock_changed: false,
      lock_late: false,
      unaccepted: false,
      key_only: false,
      reason: null,
      owner: null,
      pushes_unread: null,
      vouch: null,
      look: "not-viewed",
      approved_by: null,
      since_viewed: null,
      pushed_here: true,
      digest: "d-passed",
    },
    queues: false,
    performing: null,
  },
  risk: {
    class: "merge",
    why: "Merges request 12 of o/r at 0123456 into main, with no undo",
    confirm: "Merge request 12 of o/r at 0123456 into main?",
  },
});

describe("a hold in triage (T1-39, R-144)", () => {
  const merged = (calls: { cmd: string }[]) =>
    calls.filter(({ cmd }) => cmd === "merge_held_request" || cmd === "dont_merge_held_request");

  it("keyboard triage skips holds", async () => {
    // The hold stands first, yet ⌘⇧I lands past it, later never comes round to it, and Enter
    // answers the ask the keyboard is on, never the hold.
    const calls = core();
    triage([hold(3), permission(4, "01J0B", "Run cargo build")]);
    expect(chatGroup("steward 4").contains(focused())).toBe(true);
    expect(focused()).toHaveAccessibleName("Deny");

    await key("L");
    expect(chatGroup("steward 4").contains(focused())).toBe(true);
    expect(chatGroup("steward 3").contains(focused())).toBe(false);

    await userEvent.keyboard("{Enter}");
    expect(answered(calls)).toHaveLength(1);
    expect(calls.find(({ cmd }) => cmd === "answer_ask")?.args).toMatchObject({ option: "deny" });
    expect(merged(calls)).toEqual([]);
  });

  it("lands nowhere where Asks holds only holds, and its keys answer none", async () => {
    const calls = core();
    const { before } = triage([hold(3), hold(5)]);
    expect(focused()).toBe(before);
    for (const letter of ["L", "G", "S", "X"] as const) await key(letter);
    await userEvent.keyboard("{Enter}");
    expect(merged(calls)).toEqual([]);
    expect(chatGroup("steward 3").contains(focused())).toBe(false);
    expect(chatGroup("steward 5").contains(focused())).toBe(false);
  });
});

/** A sandbox refusal of `target`: identical in several chats, it is one row of Asks (#6009). */
const host = (session: number, target = "api.example.com"): Shown => ({
  session,
  ask: `block:${session}:connect:host:${target}`,
  says: `The sandbox refused ${target}`,
  options: [
    { id: "you", label: "Allow for me on this machine", allows: true },
    { id: "chat", label: "Allow only for this chat", allows: true },
    { id: "keep", label: "Keep blocked", allows: false },
  ],
  source: "sandbox-host",
  chain: [`steward ${session}`],
  answer: {
    via: "sandbox-block",
    shown: { operation: "connect", kind: "host", what: "host", target },
  },
});

describe("identical requests are one stop (#6009, #6016)", () => {
  const sameRow = () => screen.getByRole("row", { name: "2 chats want to reach api.example.com" });

  it("lands on the group's Answer each, never its Allow for all", () => {
    core();
    triage([host(3), host(4), permission(5, "01J0C", "Run cargo build")]);
    expect(sameRow().contains(focused())).toBe(true);
    expect(focused()).toHaveAccessibleName("Answer each: steward 3, steward 4");
    expect(within(sameRow()).getByRole("button", { name: "Allow for all" })).toBeTruthy();
  });

  it("puts the whole group off for later in one step", async () => {
    core();
    triage([host(3), host(4), permission(5, "01J0C", "Run cargo build")]);
    await key("L");
    expect(chatGroup("steward 5").contains(focused())).toBe(true);
    expect(focused()).toHaveAccessibleName("Deny");
  });

  it("walks each chat inside a group opened with Answer each", async () => {
    core();
    triage([host(3), host(4)]);
    await userEvent.keyboard("{Enter}");
    expect(focused()).toHaveAttribute("aria-expanded", "true");
    const group = chatGroup("steward 3, steward 4");
    const rows = within(group)
      .getAllByRole("row")
      .filter((row) => row.classList.contains("inbox-ask"));
    expect(rows).toHaveLength(3);
    await key("L");
    expect(focused()).toHaveAccessibleName("Keep blocked");
    expect(rows[1].contains(focused())).toBe(true);
    await key("L");
    expect(focused()).toHaveAccessibleName("Keep blocked");
    expect(rows[2].contains(focused())).toBe(true);
  });
});
