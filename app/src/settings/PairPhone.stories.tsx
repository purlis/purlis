// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Pair a phone** (#9760, ADR 0136 §4): the dialog at each step the person sees, with the core
 * faked at its command boundary. Each is drawn, held to axe, walked by the keyboard, and pictured
 * in every pictured theme cell (`docs/component-stories.md`).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PhonePairingShown } from "../bindings";
import { expectFocusInSight, pictureNow, untilFocused } from "../stories.testkit";
import { PairPhone } from "./PairPhone";

/** A code of the right shape that no computer ever made. */
const CODE =
  "PURLIS-PAIR-1:AAAAAAAAAAAAAAAAAAAAAA;01J9HME0000000000000000000;" +
  "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA;192.168.8.23;47810";

const LIVE: PhonePairingShown = {
  seconds_left: 120,
  used: false,
  waiting: null,
  reads_only: false,
  tried: 0,
  ended: null,
};

/** The dialog, until it is closed. */
function Pairing() {
  const [open, setOpen] = useState(true);
  return open ? <PairPhone onClose={() => setOpen(false)} /> : null;
}

const meta = {
  component: Pairing,
  parameters: { screenshot: "page" },
  // How the pairing stands, as the faked core answers: a story's `parameters.pairing`.
  beforeEach: ({ parameters }) => {
    const pairing = (parameters.pairing as PhonePairingShown | undefined) ?? LIVE;
    mockIPC((cmd) =>
      cmd === "pair_phone"
        ? CODE
        : cmd === "phones_shown"
          ? { phones: [], route: null, pairing: structuredClone(pairing) }
          : null,
    );
    return () => clearMocks();
  },
} satisfies Meta<typeof Pairing>;

export default meta;
type Story = StoryObj<typeof meta>;

const dialog = () => within(document.body).findByRole("dialog", { name: "Pair a phone" });

/** The code, for a phone to scan. Nothing can be paired yet. */
export const Code: Story = {
  play: async () => {
    const shown = await dialog();
    await within(shown).findByRole("img", { name: "Pairing code to scan with your phone" });
    await expect(within(shown).getByRole("button", { name: /Pair phone/ })).toBeDisabled();
    await pictureNow();
  },
};

/** A phone used the code and shows no number yet: it may ask for Face ID or Touch ID first. */
export const Scanned: Story = {
  parameters: { pairing: { ...LIVE, seconds_left: 110, used: true } },
  play: async () => {
    const shown = await dialog();
    await within(shown).findByText(/^A phone scanned the code/, undefined, { timeout: 5_000 });
    await expect(within(shown).getByRole("button", { name: /Pair phone/ })).toBeDisabled();
    await pictureNow();
  },
};

/** A phone used the code: its name, and the number it shows asked for by the keyboard. */
export const TypeTheNumber: Story = {
  parameters: { pairing: { ...LIVE, seconds_left: 95, used: true, waiting: "Sam's iPhone" } },
  play: async ({ userEvent }) => {
    const shown = await dialog();
    const number = await within(shown).findByRole(
      "textbox",
      { name: "Number on the phone" },
      { timeout: 5_000 },
    );
    await untilFocused(() => number, "the keyboard starts on the number");
    expectFocusInSight();
    await userEvent.type(number, "123456");
    await expect(within(shown).getByRole("button", { name: /Pair phone/ })).toBeEnabled();
    await pictureNow();
  },
};

/** A phone with no Face ID or Touch ID set up: what pairing it gives, before the number. */
export const ReadsOnly: Story = {
  parameters: {
    pairing: {
      ...LIVE,
      seconds_left: 95,
      used: true,
      waiting: "Sam's iPhone",
      reads_only: true,
    },
  },
  play: async () => {
    const shown = await dialog();
    const number = await within(shown).findByRole(
      "textbox",
      { name: "Number on the phone" },
      { timeout: 5_000 },
    );
    await within(shown).findByText("This phone can read here, and can't approve.");
    await untilFocused(() => number, "the keyboard starts on the number");
    expectFocusInSight();
    await pictureNow();
  },
};

/** No phone scanned it in time: what happened, and a new code. */
export const Expired: Story = {
  parameters: { pairing: { ...LIVE, seconds_left: null, ended: "code_expired" } },
  play: async () => {
    const shown = await dialog();
    await within(shown).findByRole("alert", undefined, { timeout: 5_000 });
    await expect(within(shown).getByRole("button", { name: /New code/ })).toBeEnabled();
    await pictureNow();
  },
};
