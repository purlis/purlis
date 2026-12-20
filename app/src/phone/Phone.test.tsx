// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** The phone layout (#9763): what an answer waits for, what it never sends, and what is never
 *  drawn. Its look, keyboard and axe are its stories' (`Phone.stories.tsx`). */
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DRAWN_JUST_NOW } from "./AskPage";
import type { Acted, Ask, Home, KeptAnswer, Shown, Unlock, Unlocked } from "./home";
import { Phone } from "./Phone";
import {
  INSTALL,
  NOT_WHOLE,
  ORDER_PAGE,
  sampleHome,
  sampleUnlock,
  SHOWN,
  withAsks,
} from "./sample";
import { NOT_KNOWN } from "./said";

afterEach(cleanup);

/** A promise and the way to settle it. */
function later<T>() {
  let settle!: (value: T) => void;
  const promise = new Promise<T>((resolve) => {
    settle = resolve;
  });
  return { promise, settle };
}

function phone({
  shown = withAsks([INSTALL]),
  home = {},
  unlock = sampleUnlock,
  settleMs = 0,
}: { shown?: Shown; home?: Partial<Home>; unlock?: Unlock; settleMs?: number } = {}) {
  const act = vi.fn<Home["act"]>(() =>
    Promise.resolve<Acted>({ class: "done", outcome: { done: {} } }),
  );
  const held = sampleHome({ act, ...home });
  const draw = (now: Shown) => (
    <Phone shown={now} home={held} unlock={unlock} settleMs={settleMs} />
  );
  const { rerender } = render(draw(shown));
  return { act, user: userEvent.setup(), show: (now: Shown) => rerender(draw(now)) };
}

const row = (name: RegExp) => screen.getByRole("row", { name });
const button = (name: string) => screen.getByRole("button", { name });
const openTheAsk = async (user: ReturnType<typeof userEvent.setup>) => {
  await user.click(row(/^Order page: Run this command/));
  await screen.findByRole("heading", { level: 2, name: "Order page" });
};

describe("the Inbox", () => {
  it("lists the answers sent later, with what each came to", () => {
    const answers: KeptAnswer[] = [
      {
        action: "01JONE",
        project: INSTALL.project,
        chat: 4,
        ask: INSTALL.ask,
        digest: "a1",
        label: "Deny",
        says: "Run this command in the shop folder",
      },
      {
        action: "01JTWO",
        project: INSTALL.project,
        chat: 5,
        ask: "01JGONE",
        digest: "b1",
        label: "Deny",
        says: "Delete the build folder",
        acted: { class: "nothing_done", outcome: { too_old: {} } },
      },
    ];
    phone({ shown: { ...withAsks([INSTALL]), reached: false, answers } });
    const kept = within(screen.getByRole("region", { name: "Answers sent later" }));
    expect(kept.getByText(/Your answer, Deny, will be sent when/)).toBeInTheDocument();
    expect(
      kept.getByText(
        "Your computer couldn't be reached within 24 hours, so your answer, Deny, did nothing.",
      ),
    ).toBeInTheDocument();
  });

  it("lists what runs out first before what has waited longest, and counts it", () => {
    phone({ shown: SHOWN });
    const waiting = screen.getByRole("grid", { name: "Waiting for you" });
    const names = within(waiting)
      .getAllByRole("row")
      .map((one) => one.getAttribute("aria-label")?.split(":")[0]);
    expect(names).toEqual(["Order page", "Opening hours › Release", "Price import"]);
    expect(screen.getByText("3 asks wait for you")).toBeInTheDocument();
  });

  it("offers no answer in the list", () => {
    phone({ shown: SHOWN });
    expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Deny" })).toBeNull();
  });

  it("says Quiet and away only where the home reports them", () => {
    const { show } = phone({ shown: SHOWN });
    expect(screen.queryByText(/Quiet|away/)).toBeNull();
    const { now } = SHOWN.snapshot;
    const marks = { quiet: { until: now + 5_400 }, away: { since: now - 3_600 } };
    show({ ...SHOWN, snapshot: { ...SHOWN.snapshot, marks } });
    expect(screen.getByText("Quiet is on for another 2h.")).toBeInTheDocument();
    expect(screen.getByText("You've been away from your computer for 1h.")).toBeInTheDocument();
  });
});

