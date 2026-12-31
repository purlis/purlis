// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { afterEach, expect, it } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { Dialog } from "./Dialog";

/**
 * **A dialog that takes another's place gives the keyboard back to where the person was** (#11035):
 * what had it as the second opened is a button of the first, which has gone.
 */

afterEach(cleanup);

/** A window with a button that raises `questions` one after another. */
function Asking({ questions }: { questions: readonly string[] }) {
  const [left, setLeft] = useState<readonly string[]>([]);
  const next = () => setLeft((now) => now.slice(1));
  return (
    <>
      <button onClick={() => setLeft(questions)}>Open them</button>
      {left[0] !== undefined && (
        <Dialog
          key={left[0]}
          title={left[0]}
          initialFocus="cancel"
          onClose={next}
          main={{ children: "Yes", onPress: next }}
        />
      )}
    </>
  );
}

it.each([["Yes"], ["Cancel"]])(
  "goes back to what opened the first, after three answered with %s",
  async (answer) => {
    render(<Asking questions={["One?", "Two?", "Three?"]} />);
    const opener = screen.getByRole("button", { name: "Open them" });
    await userEvent.click(opener);
    for (const question of ["One?", "Two?", "Three?"]) {
      await screen.findByRole("dialog", { name: question });
      await waitFor(() => expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus());
      await userEvent.click(screen.getByRole("button", { name: answer }));
    }

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(opener).toHaveFocus());
  },
);
