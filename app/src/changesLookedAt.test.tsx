// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { act, cleanup, renderHook } from "@testing-library/react";
import { commands } from "./bindings";
import { useChangesLookedAt } from "./changesLookedAt";
import type { Place } from "./pieceViews";
import { ProjectShownProvider } from "./projectShown";

const told = vi.fn();
const activation = { hasBeenActive: true, isActive: false };
const place = (piece: string | null): Place => ({ workspace: "alpha", repo: "web", piece });

beforeEach(() => {
  told.mockClear();
  activation.hasBeenActive = true;
  Object.defineProperty(navigator, "userActivation", { configurable: true, value: activation });
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  vi.spyOn(commands, "changesLookedAt").mockImplementation((plane, what) => {
    told(plane, what);
    return Promise.resolve({ status: "ok", data: null });
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  Reflect.deleteProperty(navigator, "userActivation");
});

test("a branch's comparison is looked at once, however often it is drawn or come back to", () => {
  const { rerender } = renderHook(() => useChangesLookedAt("plane", "a tab", [place("fix")]));
  rerender();
  act(() => void window.dispatchEvent(new Event("focus")));
  expect(told.mock.calls).toEqual([["plane", "alpha/web/fix"]]);
});

test("a task's changes are its branches', and one opened from it is no second thing", () => {
  renderHook(() =>
    useChangesLookedAt("plane", "task 1", [place("fix"), place("fix"), place(null)]),
  );
  renderHook(() => useChangesLookedAt("plane", "diff of fix", [place("fix")]));
  expect(told.mock.calls.map(([, what]) => what as string)).toEqual([
    "alpha/web/fix",
    "alpha/web/",
    "alpha/web/fix",
  ]);
});

test("what a task changes after its tab was first read is no look of the person's", () => {
  let places: Place[] | undefined;
  const { rerender } = renderHook(() => useChangesLookedAt("plane", "task 1", places));
  expect(told).not.toHaveBeenCalled();
  places = [];
  rerender();
  places = [place("fix")];
  rerender();
  expect(told).not.toHaveBeenCalled();
});

test("one drawn in a window nobody is in is not looked at", () => {
  vi.mocked(document.hasFocus).mockReturnValue(false);
  renderHook(() => useChangesLookedAt("plane", "a tab", [place("fix")]));
  expect(told).not.toHaveBeenCalled();
});

test("one that purlis opened with, before the person pressed anything, is not looked at", () => {
  activation.hasBeenActive = false;
  renderHook(() => useChangesLookedAt("plane", "a tab", [place("fix")]));
  expect(told).not.toHaveBeenCalled();
});

test("one in a project kept drawn behind the one in front is looked at only as its project comes back", () => {
  let shown = false;
  const { rerender } = renderHook(() => useChangesLookedAt("plane", "a tab", [place("fix")]), {
    wrapper: ({ children }) => (
      <ProjectShownProvider value={shown}>{children}</ProjectShownProvider>
    ),
  });
  rerender();
  expect(told).not.toHaveBeenCalled();
  shown = true;
  rerender();
  expect(told).toHaveBeenCalledTimes(1);
});
