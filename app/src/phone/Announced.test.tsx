// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** What a removal came to is said aloud whichever screen comes after it (#10101). */
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { AlertDialog } from "../ui/dialog/Dialog";
import { Announced } from "./Announced";

afterEach(cleanup);

it("says the outcome in a region that was there, empty, before it, and outlives the screen", () => {
  const { rerender } = render(
    <Announced>
      <main key="settings">Settings</main>
    </Announced>,
  );
  const region = screen.getByRole("status");
  expect(region).toBeEmptyDOMElement();
  rerender(
    <Announced said="The pairing wasn't removed. Try again.">
      <section key="pairing">Pairing</section>
    </Announced>,
  );
  expect(screen.getByRole("status")).toBe(region);
  expect(region).toHaveTextContent("The pairing wasn't removed. Try again.");
});

it("is heard while a question is still on screen", async () => {
  render(
    <Announced said="Studio Mac is no longer paired with this phone.">
      <AlertDialog
        isOpen
        onClose={() => {}}
        title="Remove this pairing?"
        initialFocus="cancel"
        description=""
        main={{ children: "Remove pairing", variant: "danger", onPress: () => {} }}
      />
    </Announced>,
  );
  await screen.findByRole("alertdialog");
  // Found by its role alone where nothing hides it from a screen reader.
  expect(screen.getByRole("status")).toHaveTextContent("Studio Mac is no longer paired");
});
