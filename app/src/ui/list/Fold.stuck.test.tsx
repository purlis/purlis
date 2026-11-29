// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { List, ListRow, listScroller } from "./List";
import { ListFoldSection } from "./Fold";
import { RowLabel } from "./Row";

/**
 * **↑ and ↓ from a stuck group line go to the row before and after it** (#8117, R-392). A group's
 * line stuck at the top of its scroller stands over the rows scrolling up under it, so its top
 * is below the next row's. React Aria reads that as a list laid out bottom to top and sends ↑ to
 * the row after the line, and ↓ to the row before it (`ListKeyboardDelegate.isReversed`).
 */

const row = (name: string) => (
  <ListRow key={name} id={name} textValue={name}>
    <RowLabel>{name}</RowLabel>
  </ListRow>
);

function Groups() {
  return (
    <div {...listScroller()}>
      <List aria-label="Folders">
        <ListFoldSection id="needs" title="Needs you" count={1}>
          {row("clone failed")}
        </ListFoldSection>
        <ListFoldSection id="working" title="Working" count={2}>
          {row("first working")}
          {row("second working")}
        </ListFoldSection>
      </List>
    </div>
  );
}

/** Each row's top as the browser draws it with Working's line stuck over its first row. */
const TOPS: Record<string, number> = {
  "Needs you, 1": -60,
  "clone failed": -30,
  "Working, 2": 0,
  "first working": -10,
  "second working": 24,
};

function drawnStuck() {
  return vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
    this: HTMLElement,
  ) {
    const name = this.getAttribute("role") === "row" ? (this.textContent ?? "") : "";
    const key = Object.keys(TOPS).find((one) => name.startsWith(one.replace(/, \d+$/, "")));
    const top = key === undefined ? 0 : TOPS[key];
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

describe("a stuck group line (R-392)", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("sends ↑ to the row before it, not the row under it", async () => {
    render(<Groups />);
    const list = screen.getByRole("grid", { name: "Folders" });
    const user = userEvent.setup();
    await user.tab();
    await user.keyboard("{ArrowDown}{ArrowDown}");
    const line = within(list).getByRole("row", { name: "Working, 2" });
    await waitFor(() => expect(document.activeElement?.textContent).toBe(line.textContent));
    drawnStuck();
    await user.keyboard("{ArrowUp}");
    await waitFor(() => expect(document.activeElement?.textContent).toBe("clone failed"));
  });

  it("sends ↓ to the row after it, not the row before it", async () => {
    render(<Groups />);
    const list = screen.getByRole("grid", { name: "Folders" });
    const user = userEvent.setup();
    await user.tab();
    await user.keyboard("{ArrowDown}{ArrowDown}");
    const line = within(list).getByRole("row", { name: "Working, 2" });
    await waitFor(() => expect(document.activeElement?.textContent).toBe(line.textContent));
    drawnStuck();
    await user.keyboard("{ArrowDown}");
    await waitFor(() => expect(document.activeElement?.textContent).toBe("first working"));
  });
});
