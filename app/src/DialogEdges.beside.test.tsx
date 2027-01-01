// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { DialogEdges } from "./DialogEdges";

/**
 * **What is typed in one dialog stays when another fails as it closes** (#11035): each has its
 * place in the list, and what one throws as it goes ends there.
 */

beforeEach(() => {
  // React says each caught error on the console, by design.
  vi.spyOn(console, "error").mockImplementation(() => undefined);
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const thrown = vi.fn();

/** A part that throws as it goes. */
function FailsClosing({ name }: { name: string }) {
  useEffect(
    () => () => {
      thrown(name);
      throw new Error(`${name} broke as it closed`);
    },
    [name],
  );
  return <p>{name}</p>;
}

const typed = () => screen.getByRole<HTMLInputElement>("textbox", { name: "Draft" });
const Draft = () => <input aria-label="Draft" />;

afterEach(() => thrown.mockClear());

it("keeps a text typed beside the one that failed, wherever that one stood", async () => {
  const drawn = (up: boolean) => (
    <DialogEdges>
      {up && <FailsClosing name="before" />}
      <Draft />
      {up && (
        <>
          <FailsClosing name="in a group" />
        </>
      )}
      {up && <FailsClosing name="after" />}
    </DialogEdges>
  );
  const { rerender } = render(drawn(true));
  await userEvent.type(typed(), "half a form");
  rerender(drawn(false));

  expect(thrown.mock.calls.flat().sort()).toEqual(["after", "before", "in a group"]);
  expect(typed()).toHaveValue("half a form");
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("keeps it when another part takes the place of the one that failed", async () => {
  const drawn = (which: string) => (
    <DialogEdges>
      {which === "first" ? <FailsClosing key="first" name="first" /> : <p key="second">second</p>}
      <Draft />
    </DialogEdges>
  );
  const { rerender } = render(drawn("first"));
  await userEvent.type(typed(), "half a form");
  rerender(drawn("second"));

  expect(thrown).toHaveBeenCalledWith("first");
  expect(typed()).toHaveValue("half a form");
  expect(screen.getByText("second")).toBeInTheDocument();
  expect(screen.queryByRole("dialog")).toBeNull();
});
