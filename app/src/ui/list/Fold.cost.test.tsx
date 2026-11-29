// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { countReactsCommits, renderedBy } from "../../reactCommits.testkit";
import { List, ListRow, listScroller } from "./List";
import { ListFoldSection, ListRun } from "./Fold";
import { RowLabel } from "./Row";

/**
 * **What the sticky group line costs the window** (#8117, R-001, ADR 0086 2026-11-27's W1 and
 * W2): `ListFoldSection`'s and `ListRun`'s draws, and the scroll listeners the list adds, for a
 * list of 168 rows drawn whole and one of 300 drawn in part, as the window draws them. Exact
 * counts, recorded here for K0. Drawn whole, the line sticks by CSS alone: a scroll draws nothing
 * and is heard by no listener. Drawn in part, the list hears its own scroll once, to tell its
 * caller which group is open, and a scroll that keeps the same group open draws no group.
 */

countReactsCommits();

/** Working's three sub-groups, and the other groups, as the Repos view holds 168 folders. */
const SHAPE = { needs: 3, working: 12, "pull-request": 71, idle: 24, finished: 46, dormant: 12 };

type Row = { id: string; state: keyof typeof SHAPE };

/** `count` rows in the 168's proportions, the shape repeated past 168. */
function rowsOf(count: number): Row[] {
  const one = Object.entries(SHAPE).flatMap(([state, many]) =>
    Array.from({ length: many }, () => state as keyof typeof SHAPE),
  );
  return Array.from({ length: count }, (_, at) => ({ id: `row-${at}`, state: one[at % 168] }));
}

const row = (one: Row) => (
  <ListRow key={one.id} id={one.id} textValue={one.id}>
    <RowLabel>{one.id}</RowLabel>
  </ListRow>
);

function Folders({
  count,
  inPart,
  telling = inPart,
}: {
  count: number;
  inPart: boolean;
  /** Whether the list is asked which group is open at its top. */
  telling?: boolean;
}) {
  const rows = rowsOf(count);
  const of = (...states: Row["state"][]) => rows.filter((one) => states.includes(one.state));
  return (
    <div {...listScroller()} data-testid="scroller">
      <List
        aria-label="Folders"
        drawnInPart={inPart}
        onGroupAtTop={telling ? () => {} : undefined}
      >
        <ListFoldSection id="needs" title="Needs you" count={of("needs").length}>
          {of("needs").map(row)}
        </ListFoldSection>
        <ListFoldSection
          id="working"
          title="Working"
          count={of("working", "pull-request", "idle").length}
        >
          {(["working", "pull-request", "idle"] as const).map((sub) => (
            <ListRun
              key={sub}
              id={`sub-${sub}`}
              items={of(sub)}
              says={(many) => `${many} ${sub}`}
              defaultFolded={false}
            >
              {row}
            </ListRun>
          ))}
        </ListFoldSection>
        <ListFoldSection id="finished" title="Finished" count={of("finished").length}>
          {of("finished").map(row)}
        </ListFoldSection>
        <ListFoldSection id="dormant" title="Dormant" count={of("dormant").length}>
          {of("dormant").map(row)}
        </ListFoldSection>
      </List>
    </div>
  );
}

/** The scroll listeners added to any element or the document, while `then` runs. */
function scrollListenersAdded(then: () => void): number {
  const added = vi.spyOn(EventTarget.prototype, "addEventListener");
  try {
    then();
    return added.mock.calls.filter(([type]) => type === "scroll").length;
  } finally {
    added.mockRestore();
  }
}

const drawn = () => ({
  sections: renderedBy.get("ListFoldSection") ?? 0,
  runs: renderedBy.get("ListRun") ?? 0,
});

describe("the sticky group line's cost (R-001)", () => {
  beforeEach(() => renderedBy.clear());
  afterEach(cleanup);

  it("drawn whole at 168 rows: four groups and three runs drawn once, and no scroll listener", () => {
    // React's and React Aria's own, which any list adds: 2.
    const listeners = scrollListenersAdded(() => {
      render(<Folders count={168} inPart={false} />);
    });
    expect(drawn()).toEqual({ sections: 4, runs: 3 });
    expect(listeners).toBe(2);
    cleanup();
    // Asked which group is open, a list drawn whole adds none: its line sticks by CSS.
    expect(
      scrollListenersAdded(() => {
        render(<Folders count={168} inPart={false} telling />);
      }),
    ).toBe(listeners);
  });

  it("drawn whole at 168 rows, a scroll draws no group and no run", () => {
    render(<Folders count={168} inPart={false} />);
    renderedBy.clear();
    act(() => {
      fireEvent.scroll(screen.getByTestId("scroller"), { target: { scrollTop: 400 } });
    });
    expect(drawn()).toEqual({ sections: 0, runs: 0 });
  });

  it("drawn in part at 300 rows: each group and run drawn once, and one scroll listener", () => {
    // React's, React Aria's and its virtualizer's own, with nothing asked: 6.
    const own = scrollListenersAdded(() => {
      render(<Folders count={300} inPart telling={false} />);
    });
    expect(own).toBe(6);
    cleanup();
    renderedBy.clear();
    const listeners = scrollListenersAdded(() => {
      render(<Folders count={300} inPart />);
    });
    expect(drawn()).toEqual({ sections: 4, runs: 3 });
    expect(listeners - own).toBe(1);
  });

  it("drawn in part at 300 rows, a scroll that keeps the same group open draws no group", () => {
    render(<Folders count={300} inPart />);
    renderedBy.clear();
    act(() => {
      fireEvent.scroll(screen.getByRole("grid", { name: "Folders" }), {
        target: { scrollTop: 0 },
      });
    });
    expect(drawn()).toEqual({ sections: 0, runs: 0 });
  });
});
