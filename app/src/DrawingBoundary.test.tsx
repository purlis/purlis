// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect } from "react";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type WindowErrorSeen } from "./bindings";
import { DrawingBoundary, DrawingBroke, WindowBoundary } from "./DrawingBoundary";

/**
 * **What stands where a part of the window broke** (#10944). The panes and the split are held
 * against the whole window in `PaneDrawingError.window.test.tsx`; here, the last boundary, and
 * what a boundary does as what it draws changes.
 */

let handed: WindowErrorSeen[];

beforeEach(() => {
  handed = [];
  vi.spyOn(commands, "reportWindowError").mockImplementation((error) => {
    handed.push(error);
    return Promise.resolve({ status: "ok", data: null });
  });
  // React says each caught error on the console, by design.
  vi.spyOn(console, "error").mockImplementation(() => undefined);
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

let breaks: string | undefined;

/** A part of the window outside every pane, such as the strip. */
function Strip() {
  useEffect(() => {
    if (breaks !== undefined) throw new RangeError(breaks);
  });
  return <p>the strip</p>;
}

describe("an error outside every pane and split (#10944)", () => {
  it("leaves the window saying so, and Show it again draws the window afresh", async () => {
    breaks = "the strip broke";
    render(
      <WindowBoundary>
        <Strip />
      </WindowBoundary>,
    );

    expect(screen.getByRole("status")).toHaveTextContent("This window hit an error");
    expect(handed).toHaveLength(1);
    expect(handed[0]).toMatchObject({ name: "RangeError", message: "the strip broke" });

    breaks = undefined;
    await userEvent.click(screen.getByRole("button", { name: "Show it again" }));

    await waitFor(() => expect(screen.getByText("the strip")).toBeInTheDocument());
    expect(screen.queryByText("This window hit an error")).toBeNull();
  });
});

describe("a boundary that is given something else to draw", () => {
  const drawn = (of: string) => (
    <DrawingBoundary of={of} instead={(again) => <DrawingBroke what="pane" onAgain={again} />}>
      {of === "chat 2" ? <Broken /> : <p>{of}</p>}
    </DrawingBoundary>
  );
  function Broken(): never {
    throw new Error("chat 2 cannot be drawn");
  }

  it("draws that, with no press", () => {
    const { rerender } = render(drawn("chat 2"));
    expect(screen.getByText("This pane hit an error")).toBeInTheDocument();

    rerender(drawn("chat 3"));

    expect(screen.getByText("chat 3")).toBeInTheDocument();
    expect(screen.queryByText("This pane hit an error")).toBeNull();
  });

  it("catches the error of what it is given next", () => {
    const { rerender } = render(drawn("chat 1"));

    rerender(drawn("chat 2"));

    expect(screen.getByText("This pane hit an error")).toBeInTheDocument();
  });
});
