// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { nowStore } from "./nowStore";

afterEach(() => void vi.unstubAllGlobals());

describe("a store told at once (#11108)", () => {
  it("tells the readers after one that throws, and reports the throw", () => {
    const reported: (() => void)[] = [];
    vi.stubGlobal("queueMicrotask", (run: () => void) => void reported.push(run));
    const store = nowStore(0);
    const heard: number[] = [];
    store.subscribe(() => {
      throw new Error("a reader broke");
    });
    store.subscribe(() => void heard.push(store.held()));

    store.change((was) => was + 1);

    expect(heard).toEqual([1]);
    expect(reported).toHaveLength(1);
    expect(reported[0]).toThrow("a reader broke");
  });

  it("tells nobody where the change left it as it was", () => {
    const store = nowStore(0);
    const reader = vi.fn();
    store.subscribe(reader);
    store.change((was) => was);
    expect(reader).not.toHaveBeenCalled();
  });
});
