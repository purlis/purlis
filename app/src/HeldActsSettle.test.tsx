// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { askedSaid, HeldActAsks, onceMoreSaid } from "./HeldActAsks";
import { FORK, TAG } from "./HeldActAsks.fixtures";
import { MOVED_JUST_NOW } from "./InboxAsks";
import { SETTLE_MS } from "./noticeSettle";
import type { HeldActShown } from "./bindings";

/**
 * **A quick second click never answers a held forge act** (#11015, ADR 0097): no press on its row
 * counts until the row, and the button now standing there, has been in place for
 * {@link SETTLE_MS}, and the row says so. Each case is pressed with the pointer and with Enter.
 */

const PLANE = "/home/dev/plane";

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "performance"] });
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** The person reads what is drawn for longer than a press waits. */
const read = () => act(() => vi.advanceTimersByTime(SETTLE_MS + 1));

/** A core holding `waiting`: each act is asked once more, then made; Don't puts it away. */
function core(...waiting: HeldActShown[]) {
  let held = waiting;
  const sent: { cmd: string; ask: number; nonce?: string | null }[] = [];
  const gone = (ask: number) => {
    held = held.filter((one) => one.ask !== ask);
  };
  mockIPC((cmd, args) => {
    if (cmd === "held_acts_waiting") return held;
    const { ask, nonce } = (args ?? {}) as { ask: number; nonce?: string | null };
    if (cmd === "press_held_act") {
      sent.push({ cmd, ask, nonce });
      if (nonce === null)
        return {
          step: "asks-once-more",
          shown: held.find((one) => one.ask === ask),
          nonce: `nonce-${ask}`,
        };
      gone(ask);
      return { step: "done", said: "Made it." };
    }
    if (cmd === "dont_held_act") {
      sent.push({ cmd, ask });
      gone(ask);
      return true;
    }
    return undefined;
  });
  return sent;
}

const card = (held: HeldActShown) => screen.findByRole("listitem", { name: askedSaid(held) });
const button = async (held: HeldActShown, name: string) =>
  within(await card(held)).findByRole("button", { name });

/** Presses `way` as the person would: with the pointer, or with Enter on it. */
async function press(way: HTMLElement, by: "pointer" | "keyboard") {
  if (by === "pointer") await userEvent.click(way);
  else {
    act(() => way.focus());
    await userEvent.keyboard("{Enter}");
  }
}

it.each([
  ["pointer", "[MouseLeft>]", "[/MouseLeft]"],
  ["keyboard", "{Enter>}", "{/Enter}"],
] as const)(
  "a press by the %s that began before its row had stood does not count",
  async (by, down, up) => {
    const sent = core(TAG);
    render(<HeldActAsks plane={PLANE} />);
    const make = await button(TAG, "Make the tag");
    const user = userEvent.setup();
    if (by === "pointer") await user.pointer({ keys: down, target: make });
    else {
      act(() => make.focus());
      await user.keyboard(down);
    }
    read();
    if (by === "pointer") await user.pointer({ keys: up, target: make });
    else await user.keyboard(up);
    expect(await screen.findByText(MOVED_JUST_NOW)).toBeInTheDocument();
    expect(sent).toEqual([]);

    // The next press, begun once it had stood, counts. What was said moved nothing above it.
    read();
    await press(make, by);
    await waitFor(() => expect(sent).toHaveLength(1));
  },
);

describe.each(["pointer", "keyboard"] as const)("a held act pressed twice by the %s", (by) => {
  it("is not made by a second press right after the forge was read again, and is once read", async () => {
    const sent = core(TAG);
    render(<HeldActAsks plane={PLANE} />);
    const first = await button(TAG, "Make the tag");
    read();
    await press(first, by);
    await screen.findByText(onceMoreSaid(TAG));
    const yes = await button(TAG, "Yes, make the tag");
    // The question took the first button's place: the same button, under the same pointer.
    expect(yes).toBe(first);
    await waitFor(() => expect(yes).not.toHaveAttribute("aria-disabled", "true"));

    await press(yes, by);
    expect(sent).toEqual([{ cmd: "press_held_act", ask: TAG.ask, nonce: null }]);
    expect(within(await card(TAG)).getByText(MOVED_JUST_NOW)).toBeTruthy();

    read();
    await press(yes, by);
    expect(await screen.findByText("Made it.")).toBeTruthy();
    expect(sent.slice(1)).toEqual([
      { cmd: "press_held_act", ask: TAG.ask, nonce: `nonce-${TAG.ask}` },
    ]);
  });

  it("does not answer the next card with a second press on Don't, and does once read", async () => {
    const sent = core(TAG, FORK);
    render(<HeldActAsks plane={PLANE} />);
    const dont = await button(TAG, "Don't");
    read();
    await press(dont, by);
    await waitFor(() =>
      expect(screen.queryByRole("listitem", { name: askedSaid(TAG) })).toBeNull(),
    );
    // The next card closed up into its place.
    const next = await button(FORK, "Don't");
    await press(next, by);
    expect(sent).toEqual([{ cmd: "dont_held_act", ask: TAG.ask }]);
    expect(within(await card(FORK)).getByText(MOVED_JUST_NOW)).toBeTruthy();

    read();
    await press(next, by);
    await waitFor(() => expect(sent.slice(1)).toEqual([{ cmd: "dont_held_act", ask: FORK.ask }]));
  });
});
