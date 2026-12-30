// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** What a phone approves with, on every screen that would ask for Face ID (ADR 0136 as amended
 *  2026-12-26): each reason it is reading only with its way out, what stays, and the one step to a
 *  new key. How the app decides them is Rust's, and tested there. */
import { readFileSync } from "node:fs";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ONLY_READS, readsOnlySaid } from "./Approvals";
import type { Approval, ApprovalWays, KeyGiven, Shown } from "./home";
import { Phone } from "./Phone";
import { sampleHome, sampleUnlock, SHOWN, STARTS } from "./sample";
import { PhoneSettings } from "./Settings";

/** 25 January 2027, at noon. */
const LAST_DAY = Date.UTC(2027, 0, 25, 12) / 1000;

beforeEach(() => {
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function ways(given: () => Promise<KeyGiven> = () => Promise.resolve({ is: "given" })) {
  return {
    changeKey: vi.fn(given),
    openSettings: vi.fn(),
    pairAgain: vi.fn(),
  } satisfies ApprovalWays;
}

function phone(approval: Approval, shown: Shown = SHOWN, out = ways()) {
  const acts = vi.fn(sampleHome().act);
  const unlock = vi.fn(sampleUnlock);
  const drawn = (now: Approval) => (
    <Phone
      shown={{ ...shown, approval: now }}
      home={{ ...sampleHome(), act: acts, approvals: out }}
      unlock={unlock}
      settleMs={0}
    />
  );
  const { rerender } = render(drawn(approval));
  return {
    acts,
    unlock,
    out,
    user: userEvent.setup(),
    now: (next: Approval) => rerender(drawn(next)),
  };
}

const LOCKED: Approval = { unlock: "face", reads_only: "locked" };
const OFFERED: Approval = { unlock: "face", step: "offered", until: LAST_DAY };

const askThatMayBeAllowed = () => {
  const ask = SHOWN.snapshot.asks.find((one) => one.choices?.some((choice) => choice.allows));
  if (ask === undefined) throw new Error("the sample has no ask a phone may allow");
  return ask;
};

/** Opens the sample's ask that a phone may allow. */
async function openAsk(user: ReturnType<typeof userEvent.setup>) {
  const list = screen.getByRole("grid", { name: "Waiting for you" });
  const says = askThatMayBeAllowed().says.split("\n")[0].slice(0, 20);
  await user.click(within(list).getByText((text) => text.includes(says)));
  return screen.findByRole("group", { name: "Answers" });
}

describe("why the phone is reading only", () => {
  it.each<[Approval["reads_only"], string, string]>([
    [
      "locked",
      "Face ID is locked, so this phone is reading only. Lock your iPhone and unlock it with its passcode, then try again.",
      "Touch ID is locked, so this phone is reading only. Lock your iPhone and unlock it with its passcode, then try again.",
    ],
    [
      "not_set_up",
      "Face ID isn't set up, so this phone is reading only. Set it up in Settings, Face ID & Passcode.",
      "Touch ID isn't set up, so this phone is reading only. Set it up in Settings, Touch ID & Passcode.",
    ],
    [
      "unavailable",
      "Face ID can't be used right now, so this phone is reading only. Leave purlis and open it again, then try again.",
      "Touch ID can't be used right now, so this phone is reading only. Leave purlis and open it again, then try again.",
    ],
    [
      "key_gone",
      "Face ID changed on this iPhone, so it is reading only. Pair it again to answer from it.",
      "Your fingerprints changed on this iPhone, so it is reading only. Pair it again to answer from it.",
    ],
  ])("says %s with the unlock the phone has", (reads_only, face, touch) => {
    expect(readsOnlySaid({ unlock: "face", reads_only })).toBe(face);
    expect(readsOnlySaid({ unlock: "touch", reads_only })).toBe(touch);
  });

  it("says to pair again after the set-up only to a phone that has no key left", () => {
    const unset = { unlock: "face", reads_only: "not_set_up" } as const;
    expect(readsOnlySaid({ ...unset, pairs_again: true })).toBe(
      "Face ID isn't set up, so this phone is reading only. Set it up in Settings, Face ID & Passcode, then pair again.",
    );
    expect(readsOnlySaid(unset)).not.toContain("pair again");
  });

  it("says nothing of a phone that approves", () => {
    expect(readsOnlySaid({ unlock: "face" })).toBeUndefined();
    expect(readsOnlySaid(OFFERED)).toBeUndefined();
  });

  it("opens the phone's Settings where Face ID is off for purlis", async () => {
    const { out, user } = phone({ unlock: "face", reads_only: "off_for_purlis" });
    expect(screen.getByText(/^purlis may not use Face ID/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    expect(out.openSettings).toHaveBeenCalledTimes(1);
  });

  it.each(["key_gone", "no_key"] as const)("goes to pair again where it is %s", async (why) => {
    const { out, user } = phone({ unlock: "face", reads_only: why });
    await user.click(screen.getByRole("button", { name: "Pair again" }));
    expect(out.pairAgain).toHaveBeenCalledTimes(1);
  });

  it.each(["locked", "not_set_up", "none_here", "unavailable", "waiting"] as const)(
    "draws no button where the way out is not here: %s",
    (why) => {
      phone({ unlock: "face", reads_only: why });
      for (const name of ["Open Settings", "Pair again", "Continue"])
        expect(screen.queryByRole("button", { name })).toBeNull();
    },
  );
});

describe("a phone that is reading only", () => {
  it("has Allow off with the reason, and still sends a Deny", async () => {
    const { acts, unlock, user } = phone(LOCKED);
    const answers = await openAsk(user);
    const allows = askThatMayBeAllowed().choices?.filter((choice) => choice.allows) ?? [];
    for (const { label } of allows)
      expect(within(answers).getByRole("button", { name: label })).toBeDisabled();
    const card = screen.getByRole("group", { name: "Your answer" });
    expect(within(card).getByText(/^Face ID is locked/)).toBeInTheDocument();
    await user.click(within(answers).getByRole("button", { name: "Deny" }));
    await waitFor(() => expect(acts).toHaveBeenCalledTimes(1));
    expect(unlock).not.toHaveBeenCalled();
  });

  it("has Allow back as soon as Face ID is", async () => {
    const { user, now } = phone(LOCKED);
    const answers = await openAsk(user);
    now({ unlock: "face" });
    const allows = askThatMayBeAllowed().choices?.find((choice) => choice.allows);
    expect(within(answers).getByRole("button", { name: allows?.label })).toBeEnabled();
    expect(screen.queryByText(/^Face ID is locked/)).toBeNull();
  });

  it("starts no chat, says why, and keeps the words", async () => {
    const { unlock, user } = phone(LOCKED, STARTS);
    await user.click(screen.getByRole("link", { name: "Chats" }));
    await user.click(screen.getByRole("button", { name: "New chat" }));
    const words = await screen.findByRole("textbox", { name: "Message" });
    await user.type(words, "Fix the footer");
    const send = screen.getByRole("button", { name: "Start chat" });
    expect(send).toHaveAttribute("aria-disabled", "true");
    await user.click(send);
    const start = screen.getByRole("region", { name: "Start a chat" });
    expect(within(start).getByText(/^Face ID is locked/)).toBeInTheDocument();
    expect(words).toHaveValue("Fix the footer");
    expect(unlock).not.toHaveBeenCalled();
  });
});

describe("the step to a new key", () => {
  it("is offered on the Inbox with the old key's last day, and never taken unasked", () => {
    const { out } = phone(OFFERED);
    expect(
      screen.getByText("Approve with Face ID only. This phone makes a new key for approvals."),
    ).toBeInTheDocument();
    expect(screen.getByText(/works until 25 January\./)).toBeInTheDocument();
    expect(out.changeKey).not.toHaveBeenCalled();
  });

  it("makes the key once Continue is pressed, once however often it is", async () => {
    const out = ways(() => new Promise(() => {}));
    const { user } = phone(OFFERED, SHOWN, out);
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(screen.getByText("Use Face ID to make the new key.")).toBeInTheDocument();
    const work = screen.getByRole("button", { name: /^Continue/ });
    expect(work).toHaveAttribute("aria-busy", "true");
    await waitFor(() => expect(work.querySelector(".spinning")).not.toBeNull());
    await user.click(work);
    expect(out.changeKey).toHaveBeenCalledTimes(1);
  });

  it.each<[string, KeyGiven, string]>([
    [
      "the person cancelled",
      { is: "declined" },
      "Face ID didn't go through, so the key wasn't changed.",
    ],
    [
      "the computer refused it",
      { is: "failed", why: "this phone gave three new keys in an hour" },
      "The key wasn't changed. This phone gave three new keys in an hour.",
    ],
  ])("says so where %s, and offers it again", async (_, given, said) => {
    const { user } = phone(
      OFFERED,
      SHOWN,
      ways(() => Promise.resolve(given)),
    );
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(await screen.findByText(said)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Continue" })).toBeEnabled();
  });

  it("waits for the press at the computer, with the old key still at work", async () => {
    const { user, now } = phone(OFFERED);
    await act(async () => now({ unlock: "face", step: "waiting", until: LAST_DAY }));
    expect(screen.getByText(/^Waiting for your computer\./)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
    const answers = await openAsk(user);
    const allows = askThatMayBeAllowed().choices?.find((choice) => choice.allows);
    expect(within(answers).getByRole("button", { name: allows?.label })).toBeEnabled();
  });

  it("says nothing on the Inbox of a phone that has its key", () => {
    phone({ unlock: "face" });
    expect(screen.queryByRole("region", { name: "This phone's approvals" })).toBeNull();
  });
});

describe("Settings", () => {
  function settings(approval?: Approval) {
    render(
      <PhoneSettings
        computers={[
          { id: "a", name: "Studio Mac", address: "192.168.8.23", standing: { is: "reached" } },
        ]}
        onRemove={vi.fn()}
        onAdd={vi.fn()}
        look="phone"
        onLook={vi.fn()}
        approval={approval}
        ways={ways()}
      />,
    );
    return userEvent.setup();
  }
  const approvals = () => within(screen.getByRole("region", { name: "Approvals" }));

  it("says what the phone approves with", () => {
    settings({ unlock: "touch" });
    expect(approvals().getByText("This phone approves with Touch ID.")).toBeInTheDocument();
  });

  it("offers the step there too", () => {
    settings(OFFERED);
    expect(approvals().getByRole("button", { name: "Continue" })).toBeInTheDocument();
  });

  it("says before a removal that a phone reading only can't tell its computer", async () => {
    const user = settings({ unlock: "face", reads_only: "none_here" });
    await user.click(screen.getByRole("button", { name: "Remove pairing…" }));
    const asked = await screen.findByRole("alertdialog");
    expect(asked).toHaveTextContent("It is reading only, so remove this phone there too");
    expect(asked).not.toHaveTextContent("your computer removes this phone");
  });
});

it("says before pairing what the computer says of the same phone", () => {
  const window = readFileSync("src/settings/PairPhone.tsx", "utf8");
  expect(window).toContain(ONLY_READS);
});
