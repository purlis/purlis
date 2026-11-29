// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TOOLTIP_DELAY } from "../tooltip/Tooltip";
import { userEvent } from "@testing-library/user-event";
import { List, ListRow } from "./List";
import { useRowTip } from "./RowTip";

/** **A row's tooltip when the pointer leaves the window** with no leave on the row (#3095). */

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function Row() {
  const { hover, drawn } = useRowTip("What the row does");
  return (
    <div data-testid="row" {...hover}>
      {drawn(false)}
    </div>
  );
}

describe("a row's tooltip, the pointer gone from the window (#3095)", () => {
  it("goes", async () => {
    vi.useFakeTimers();
    render(<Row />);
    fireEvent.pointerEnter(screen.getByTestId("row"), { pointerType: "mouse" });
    act(() => void vi.advanceTimersByTime(TOOLTIP_DELAY));
    expect(screen.queryByRole("tooltip")).not.toBeNull();
    await act(async () => void fireEvent.pointerOut(document, { relatedTarget: null }));
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("never comes, when the pointer left before its delay ran out", async () => {
    vi.useFakeTimers();
    render(<Row />);
    fireEvent.pointerEnter(screen.getByTestId("row"), { pointerType: "mouse" });
    await act(async () => void fireEvent.pointerOut(document, { relatedTarget: null }));
    act(() => void vi.advanceTimersByTime(TOOLTIP_DELAY));
    expect(screen.queryByRole("tooltip")).toBeNull();
  });
});

/**
 * **A list's row tip to the pointer alone, and the row the list is at** (R-447, D13.5): both are
 * `ListRow`'s own props. `tipToPointer` keeps the keyboard from raising the row's tip, so the
 * row's first Esc is never spent on a hint; `current` says the row is the one the view is at.
 */
describe("tip_to_pointer_and_current_are_list_row_api", () => {
  it("raises a row's tip on the keyboard without tipToPointer, and none with it", async () => {
    const user = userEvent.setup();
    const { unmount } = render(
      <List aria-label="Folders">
        <ListRow id="a" textValue="A folder" tip="Its branch">
          A folder
        </ListRow>
      </List>,
    );
    await user.tab();
    expect(screen.queryByRole("tooltip")).not.toBeNull();
    unmount();
    render(
      <List aria-label="Folders">
        <ListRow id="a" textValue="A folder" tip="Its branch" tipToPointer>
          A folder
        </ListRow>
      </List>,
    );
    await user.tab();
    expect(screen.getByRole("row", { name: "A folder" })).toHaveFocus();
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("still raises a tipToPointer row's tip under the pointer", async () => {
    vi.useFakeTimers();
    render(
      <List aria-label="Folders">
        <ListRow id="a" textValue="A folder" tip="Its branch" tipToPointer>
          A folder
        </ListRow>
      </List>,
    );
    fireEvent.pointerEnter(screen.getByRole("row", { name: "A folder" }), {
      pointerType: "mouse",
    });
    act(() => void vi.advanceTimersByTime(TOOLTIP_DELAY));
    expect(screen.getByRole("tooltip")).toHaveTextContent("Its branch");
  });

  it("sets aria-current on the current row and on no other", () => {
    render(
      <List aria-label="Folders">
        {[1, 2, 3, 4, 5, 6].map((n) => (
          <ListRow key={n} id={`row-${n}`} textValue={`Row ${n}`} current={n === 5}>
            {`Row ${n}`}
          </ListRow>
        ))}
      </List>,
    );
    const rows = screen.getAllByRole("row");
    expect(rows.map((row) => row.getAttribute("aria-current"))).toEqual([
      null,
      null,
      null,
      null,
      "true",
      null,
    ]);
  });
});
