// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { WindowNote } from "./WindowNote";

/**
 * **The line at the window's foot is announced** (#10262): a reader such as VoiceOver on WebKit
 * often says nothing of a live region that arrives with its text already in it, so the region is
 * in the document, empty, before the line arrives in it.
 */

afterEach(cleanup);

describe("a line about what is open over the window", () => {
  it("arrives in a status region that was already there, empty", () => {
    const { rerender } = render(<WindowNote />);
    const region = screen.getByRole("status");
    expect(region).toBeEmptyDOMElement();

    rerender(<WindowNote>Settings opens once this closes.</WindowNote>);

    expect(screen.getByRole("status")).toBe(region);
    expect(region).toHaveTextContent("Settings opens once this closes.");
  });

  it("leaves the region there, empty, once it is no longer said", () => {
    const { rerender } = render(<WindowNote>Settings opens once this closes.</WindowNote>);
    const region = screen.getByRole("status");

    rerender(<WindowNote>{false}</WindowNote>);

    expect(screen.getByRole("status")).toBe(region);
    expect(region).toBeEmptyDOMElement();
  });
});
