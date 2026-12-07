// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { waitFor } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { REPOS_MODEL_CHANGED } from "./bindings";
import { PLANE, aModel, anEvent } from "./ReposView.fixtures";
import { followModel, type Following } from "./reposViewFollow";

/**
 * **The one loop that follows the model** (#9134): the Repos view and the Explorer's set-aside
 * lines both follow `repos_model` through it, so the ask, the event order and the close are
 * one copy.
 */

afterEach(() => clearMocks());

describe("followModel", () => {
  it("asks once, keeps each event in order, and lets the view go once it is stopped", async () => {
    const sent: string[] = [];
    mockIPC(
      (cmd) => {
        sent.push(cmd);
        return cmd === "repos_model" ? aModel([], 3) : undefined;
      },
      { shouldMockEvents: true },
    );
    const seen: Following[] = [];
    const stop = followModel(PLANE, (following) => seen.push(following));

    await waitFor(() => expect(seen.at(-1)?.model?.generation).toBe(3));
    await emit(REPOS_MODEL_CHANGED, anEvent(4, aModel([], 4), {}));
    await waitFor(() => expect(seen.at(-1)?.model?.generation).toBe(4));
    expect(sent.filter((cmd) => cmd === "repos_model")).toHaveLength(1);

    stop();
    await waitFor(() => expect(sent).toContain("repos_view_closed"));
    // Nothing is told once it is stopped.
    const told = seen.length;
    await emit(REPOS_MODEL_CHANGED, anEvent(5, aModel([], 5), {}));
    expect(seen).toHaveLength(told);
  });
});
