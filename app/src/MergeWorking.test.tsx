// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { Inbox } from "./Inbox";
import { MergeHoldNotice } from "./MergeHoldNotice";
import { SETTLE_MS } from "./noticeSettle";
import type { Shown } from "./bindings";

/**
 * **A held merge's buttons show at once that a press was taken** (#10789): the one pressed is
 * busy and keeps the focus until the core answers, and pressing it again sends nothing. What each
 * press does is `MergeHoldNotice.tsx`'s own, and its tests'.
 */

afterEach(() => {
  cleanup();
  clearMocks();
});

const PLANE = "/home/dev/plane";
const HEAD = "0123456789abcdef0123456789abcdef01234567";

const HOLD: Shown = {
  session: 3,
  ask: `merge:3:o/r#12@${HEAD}`,
  says: "Merge request 12 of o/r at 0123456789ab? There is no undo.",
  options: [
    { id: "merge", label: "Merge", allows: true },
    { id: "dont-merge", label: "Don't merge", allows: false },
  ],
  source: "merge-hold",
  chain: ["steward 3"],
  answer: {
    via: "merge-hold",
    repo: "o/r",
    number: 12,
    head: HEAD,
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
      look: "viewed",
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
  since: 1_000,
};

/** A core whose `slow` command answers only when it is refused. */
function slowCore(slow: string) {
  let calls = 0;
  let refuse: (why: string) => void = () => undefined;
  mockIPC((cmd) => {
    if (cmd !== slow) return null;
    calls += 1;
    return new Promise((_done, fail) => {
      refuse = fail;
    });
  });
  return { calls: () => calls, refuse: (why: string) => refuse(why) };
}

const notice = () => screen.getByRole("status", { name: "Merge held" });
const busyButtons = () =>
  within(notice())
    .getAllByRole("button")
    .filter((one) => one.getAttribute("aria-busy") === "true");

describe("a held merge's buttons while a press runs (#10789)", () => {
  it.each([
    ["Merge", "reread_held_merge"],
    ["Don't merge", "dont_merge_held_request"],
    ["View changes", "view_held_merge"],
  ])("%s alone is busy, keeps the focus, and is sent once", async (name, cmd) => {
    const user = userEvent.setup();
    const core = slowCore(cmd);
    render(<MergeHoldNotice plane={PLANE} session={3} asks={[HOLD]} />);
    const pressed = within(notice()).getByRole("button", { name });
    await user.click(pressed);
    await waitFor(() => expect(core.calls()).toBe(1));
    expect(busyButtons()).toEqual([pressed]);
    expect(pressed).toHaveFocus();
    await user.click(pressed);
    await user.keyboard("{Enter}");
    expect(core.calls()).toBe(1);
  });

  it("a refused press says why and is no longer busy", async () => {
    const user = userEvent.setup();
    const core = slowCore("reread_held_merge");
    render(<MergeHoldNotice plane={PLANE} session={3} asks={[HOLD]} />);
    await user.click(within(notice()).getByRole("button", { name: "Merge" }));
    await waitFor(() => expect(core.calls()).toBe(1));
    expect(busyButtons()).toHaveLength(1);
    act(() => core.refuse("the forge did not answer"));
    await waitFor(() => expect(notice()).toHaveTextContent("the forge did not answer"));
    expect(busyButtons()).toEqual([]);
  });
});

describe("a held merge's press on a slow forge (#10801)", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it.each([
    [
      "Merge",
      "reread_held_merge",
      "Still reading the request from the forge, for 12 s. It gives up after about 30 s.",
    ],
    ["Don't merge", "dont_merge_held_request", "Working for 12 s."],
  ])("%s, past the time of the first read", async (name, cmd, said) => {
    const core = slowCore(cmd);
    render(<MergeHoldNotice plane={PLANE} session={3} asks={[HOLD]} />);
    vi.useFakeTimers();
    fireEvent.click(within(notice()).getByRole("button", { name }));
    act(() => {
      vi.advanceTimersByTime(9_000);
    });
    expect(core.calls()).toBe(1);
    expect(notice()).toHaveTextContent("Working for 9 s.");

    act(() => {
      vi.advanceTimersByTime(3_000);
    });
    expect(notice()).toHaveTextContent(said);
  });
});

/** The hold of a request that joins a merge queue, as the core says it: its press reads Enqueue. */
const QUEUED: Shown = {
  ...HOLD,
  answer: { ...HOLD.answer, queues: true } as Shown["answer"],
  options: [
    { id: "merge", label: "Enqueue", allows: true },
    { id: "dont-merge", label: "Don't merge", allows: false },
  ],
};

/** The same under other words: what the press does is the core's `queues`, never its label. */
const RELABELLED: Shown = {
  ...QUEUED,
  options: QUEUED.options.map((one) => (one.allows ? { ...one, label: "Queue it" } : one)),
};

/** A core that reads the request again when told to, and never answers the merge. */
function phasedCore(ask: Shown) {
  let read: () => void = () => undefined;
  const path = ask.answer;
  if (path.via !== "merge-hold") throw new Error("not a held merge");
  mockIPC((cmd) => {
    if (cmd === "reread_held_merge")
      return new Promise((done) => {
        read = () => done({ head: path.head, facts: path.facts });
      });
    if (cmd === "merge_held_request") return new Promise(() => undefined);
    return null;
  });
  return { read: () => read() };
}

const settled = () => new Promise((done) => setTimeout(done, SETTLE_MS + 50));
const working = () =>
  screen.getAllByRole("button").filter((one) => one.getAttribute("aria-busy") === "true");

describe("the words of a held merge's press follow what is under way (#10789)", () => {
  it.each([
    ["on the chat's pane", HOLD, "Merge", "Merging on the forge…"],
    ["on the chat's pane", QUEUED, "Enqueue", "Enqueueing on the forge…"],
    ["on its row in Asks", HOLD, "Merge", "Merging on the forge…"],
    ["on its row in Asks", QUEUED, "Enqueue", "Enqueueing on the forge…"],
    ["on the chat's pane, whatever its label", RELABELLED, "Queue it", "Enqueueing on the forge…"],
  ])(
    "%s, %#: Checking with the forge… while it is read again, then the act",
    async (where, ask, label, doing) => {
      const user = userEvent.setup();
      const core = phasedCore(ask);
      if (where === "on its row in Asks") {
        render(
          <Inbox plane={PLANE} asks={[ask]} onGo={() => undefined} onLeave={() => undefined} />,
        );
        await user.click(screen.getByRole("button", { name: /^Answer/ }));
      } else render(<MergeHoldNotice plane={PLANE} session={3} asks={[ask]} />);
      await screen.findByRole("button", { name: label });
      await settled();
      await user.click(screen.getByRole("button", { name: label }));
      await waitFor(() => expect(working()).toHaveLength(1));
      await waitFor(() => expect(working()[0]).toHaveTextContent(/^Checking with the forge…$/));

      act(() => core.read());
      await screen.findByRole("button", { name: "Cancel" });
      expect(working()).toEqual([]);
      await settled();
      const sure = screen.getAllByRole("button", { name: label }).at(-1) as HTMLElement;
      await user.click(sure);
      await waitFor(() => expect(working()).toEqual([sure]));
      await waitFor(() => expect(sure).toHaveTextContent(new RegExp(`^${doing}$`)));
      expect(screen.getByRole("button", { name: "Cancel" })).toHaveAttribute(
        "aria-disabled",
        "true",
      );
    },
  );
});
