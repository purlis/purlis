// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { useFocusKept } from "./focusKept";

afterEach(cleanup);

/** Notices as `Notice` draws them: a box with the line, and under it what the line opened. */
function Notices({ shown, folded = [] }: { shown: string[]; folded?: string[] }) {
  const kept = useFocusKept();
  const box = (name: string) => (
    <div key={name} data-scope="notice" data-part="root">
      <div data-cause={name}>{name}</div>
      <div>
        <button type="button">{`Answer ${name}`}</button>
      </div>
    </div>
  );
  return (
    <div ref={kept}>
      <p>Somewhere blank</p>
      {shown.map(box)}
      {folded.length > 0 && <div hidden>{folded.map(box)}</div>}
      <p tabIndex={-1} data-focus-fallback="">
        Standing
      </p>
    </div>
  );
}

const answer = (name: string) => screen.getByRole("button", { name: `Answer ${name}` });

describe("the keyboard when a Notice goes", () => {
  it("goes on from a button under the line", async () => {
    const view = render(<Notices shown={["a", "b"]} />);
    answer("a").focus();
    view.rerender(<Notices shown={["b"]} />);
    await waitFor(() => expect(answer("b")).toHaveFocus());
  });

  it("passes over a Notice that is folded away", async () => {
    const view = render(<Notices shown={["a"]} folded={["b"]} />);
    answer("a").focus();
    view.rerender(<Notices shown={[]} folded={["b"]} />);
    await waitFor(() => expect(screen.getByText("Standing")).toHaveFocus());
  });

  it("is not pulled back after a press on a blank place", async () => {
    const view = render(<Notices shown={["a", "b"]} />);
    await userEvent.click(answer("a"));
    await userEvent.click(screen.getByText("Somewhere blank"));
    view.rerender(<Notices shown={["b"]} />);
    await new Promise((done) => setTimeout(done, 0));
    expect(document.body).toHaveFocus();
  });
});