describe("an ask's answers", () => {
  it("sends an Allow only once the phone is unlocked, with its proof and the ask's digest", async () => {
    const unlocked = later<Unlocked>();
    const { act: acts, user } = phone({ unlock: () => unlocked.promise });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    expect(screen.getByText("Unlock your phone to answer: Allow once.")).toBeInTheDocument();
    expect(acts).not.toHaveBeenCalled();
    await act(async () => unlocked.settle({ is: "unlocked", proof: "signed" }));
    await screen.findByText("Answered: Allow once.");
    const { project, chat, ask, digest } = INSTALL;
    expect(acts).toHaveBeenCalledExactlyOnceWith(
      { answer: { project, chat, ask, digest, answer: "allow" } },
      "signed",
    );
  });

  it("sends a Deny with no unlock", async () => {
    const unlock = vi.fn(sampleUnlock);
    const { act: acts, user } = phone({ unlock });
    await openTheAsk(user);
    await user.click(button("Deny"));
    await screen.findByText("Answered: Deny.");
    expect(unlock).not.toHaveBeenCalled();
    expect(acts).toHaveBeenCalledTimes(1);
  });

  it("does nothing on an Allow drawn just now, and says so", async () => {
    const unlock = vi.fn(sampleUnlock);
    const { act: acts, user } = phone({ unlock, settleMs: 60_000 });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    expect(screen.getByText(DRAWN_JUST_NOW)).toBeInTheDocument();
    expect(unlock).not.toHaveBeenCalled();
    expect(acts).not.toHaveBeenCalled();
  });

  it("sends no Deny pressed just after the card was drawn, so a second tap on the row sends nothing", async () => {
    const { act: acts, user } = phone({ settleMs: 60_000 });
    await openTheAsk(user);
    await user.click(button("Deny"));
    expect(screen.getByText(DRAWN_JUST_NOW)).toBeInTheDocument();
    expect(acts).not.toHaveBeenCalled();
  });

  it("sends nothing when the unlock answers after Cancel", async () => {
    const unlocked = later<Unlocked>();
    const { act: acts, user } = phone({ unlock: () => unlocked.promise });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    await user.click(button("Cancel"));
    await act(async () => unlocked.settle({ is: "unlocked", proof: "signed" }));
    expect(acts).not.toHaveBeenCalled();
    expect(button("Allow once")).toBeInTheDocument();
  });

  it("sends nothing when the unlock answers after the card was left", async () => {
    const unlocked = later<Unlocked>();
    const { act: acts, user } = phone({ unlock: () => unlocked.promise });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    await user.click(button("Back to Inbox"));
    await act(async () => unlocked.settle({ is: "unlocked", proof: "signed" }));
    expect(acts).not.toHaveBeenCalled();
  });

  it("sends nothing when the ask changed under the unlock, and asks for it to be read again", async () => {
    const unlocked = later<Unlocked>();
    const { act: acts, user, show } = phone({ unlock: () => unlocked.promise });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    show(withAsks([{ ...INSTALL, digest: "a2", says: "rm -rf shop" }]));
    await act(async () => unlocked.settle({ is: "unlocked", proof: "signed" }));
    expect(acts).not.toHaveBeenCalled();
    expect(
      screen.getByText("This changed while you had it open. Read it again."),
    ).toBeInTheDocument();
    expect(screen.getByText("rm -rf shop", { selector: ".phone-says" })).toBeInTheDocument();
  });

  it("sends nothing when the computer was lost and came back under the unlock", async () => {
    const unlocked = later<Unlocked>();
    const shown = withAsks([INSTALL]);
    const { act: acts, user, show } = phone({ shown, unlock: () => unlocked.promise });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    show({ ...shown, reached: false });
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
    show(shown);
    await act(async () => unlocked.settle({ is: "unlocked", proof: "signed" }));
    expect(acts).not.toHaveBeenCalled();
    expect(button("Allow once")).toBeInTheDocument();
  });

  it("offers Try again when the phone was not unlocked", async () => {
    const answers: Unlocked[] = [{ is: "declined" }, { is: "unlocked", proof: "signed" }];
    const { act: acts, user } = phone({
      unlock: () => Promise.resolve(answers.shift() ?? { is: "declined" }),
    });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    await screen.findByText("Your phone wasn't unlocked, so nothing was sent.");
    expect(acts).not.toHaveBeenCalled();
    await user.click(button("Try again"));
    await screen.findByText("Answered: Allow once.");
  });

  it("offers no Allow for an ask not shown whole, and says to open it on the computer", async () => {
    const { user } = phone({ shown: withAsks([NOT_WHOLE]) });
    await user.click(row(/^Price import:/));
    await screen.findByText(/Open it on your computer to read it whole/);
    expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
    expect(button("Deny")).toBeInTheDocument();
  });

  it("offers only a Deny while the computer is not reached, and hands it on to be sent later", async () => {
    const { act: acts, user } = phone({ shown: { ...withAsks([INSTALL]), reached: false } });
    await openTheAsk(user);
    expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
    expect(screen.getByText(/To allow this, wait until it can be reached/)).toBeInTheDocument();
    await user.click(button("Deny"));
    const answer = { project: INSTALL.project, chat: 4, ask: INSTALL.ask, digest: "a1" };
    expect(acts).toHaveBeenCalledWith({ answer: { ...answer, answer: "deny" } }, undefined);
  });

  it("offers no answer while the computer is not reached where every answer allows", async () => {
    const allowOnly = { ...INSTALL, choices: [{ id: "allow", label: "Allow", allows: true }] };
    const { user } = phone({ shown: { ...withAsks([allowOnly]), reached: false } });
    await openTheAsk(user);
    expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
    expect(screen.getByText(/so this can't be answered now/)).toBeInTheDocument();
  });

  it("says an answer kept for the ask in place of its answers, then what it came to", async () => {
    const kept: KeptAnswer = {
      action: "01JKEPT",
      project: INSTALL.project,
      chat: 4,
      ask: INSTALL.ask,
      digest: "a1",
      label: "Deny",
      says: "Run this command in the shop folder",
    };
    const offline = { ...withAsks([INSTALL]), reached: false };
    const { act: acts, user, show } = phone({ shown: { ...offline, answers: [kept] } });
    await openTheAsk(user);
    const answering = () => within(screen.getByRole("group", { name: "Your answer" }));
    expect(answering().getByText(/Your answer, Deny, will be sent when/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Deny" })).toBeNull();
    const elsewhere: Acted = {
      class: "nothing_done",
      outcome: { answered_elsewhere: { by: "local-ui" } },
    };
    show({ ...withAsks([INSTALL]), answers: [{ ...kept, acted: elsewhere }] });
    expect(
      answering().getByText("This was already answered on your computer. Your answer did nothing."),
    ).toBeInTheDocument();
    expect(acts).not.toHaveBeenCalled();
  });

  it("offers answers again to an ask that changed after an answer was kept for it", async () => {
    const kept: KeptAnswer = {
      action: "01JKEPT",
      project: INSTALL.project,
      chat: 4,
      ask: INSTALL.ask,
      digest: "a0",
      label: "Deny",
      says: "Run this command in the shop folder",
    };
    const { user } = phone({ shown: { ...withAsks([INSTALL]), answers: [kept] } });
    await openTheAsk(user);
    expect(button("Deny")).toBeInTheDocument();
  });

  it("offers the answers again beside an answer kept for the ask that came to nothing", async () => {
    const tooOld: KeptAnswer = {
      action: "01JKEPT",
      project: INSTALL.project,
      chat: 4,
      ask: INSTALL.ask,
      digest: "a1",
      label: "Deny",
      says: "Run this command in the shop folder",
      acted: { class: "nothing_done", outcome: { too_old: {} } },
    };
    const { user } = phone({ shown: { ...withAsks([INSTALL]), answers: [tooOld] } });
    await openTheAsk(user);
    const answering = within(screen.getByRole("group", { name: "Your answer" }));
    expect(
      answering.getByText(
        "Your computer couldn't be reached within 24 hours, so your answer, Deny, did nothing.",
      ),
    ).toBeInTheDocument();
    expect(button("Deny")).toBeInTheDocument();
    expect(button("Allow once")).toBeInTheDocument();
  });

  it("holds the answers back while a later answer kept for the ask waits", async () => {
    const refused: KeptAnswer = {
      action: "01JKEPT",
      project: INSTALL.project,
      chat: 4,
      ask: INSTALL.ask,
      digest: "a1",
      label: "Deny",
      says: "Run this command in the shop folder",
      acted: { class: "nothing_done", outcome: { refused: { why: "not now" } } },
    };
    const waiting: KeptAnswer = { ...refused, action: "01JLATER", acted: undefined };
    const offline = { ...withAsks([INSTALL]), reached: false, answers: [refused, waiting] };
    const { user } = phone({ shown: offline });
    await openTheAsk(user);
    const answering = within(screen.getByRole("group", { name: "Your answer" }));
    expect(answering.getByText(/Your answer, Deny, will be sent when/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Deny" })).toBeNull();
  });

  it("never says an answer was sent when the home did not answer", async () => {
    const { user } = phone({ home: { act: () => Promise.reject(new Error("lost")) } });
    await openTheAsk(user);
    await user.click(button("Deny"));
    await screen.findByText(NOT_KNOWN);
  });

  it("keeps what came of an answer once the home lets the ask go", async () => {
    const { user, show } = phone();
    await openTheAsk(user);
    await user.click(button("Deny"));
    await screen.findByText("Answered: Deny.");
    show(withAsks([]));
    expect(screen.getByText("Answered: Deny.")).toBeInTheDocument();
  });

  it("draws a character nobody would see as its mark", async () => {
    const hidden: Ask = { ...INSTALL, says: "npm install \u202eevil" };
    const { user } = phone({ shown: withAsks([hidden]) });
    await user.click(row(/^Order page:/));
    await screen.findByText("npm install ⟦U+202E⟧evil", { selector: ".phone-says" });
  });
});

describe("what a chat made", () => {
  const openFooter = async (user: ReturnType<typeof userEvent.setup>) => {
    const chats = screen.getByRole("grid", { name: "Chats" });
    await user.click(within(chats).getByRole("row", { name: /^Footer links/ }));
    await screen.findByText(/All 14 tests pass/);
  };

  it("goes from a chat to a changed file and back, a screen at a time", async () => {
    const { user } = phone({ shown: SHOWN });
    await openFooter(user);
    await user.click(button("See what changed"));
    await user.click(await screen.findByRole("row", { name: /map\.png/ }));
    await screen.findByText("This file isn't text, so its change can't be shown");
    await user.click(button("Back to What changed"));
    await user.click(button("Back to Footer links"));
    await user.click(button("Back to Inbox"));
    await waitFor(() => expect(row(/^Footer links, website/)).toHaveFocus());
  });

  it.each([
    ["report", "The report can't be shown on a phone"],
    ["changes", "The list of changes can't be shown on a phone"],
    ["screen", "The screen can't be shown on a phone"],
  ] as const)("says to open a %s it could not mask on the computer", async (what, said) => {
    const { user } = phone({
      shown: SHOWN,
      home: { [what]: () => Promise.resolve({ masked: false }) },
    });
    const chats = screen.getByRole("grid", { name: "Chats" });
    await user.click(within(chats).getByRole("row", { name: /^Footer links/ }));
    if (what === "changes") await user.click(button("See what changed"));
    if (what === "screen") await user.click(button("See its screen"));
    await screen.findByText(said);
    expect(screen.getByText(/Open the chat on your computer to read it/)).toBeInTheDocument();
  });

  it("offers to read again what the home did not send", async () => {
    const report = vi
      .fn<Home["report"]>()
      .mockRejectedValueOnce(new Error("lost"))
      .mockResolvedValue({ masked: true, shown: {} });
    const { user } = phone({ shown: SHOWN, home: { report } });
    const chats = screen.getByRole("grid", { name: "Chats" });
    await user.click(within(chats).getByRole("row", { name: /^Footer links/ }));
    await screen.findByText("The report couldn't be read");
    await user.click(button("Try again"));
    await screen.findByText("This chat has reported nothing yet");
  });
});

describe("a running chat", () => {
  /** The home, with Order page in its run and the turn the phone last read. */
  const running = (reached = true): Shown => ({
    ...SHOWN,
    reached,
    snapshot: {
      ...SHOWN.snapshot,
      chats: SHOWN.snapshot.chats.map((one) =>
        one.chat === ORDER_PAGE ? { ...one, run: "r4", turn: "t9" } : one,
      ),
    },
  });
  const openOrderPage = async (user: ReturnType<typeof userEvent.setup>) => {
    const chats = screen.getByRole("grid", { name: "Chats" });
    await user.click(within(chats).getByRole("row", { name: /^Order page/ }));
    await screen.findByRole("heading", { level: 3, name: "Send this chat a message" });
  };

  it("sends a message only once the phone is unlocked, naming its run and the last turn read", async () => {
    const unlock = vi.fn(sampleUnlock);
    const { act: acts, user } = phone({ shown: running(), unlock });
    await openOrderPage(user);
    await user.type(screen.getByRole("textbox", { name: "Message" }), "Add the tests too");
    await user.click(button("Send"));
    await screen.findByText(/^Sent\./);
    const doing = {
      send: { chat: ORDER_PAGE, run: "r4", last_turn: "t9", words: "Add the tests too" },
    };
    expect(unlock).toHaveBeenCalledWith(doing);
    expect(acts).toHaveBeenCalledWith(doing, "sample");
    expect(screen.getByRole("textbox", { name: "Message" })).toHaveValue("");
  });

  it("sends no message when the phone was not unlocked, and keeps the words", async () => {
    const { act: acts, user } = phone({
      shown: running(),
      unlock: () => Promise.resolve<Unlocked>({ is: "declined" }),
    });
    await openOrderPage(user);
    await user.type(screen.getByRole("textbox", { name: "Message" }), "Add the tests too");
    await user.click(button("Send"));
    await screen.findByText("Your phone wasn't unlocked, so nothing was sent.");
    expect(acts).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "Message" })).toHaveValue("Add the tests too");
  });

  it("says a chat that moved on got nothing", async () => {
    const changed = () =>
      Promise.resolve<Acted>({ class: "nothing_done", outcome: { changed: {} } });
    const { user } = phone({ shown: running(), home: { act: changed } });
    await openOrderPage(user);
    await user.type(screen.getByRole("textbox", { name: "Message" }), "Add the tests too");
    await user.click(button("Send"));
    await screen.findByText(/moved on since you read it, so nothing was sent/);
  });

  it("stops the chat in the run it showed, once asked twice, with no unlock", async () => {
    const unlock = vi.fn(sampleUnlock);
    const { act: acts, user } = phone({ shown: running(), unlock });
    await openOrderPage(user);
    await user.click(button("Stop chat…"));
    expect(acts).not.toHaveBeenCalled();
    await user.click(await screen.findByRole("button", { name: "Stop chat" }));
    await screen.findByText(/^Stopped\./);
    expect(acts).toHaveBeenCalledWith({ stop: { chat: ORDER_PAGE, run: "r4" } });
    expect(unlock).not.toHaveBeenCalled();
  });

  it("offers neither while the computer is not reached", async () => {
    const { user } = phone({ shown: running(false) });
    const chats = screen.getByRole("grid", { name: "Chats" });
    await user.click(within(chats).getByRole("row", { name: /^Order page/ }));
    await screen.findByText(/can't be sent a message or stopped now/);
    expect(screen.queryByRole("button", { name: "Stop chat…" })).toBeNull();
  });
});
