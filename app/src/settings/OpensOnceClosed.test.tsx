// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { OpensOnceClosed } from "./OpensOnceClosed";

/**
 * **That Settings waits is announced** (#10262): a reader such as VoiceOver on WebKit often says
 * nothing of a live region that arrives with its text already in it, so the window keeps the
 * region, empty, while nothing waits, and the line arrives in it.
 */

afterEach(cleanup);

describe("the line that Settings waits for what is open", () => {
  it("arrives in the status region the window kept, empty, while nothing waited", () => {
    const { rerender } = render(<OpensOnceClosed waiting={false} />);
    const region = screen.getByRole("status");
    expect(region).toBeEmptyDOMElement();

    rerender(<OpensOnceClosed waiting />);

    expect(screen.getByRole("status")).toBe(region);
    expect(region).toHaveTextContent("Settings opens once this closes.");
  });
});
