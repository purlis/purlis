// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import type { ReactNode } from "react";
import { List, ListRow, listScroller, type ListProps } from "./List";
import { ListFoldSection } from "./Fold";
import { RowLabel } from "./Row";

/**
 * **↑ and ↓ from a stuck group line go to the row before and after it** (#8117, R-392). A group's
 * line stuck at the top of its scroller stands over the rows scrolling up under it, so its top
 * is below the next row's. React Aria reads that as a list laid out bottom to top and sends ↑ to
 * the row after the line, and ↓ to the row before it (`ListKeyboardDelegate.isReversed`). Its
 * own moves stay its own: what it passes over, and what it chooses as it moves.
 */

const row = (name: string, disabled = false) => (
  <ListRow key={name} id={name} textValue={name} isDisabled={disabled}>
    <RowLabel>{name}</RowLabel>
  </ListRow>
);

function Groups({
  disabledAbove = false,
  ...list
}: { disabledAbove?: boolean } & Omit<ListProps<object>, "children" | "aria-label">) {
  const held: ReactNode = row("clone failed", disabledAbove);
  return (
    <div {...listScroller()}>
      <List aria-label="Folders" {...list}>
        <ListFoldSection id="needs" title="Needs you" count={1}>
          {held}
        </ListFoldSection>
        <ListFoldSection id="working" title="Working" count={2}>
          {row("first working")}
          {row("second working")}
        </ListFoldSection>
      </List>
    </div>
  );
}

/** Each row's top in flow, the list scrolled into Working: its first row half under the top. */
const IN_FLOW: Record<string, number> = {
  "Needs you": -90,
  "clone failed": -60,
  Working: -30,
  "first working": -6,
  "second working": 18,
};

/** **Drawn with Working's line stuck**: while it sticks (`position: sticky`, which the list
 *  family's CSS gives it in a scroller), it stands at 0, over the first working row's top. */
function drawnStuck(line: HTMLElement) {
  line.style.position = "sticky";
  return vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
    this: HTMLElement,
  ) {
    const text = this.getAttribute("role") === "row" ? (this.textContent ?? "") : "";
    const name = Object.keys(IN_FLOW).find((one) => text.startsWith(one));
    const stuck = this === line && getComputedStyle(this).position === "sticky";
    const top = stuck ? 0 : name === undefined ? 0 : IN_FLOW[name];
    return {
      top,
      bottom: top + 24,
      left: 0,
      right: 200,
      x: 0,
      y: top,
      width: 200,
      height: 24,
      toJSON: () => ({}),
    } as DOMRect;
  });
}

/** The keyboard brought to Working's line by ↓, with the line then drawn stuck. */
async function onTheStuckLine(props: Parameters<typeof Groups>[0] = {}) {
  render(<Groups {...props} />);
  const list = screen.getByRole("grid", { name: "Folders" });
  const user = userEvent.setup();
  await user.tab();
  const line = within(list).getByRole("row", { name: "Working, 2" });
  // The keyboard's moves keep their modality: after the Tab, put on the line itself.
  act(() => line.focus());
  await waitFor(() => expect(document.activeElement).toBe(line));
  drawnStuck(line);
  return { list, user, line };
}

const focusedRow = () => document.activeElement?.textContent;

describe("a stuck group line (R-392)", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("sends ↑ to the row before it, not the row under it", async () => {
    const { user } = await onTheStuckLine();
    await user.keyboard("{ArrowUp}");
    await waitFor(() => expect(focusedRow()).toBe("clone failed"));
  });

  it("sends ↓ to the row after it, not the row before it", async () => {
    const { user } = await onTheStuckLine();
    await user.keyboard("{ArrowDown}");
    await waitFor(() => expect(focusedRow()).toBe("first working"));
  });

  it("passes over a row that cannot be reached, as React Aria does", async () => {
    const { user } = await onTheStuckLine({ disabledAbove: true });
    await user.keyboard("{ArrowUp}");
    await waitFor(() => expect(focusedRow()).toBe("Needs you1"));
  });

  it("chooses the row it moves to, in a list whose keys choose as they move", async () => {
    const { list, user } = await onTheStuckLine({
      selectionMode: "single",
      selectionBehavior: "replace",
    });
    await user.keyboard("{ArrowUp}");
    await waitFor(() =>
      expect(within(list).getByRole("row", { name: "clone failed" })).toHaveAttribute(
        "aria-selected",
        "true",
      ),
    );
  });

  it("leaves the line standing as it was drawn, stuck, once the key is heard", async () => {
    const { user, line } = await onTheStuckLine();
    await user.keyboard("{ArrowUp}");
    await waitFor(() => expect(focusedRow()).toBe("clone failed"));
    await waitFor(() => expect(line.style.position).toBe("sticky"));
  });
});
