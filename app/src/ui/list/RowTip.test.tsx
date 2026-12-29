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
  vi.restoreAllMocks();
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

/** **A row's tooltip goes on a press and on a scroll** (#10927), as the window's shared one does. */
describe("a row's tooltip, after a press or a scroll (#10927)", () => {
  const Folders = () => (
    <List aria-label="Folders">
      <ListRow id="a" textValue="A folder" tip="Its branch">
        A folder
      </ListRow>
      <ListRow id="b" textValue="B folder" tip="Another branch">
        B folder
      </ListRow>
    </List>
  );
  const rowA = () => screen.getByRole("row", { name: "A folder" });
  const rest = () => {
    fireEvent.pointerEnter(rowA(), { pointerType: "mouse" });
    act(() => void vi.advanceTimersByTime(TOOLTIP_DELAY));
  };
  /** Everything drawn in one place, moved up by what the list has scrolled. */
  function drawnScrolled() {
    const at = { scrolled: 0 };
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(
      () => new DOMRect(10, 100 - at.scrolled, 200, 20),
    );
    return at;
  }

  it("goes on a press, and comes back only once the pointer rests again", () => {
    vi.useFakeTimers();
    render(<Folders />);
    rest();
    expect(screen.getByRole("tooltip")).toHaveTextContent("Its branch");
    fireEvent.pointerDown(rowA(), { pointerType: "mouse" });
    expect(screen.queryByRole("tooltip")).toBeNull();
    fireEvent.pointerUp(rowA(), { pointerType: "mouse" });
    act(() => void vi.advanceTimersByTime(TOOLTIP_DELAY * 4));
    expect(screen.queryByRole("tooltip")).toBeNull();
    fireEvent.pointerLeave(rowA(), { pointerType: "mouse" });
    rest();
    expect(screen.getByRole("tooltip")).toHaveTextContent("Its branch");
  });

  it("stays on a press on the tooltip itself", () => {
    vi.useFakeTimers();
    render(<Folders />);
    rest();
    fireEvent.pointerDown(screen.getByRole("tooltip"), { pointerType: "mouse" });
    expect(screen.getByRole("tooltip")).toHaveTextContent("Its branch");
  });

  it("goes when a scroll moves its row", () => {
    vi.useFakeTimers();
    const at = drawnScrolled();
    render(<Folders />);
    rest();
    act(() => void vi.advanceTimersByTime(100));
    expect(screen.getByRole("tooltip")).toHaveTextContent("Its branch");
    at.scrolled = 40;
    fireEvent.scroll(screen.getByRole("grid", { name: "Folders" }));
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  // React Aria scrolls the row the keyboard came to into view a frame after its tooltip is up, and
  // the scroll event comes a frame after that: the row has moved, and the person scrolled nothing.
  it("stays as the list scrolls the row an arrow reached into view, and goes on the next scroll", () => {
    vi.useFakeTimers();
    const at = drawnScrolled();
    render(<Folders />);
    const list = screen.getByRole("grid", { name: "Folders" });
    fireEvent.keyDown(document.body, { key: "Tab" });
    act(() => rowA().focus());
    fireEvent.keyDown(rowA(), { key: "ArrowDown" });
    expect(screen.getByRole("tooltip")).toHaveTextContent("Another branch");
    requestAnimationFrame(() => {
      at.scrolled = 40;
      requestAnimationFrame(() => fireEvent.scroll(list));
    });
    act(() => void vi.advanceTimersByTime(100));
    expect(at.scrolled).toBe(40);
    expect(screen.getByRole("tooltip")).toHaveTextContent("Another branch");
    at.scrolled = 80;
    fireEvent.scroll(list);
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

/**
 * **One row tip at a time** (R-339, bug 11): a tip that opens takes down any other row's, so a
 * list never shows two, whichever opened them: the pointer's tip on the row it rests on wins over
 * the tip the keyboard raised on another row, and the last row rested on is the one told of.
 */
describe("a_row_tip_follows_the_pointer_one_at_a_time", () => {
  /** Two rows with tips: to the pointer alone and under their rows (`tipToPointer`'s way), or
   *  as a row's tip is by default, on the keyboard too. */
  function TwoRows({ keyboardOn, toPointer }: { keyboardOn: "a" | null; toPointer: boolean }) {
    const a = useRowTip("Row a's tip", toPointer, undefined, toPointer);
    const b = useRowTip("Row b's tip", toPointer, undefined, toPointer);
    return (
      <>
        <div data-testid="a" {...a.hover}>
          {a.drawn(keyboardOn === "a")}
        </div>
        <div data-testid="b" {...b.hover}>
          {b.drawn(false)}
        </div>
      </>
    );
  }

  it("shows the last row's tip alone when the pointer rests on one row and then another", () => {
    vi.useFakeTimers();
    render(<TwoRows keyboardOn={null} toPointer />);
    fireEvent.pointerEnter(screen.getByTestId("a"), { pointerType: "mouse" });
    act(() => void vi.advanceTimersByTime(TOOLTIP_DELAY));
    expect(screen.getAllByRole("tooltip").map((tip) => tip.textContent)).toEqual(["Row a's tip"]);
    fireEvent.pointerLeave(screen.getByTestId("a"), { pointerType: "mouse" });
    fireEvent.pointerEnter(screen.getByTestId("b"), { pointerType: "mouse" });
    act(() => void vi.advanceTimersByTime(TOOLTIP_DELAY));
    expect(screen.getAllByRole("tooltip").map((tip) => tip.textContent)).toEqual(["Row b's tip"]);
  });

  it("takes down the tip the keyboard raised on one row when the pointer rests on another", () => {
    vi.useFakeTimers();
    render(<TwoRows keyboardOn="a" toPointer={false} />);
    expect(screen.getAllByRole("tooltip").map((tip) => tip.textContent)).toEqual(["Row a's tip"]);
    fireEvent.pointerEnter(screen.getByTestId("b"), { pointerType: "mouse" });
    act(() => void vi.advanceTimersByTime(TOOLTIP_DELAY));
    expect(screen.getAllByRole("tooltip").map((tip) => tip.textContent)).toEqual(["Row b's tip"]);
  });
});
