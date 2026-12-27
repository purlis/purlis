// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { memo } from "react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { catalogued, renameId, type Offer } from "./actions";
import { CatalogueProvider, useCatalogueMenu, useCatalogueStore } from "./catalogueHere";
import { useRowMenu } from "./ui/list/List";

/**
 * **A row reads one fact of the catalogue, and its open menu reads it all** (#5615): the rows are
 * held (`memo`), as the Chats list's are, so what draws one here is the store alone.
 */

const drawn: number[] = [];

const Row = memo(function Row({ session }: { session: number }) {
  drawn.push(session);
  const { handlers, menu } = useRowMenu(useCatalogueMenu({ on: "chat", session }, ignored));
  return (
    <div data-testid={`row-${session}`} {...handlers}>
      chat {session}
      {menu}
    </div>
  );
});
const ignored = () => undefined;

function List({ offers }: { offers: readonly Offer[] }) {
  const store = useCatalogueStore(catalogued(offers));
  return (
    <CatalogueProvider value={store}>
      <Row session={1} />
      <Row session={2} />
    </CatalogueProvider>
  );
}

/** Rename… of chat `session`, which can run, or cannot for `reason`. */
const rename = (session: number, reason = ""): Offer => ({
  id: renameId(session),
  title: `Rename chat ${session}…`,
  name: `chat ${session}`,
  available: reason === "",
  reason,
  does: { verb: "nothing" },
});

beforeEach(() => {
  drawn.length = 0;
});
afterEach(cleanup);

describe("the catalogue, for the rows of a list", () => {
  it("draws no row for a catalogue made anew that leaves each with a menu", () => {
    const { rerender } = render(<List offers={[rename(1), rename(2)]} />);
    drawn.length = 0;

    rerender(<List offers={[rename(1), rename(2), rename(3)]} />);

    expect(drawn).toEqual([]);
  });

  it("draws the one row whose menu came, which then opens", async () => {
    const { rerender } = render(<List offers={[rename(1)]} />);
    drawn.length = 0;

    rerender(<List offers={[rename(1), rename(2)]} />);

    expect(drawn).toEqual([2]);
    fireEvent.contextMenu(screen.getByTestId("row-2"));
    expect(await screen.findByRole("menuitem", { name: /Rename/ })).toBeTruthy();
  });

  it("says in an open menu what the catalogue says now, and draws no row for it", async () => {
    const { rerender } = render(<List offers={[rename(1), rename(2)]} />);
    fireEvent.contextMenu(screen.getByTestId("row-1"));
    const row = () => screen.getByRole("menuitem", { name: /Rename/ });
    await screen.findByRole("menuitem", { name: /Rename/ });
    expect(row().getAttribute("aria-disabled")).not.toBe("true");
    drawn.length = 0;

    rerender(<List offers={[rename(1, "It is closing."), rename(2)]} />);

    expect(row().getAttribute("aria-disabled")).toBe("true");
    expect(drawn).toEqual([]);
  });
});
