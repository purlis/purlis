// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { MergeHoldNotice } from "./MergeHoldNotice";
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
      read_at: 1_763_000_000,
      ruleset: "none",
      ruleset_why: null,
      lock_changed: false,
      unaccepted: false,
      look: "viewed",
      approved_by: null,
      since_viewed: null,
      pushed_here: true,
      digest: "d-passed",
    },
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
