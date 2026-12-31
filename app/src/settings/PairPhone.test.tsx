// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it } from "vitest";
import type { PhonePairingShown } from "../bindings";
import { PairPhone } from "./PairPhone";

afterEach(() => {
  cleanup();
  clearMocks();
});

/** A code of the right shape that no computer ever made. */
const CODE =
  "PURLIS-PAIR-1:AAAAAAAAAAAAAAAAAAAAAA;01J9HME0000000000000000000;" +
  "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA;192.168.8.23;47810";

/** A phone that scanned the code and shows its number. */
const WAITING: PhonePairingShown = {
  seconds_left: 95,
  used: true,
  waiting: "Sam's iPhone",
  reads_only: false,
  tried: 0,
  ended: null,
};

describe("a phone that scanned the code", () => {
  it("is asked for Face ID or Touch ID only where it has one to ask for", async () => {
    mockIPC((cmd) => {
      if (cmd === "pair_phone") return CODE;
      if (cmd === "phones_shown")
        return { phones: [], route: null, pairing: { ...WAITING, waiting: null } };
      return null;
    });
    render(<PairPhone onClose={() => undefined} />);
    expect(
      await screen.findByText(/^A phone scanned the code/, {}, { timeout: 5_000 }),
    ).toHaveTextContent(
      "A phone scanned the code. If it asks for Face ID or Touch ID, use it to go on…",
    );
  });
});

describe("Pair a phone at work (#9953)", () => {
  it("keeps the keyboard on Pair phone while it pairs and through a refusal, pressed once", async () => {
    let refuse: (why: unknown) => void = () => undefined;
    const asked: string[] = [];
    mockIPC((cmd) => {
      asked.push(cmd);
      if (cmd === "pair_phone") return CODE;
      if (cmd === "phones_shown") return { phones: [], route: null, pairing: WAITING };
      if (cmd === "confirm_phone") return new Promise((_, no) => (refuse = no));
      return null;
    });
    render(<PairPhone onClose={() => undefined} />);
    const dialog = await screen.findByRole("dialog", { name: "Pair a phone" });
    const number = await within(dialog).findByRole(
      "textbox",
      { name: "Number on the phone" },
      { timeout: 5_000 },
    );
    await userEvent.type(number, "123456");
    const pair = within(dialog).getByRole("button", { name: /Pair phone/ });
    await waitFor(() => expect(pair).toBeEnabled());
    act(() => pair.focus());
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(pair).toHaveAttribute("aria-busy", "true"));
    expect(pair).toHaveAttribute("aria-disabled", "true");
    expect(pair).not.toBeDisabled();
    expect(pair).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(asked.filter((cmd) => cmd === "confirm_phone")).toHaveLength(1);

    act(() => refuse("the phone showed another number"));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "the phone showed another number",
    );
    // The answer in its place says New code now, and the keyboard is still on it.
    expect(within(dialog).getByRole("button", { name: /New code/ })).toHaveFocus();
  });
});
