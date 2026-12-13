// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { QueuedMergesUnread, QueuedUnread } from "./bindings";
import { QUEUED_MERGES_UNREAD, QueuedMergeUnreadNotice } from "./QueuedMergeUnreadNotice";

/**
 * **A queued request the forge no longer says of is never refused in silence** (#9491): the window
 * names it, and Stop waiting lets it go.
 */

const PLANE = "/planes/one";
const ONE: QueuedUnread = { host: "github.com", repo: "o/r", number: 12 };

afterEach(() => {
  cleanup();
  clearMocks();
});

const told = (unread: QueuedUnread[], plane = PLANE) =>
  act(async () => {
    await emit(QUEUED_MERGES_UNREAD, { plane, unread } satisfies QueuedMergesUnread);
  });

const notice = () =>
  document.querySelector(`[data-cause="queued-merge-unread:${PLANE}:github.com/o/r#12"]`);

describe("a queued request the forge no longer says of", () => {
  it("is named from what the core holds", async () => {
    mockIPC((cmd) => (cmd === "queued_merges_unread" ? [ONE] : null), { shouldMockEvents: true });
    render(<QueuedMergeUnreadNotice plane={PLANE} />);

    await waitFor(() => expect(notice()).not.toBeNull());
    expect(notice()).toHaveTextContent("request 12 of o/r is still in its merge queue");
  });

  it("is let go with Stop waiting, and goes once the core says so", async () => {
    const asked: [string, unknown][] = [];
    mockIPC(
      (cmd, args) => {
        asked.push([cmd, args]);
        return cmd === "queued_merges_unread" ? [] : null;
      },
      { shouldMockEvents: true },
    );
    render(<QueuedMergeUnreadNotice plane={PLANE} />);
    await told([ONE], "/planes/another");
    expect(notice()).toBeNull();
    await told([ONE]);
    await waitFor(() => expect(notice()).not.toBeNull());

    await userEvent.click(screen.getByRole("button", { name: "Stop waiting" }));
    await waitFor(() =>
      expect(asked).toContainEqual([
        "stop_waiting_for_queued_merge",
        { plane: PLANE, host: "github.com", repo: "o/r", number: 12 },
      ]),
    );
    await told([]);
    await waitFor(() => expect(notice()).toBeNull());
  });

  // #9548: a chat refused for the request is told to ask the person for Stop waiting, and the core
  // says the list again as it refuses, so a Notice put away comes back with it.
  it("put away comes back when the core says it again", async () => {
    mockIPC((cmd) => (cmd === "queued_merges_unread" ? [] : null), { shouldMockEvents: true });
    render(<QueuedMergeUnreadNotice plane={PLANE} />);
    await told([ONE]);
    await waitFor(() => expect(notice()).not.toBeNull());

    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(notice()).toBeNull());

    await told([ONE]);
    await waitFor(() => expect(notice()).not.toBeNull());
  });
});
