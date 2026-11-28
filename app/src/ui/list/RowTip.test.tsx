// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TOOLTIP_DELAY } from "../tooltip/Tooltip";
import userEvent from "@testing-library/user-event";
import { useRowTip } from "./RowTip";
import { List, ListRow } from "./List";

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

/** **A row's tip to the pointer alone** (`tipToPointer`, D13.5): the keyboard never brings it,
 *  so the row's first Esc is the list's (it chooses none) and never the tooltip's. */
describe("a list row's tip to the pointer alone", () => {
  it("shows on the keyboard without it, and not with it", async () => {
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
    expect(screen.queryByRole("tooltip")).toBeNull();
  });
});
