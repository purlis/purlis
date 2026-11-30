// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { List, ListRow } from "./List";
import { RowLabel } from "./Row";

/** Waits for the frame the list reads its top on. */
const aFrame = () =>
  act(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));

describe("a list drawn in part tells only of its own groups (R-452)", () => {
  afterEach(cleanup);

  it("never takes an element round the list that carries data-group for a group of its own", async () => {
    const told = vi.fn();
    render(
      // A resizable panels' group, as `react-resizable-panels` marks its own.
      <div data-group="panes">
        <List aria-label="Folders" drawnInPart onGroupAtTop={told}>
          {Array.from({ length: 300 }, (_, at) => (
            <ListRow key={at} id={`row-${at}`} textValue={`row ${at}`}>
              <RowLabel>{`row ${at}`}</RowLabel>
            </ListRow>
          ))}
        </List>
      </div>,
    );
    await aFrame();
    fireEvent.scroll(screen.getByRole("grid", { name: "Folders" }));
    await aFrame();
    expect(told.mock.calls.flat()).not.toContain("panes");
  });
});
