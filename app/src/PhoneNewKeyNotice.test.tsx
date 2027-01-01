// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PHONES_CHANGED, type PhoneShown } from "./bindings";
import { PhoneNewKeyNotice } from "./PhoneNewKeyNotice";

const PHONE: PhoneShown = {
  device: "01JB",
  name: "Sam's iPhone",
  paired_at: 5,
  last_seen: null,
  linked: true,
  approves: { with: "old_key", until: 1_800_000_000 },
  waiting_key: null,
};
const WAITING: PhoneShown = {
  ...PHONE,
  waiting_key: { key: "aa", with: "touch_id", given_at: Math.floor(Date.now() / 1000) },
};

function core(phones: () => PhoneShown[]): string[] {
  const asked: string[] = [];
  mockIPC(
    (cmd) => {
      asked.push(cmd);
      return cmd === "phones_shown" ? { phones: phones(), route: null, pairing: null } : null;
    },
    { shouldMockEvents: true },
  );
  return asked;
}

afterEach(() => {
  cleanup();
  clearMocks();
  vi.useRealTimers();
});

describe("the notice that a phone's new key waits for a press", () => {
  it("draws nothing where no key waits", async () => {
    const asked = core(() => [PHONE]);
    render(<PhoneNewKeyNotice onOpenPhones={() => {}} />);
    await waitFor(() => expect(asked).toContain("phones_shown"));
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("names the phone and opens the list, and presses nothing itself", async () => {
    const asked = core(() => [WAITING]);
    const onOpenPhones = vi.fn();
    render(<PhoneNewKeyNotice onOpenPhones={onOpenPhones} />);
    const notice = await screen.findByRole("status");
    expect(notice).toHaveTextContent("Sam's iPhone made a new key at");
    expect(notice).toHaveTextContent("so that it approves with Touch ID only.");
    await userEvent.click(screen.getByRole("button", { name: "Open paired phones" }));
    expect(onOpenPhones).toHaveBeenCalled();
    expect(asked).not.toContain("settle_phone_key");
  });

  it("reads again where the first read failed, until one is answered", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let fails = true;
    const asked = core(() => {
      if (fails) throw "the session host did not answer";
      return [WAITING];
    });
    const reads = () => asked.filter((cmd) => cmd === "phones_shown").length;
    render(<PhoneNewKeyNotice onOpenPhones={() => {}} />);
    await waitFor(() => expect(reads()).toBe(1));
    await act(() => vi.advanceTimersByTimeAsync(15_000));
    expect(reads()).toBeGreaterThan(1);
    expect(screen.queryByRole("status")).toBeNull();

    fails = false;
    await act(() => vi.advanceTimersByTimeAsync(15_000));
    expect(await screen.findByRole("status")).toHaveTextContent("Sam's iPhone made a new key");
    const answered = reads();
    await act(() => vi.advanceTimersByTimeAsync(60_000));
    expect(reads()).toBe(answered);
  });

  it("comes as a phone makes its key, and goes once it was pressed", async () => {
    let phones = [PHONE];
    const asked = core(() => phones);
    render(<PhoneNewKeyNotice onOpenPhones={() => {}} />);
    await waitFor(() => expect(asked).toContain("phones_shown"));

    phones = [WAITING];
    await emit(PHONES_CHANGED);
    expect(await screen.findByRole("status")).toHaveTextContent("Sam's iPhone made a new key");

    phones = [PHONE];
    await emit(PHONES_CHANGED);
    await waitFor(() => expect(screen.queryByRole("status")).toBeNull());
  });
});
