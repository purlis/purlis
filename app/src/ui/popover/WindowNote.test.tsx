// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import { WindowNote } from "./WindowNote";

/**
 * **The line at the window's foot is announced** (#10262): a reader such as VoiceOver on WebKit
 * often says nothing of a live region that arrives with its text already in it, so the region is
 * put in the document empty, and the line arrives in it afterwards.
 */

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("a line about what is open over the window", () => {
  it("arrives in a status region that was already there, empty", () => {
    render(<WindowNote>Settings opens once this closes.</WindowNote>);

    const region = screen.getByRole("status");
    expect(region).toBeEmptyDOMElement();

    act(() => vi.runAllTimers());

    expect(screen.getByRole("status")).toBe(region);
    expect(region).toHaveTextContent("Settings opens once this closes.");
  });

  it("is said again in the same region when it changes", () => {
    const { rerender } = render(<WindowNote>One.</WindowNote>);
    act(() => vi.runAllTimers());
    const region = screen.getByRole("status");

    rerender(<WindowNote>Two.</WindowNote>);

    expect(screen.getByRole("status")).toBe(region);
    expect(region).toHaveTextContent("Two.");
  });
});
