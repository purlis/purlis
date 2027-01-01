// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { ASKS_CHANGED } from "./permissionAsks";
import { useSkillDrafts } from "./skillDraftAsks";

const PLANE = "/home/dev/plane";

afterEach(() => clearMocks());

describe("the draft skills a view reads", () => {
  it("are read again as the asks move, drawing the view only for a draft that moved (#11108)", async () => {
    let drafts: { id: string }[] = [];
    let reads = 0;
    mockIPC(
      (cmd) => {
        if (cmd !== "skill_drafts") return null;
        reads += 1;
        return structuredClone(drafts);
      },
      { shouldMockEvents: true },
    );
    let drawn = 0;
    const { result } = renderHook(() => {
      drawn += 1;
      return useSkillDrafts(PLANE, 0);
    });
    await waitFor(() => expect(reads).toBe(1));
    await act(async () => {
      await new Promise((done) => setTimeout(done, 20));
    });
    const asksMove = async () => {
      await act(async () => {
        await emit(ASKS_CHANGED, { plane: PLANE, asks: [] });
        await new Promise((done) => setTimeout(done, 20));
      });
    };

    const before = drawn;
    await asksMove();
    expect(reads).toBe(2);
    expect(drawn).toBe(before);

    drafts = [{ id: "d1" }];
    await asksMove();
    expect(reads).toBe(3);
    expect(result.current).toEqual([{ id: "d1" }]);
  });
});
