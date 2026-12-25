// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** What a phone keeps of the conversations it read, in the page's memory (#10350): a chat opens on
 *  what the home sent before, which the read behind it puts right, and what makes the phone
 *  forget it. */
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Chat, Conversation, Entry, Finished, Home, Read, Shown } from "./home";
import { Phone } from "./Phone";
import {
  FOOTER,
  FOOTER_TALK,
  longTalk,
  NOW,
  ORDER_PAGE,
  pagesOf,
  PRICE_IMPORT,
  RUNNING as SAMPLE,
  sampleHome,
  sampleUnlock,
} from "./sample";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const MINUTE = 60_000;

/** The sample with nothing in the Inbox, whose rows say what a chat said too. */
const RUNNING: Shown = {
  ...SAMPLE,
  snapshot: { ...SAMPLE.snapshot, asks: [], finished: [] },
};

const answered = (id: number, text: string): Entry => ({
  id,
  at: NOW - 60,
  turn: id,
  kind: { answered: { text } },
});

/** `RUNNING`, with `change` in its snapshot. */
const shownWith = (change: Partial<Shown["snapshot"]>): Shown => ({
  ...RUNNING,
  snapshot: { ...RUNNING.snapshot, ...change },
});
/** `RUNNING`, with Order page as the home sends it next. */
const moved = (change: Partial<Chat>): Shown =>
  shownWith({
    chats: RUNNING.snapshot.chats.map((one) =>
      one.chat === ORDER_PAGE ? { ...one, ...change } : one,
    ),
  });

/** A home whose reads answer as `now.answer` does at the time: by default, pages of `talk`. */
function homeOf(talk: readonly Entry[]) {
  const now = { talk, answer: undefined as Home["conversation"] | undefined };
  const pages = pagesOf(() => now.talk);
  const read = vi.fn<Home["conversation"]>((chat, page) => (now.answer ?? pages)(chat, page));
  return { now, read };
}

const never: Home["conversation"] = () => new Promise(() => undefined);

/** Reads answered by hand, in the order they were made. */
function byHand() {
  const waits: { chat: string; answer: (read: Read<Conversation>) => void }[] = [];
  const answer: Home["conversation"] = (chat) =>
    new Promise((resolve) => waits.push({ chat, answer: resolve }));
  return { waits, answer };
}

const page = (entries: readonly Entry[]): Read<Conversation> => ({
  masked: true,
  shown: { entries: [...entries], from_start: true },
});

function phone(shown: Shown, conversation: Home["conversation"], start: "inbox" | "chats") {
  const held = sampleHome({ conversation });
  const draw = (now: Shown) => (
    <Phone shown={now} home={held} unlock={sampleUnlock} settleMs={0} start={start} />
  );
  const { rerender, unmount } = render(draw(shown));
  // The clock may be a test's own, so typing waits on nothing.
  const user = userEvent.setup({ delay: null });
  return {
    show: (now: Shown) => rerender(draw(now)),
    close: unmount,
    open: (name: RegExp) => user.click(screen.getByRole("row", { name })),
    leave: () => user.click(screen.getByRole("button", { name: /^Back to/ })),
    press: (name: string) => user.click(screen.getByRole("button", { name })),
  };
}

/** How many messages are drawn now, with nothing waited for. */
const drawnNow = () => {
  const list = screen.queryByRole("list", { name: "Messages" });
  if (list === null) return 0;
  return within(list)
    .getAllByRole("listitem")
    .filter((one) => one.parentElement === list).length;
};
const untilDrawn = (text: string) => screen.findByText(text);

/** Order page read once on `phone`, then left. */
async function readOnce(on: ReturnType<typeof phone>, text: string) {
  await on.open(/^Order page/);
  await untilDrawn(text);
  await on.leave();
}

describe("a chat opened again on a phone", () => {
  it("draws what was read before at once, with no read answered yet", async () => {
    const { now, read } = homeOf([answered(1, "The link is there.")]);
    const on = phone(RUNNING, read, "chats");
    await readOnce(on, "The link is there.");
    now.answer = never;
    await on.open(/^Order page/);
    expect(screen.getByText("The link is there.")).toBeInTheDocument();
    expect(screen.queryByText("Reading the conversation")).toBeNull();
  });

  it("is put right by the read behind it: what is new, changed or gone since", async () => {
    const { now, read } = homeOf([answered(1, "First."), answered(2, "The key is abc.")]);
    const on = phone(RUNNING, read, "chats");
    await readOnce(on, "The key is abc.");
    const { waits, answer } = byHand();
    now.answer = answer;
    await on.open(/^Order page/);
    // The old words stay until the new page is there.
    expect(screen.getByText("The key is abc.")).toBeInTheDocument();
    await act(async () =>
      waits[0].answer(page([answered(2, "The key is ***."), answered(3, "New.")])),
    );
    expect(screen.getByText("The key is ***.")).toBeInTheDocument();
    expect(screen.getByText("New.")).toBeInTheDocument();
    expect(screen.queryByText("The key is abc.")).toBeNull();
    expect(screen.queryByText("First.")).toBeNull();
    // The whole newest page is asked for, not only what came after the entries held.
    expect(read).toHaveBeenLastCalledWith(ORDER_PAGE);
  });

  it("says it is still reading what is new, where the answer is slow", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { now, read } = homeOf([answered(1, "Kept.")]);
    const on = phone(RUNNING, read, "chats");
    await readOnce(on, "Kept.");
    const { waits, answer } = byHand();
    now.answer = answer;
    await on.open(/^Order page/);
    // Most are answered before this: nothing is said of them.
    await act(() => vi.advanceTimersByTimeAsync(500));
    expect(waits).toHaveLength(1);
    expect(screen.queryByText("Reading newer messages…")).toBeNull();
    await act(() => vi.advanceTimersByTimeAsync(1_500));
    expect(screen.getByText("Reading newer messages…")).toBeInTheDocument();
    await act(async () => waits[0].answer(page([answered(1, "Kept.")])));
    expect(screen.queryByText("Reading newer messages…")).toBeNull();
    expect(screen.getByText("Kept.")).toBeInTheDocument();
  });

  it("keeps the old words, and says so, where the read behind them fails", async () => {
    const { now, read } = homeOf([answered(1, "Kept.")]);
    const on = phone(RUNNING, read, "chats");
    await readOnce(on, "Kept.");
    now.answer = () => Promise.reject(new Error("lost"));
    await on.open(/^Order page/);
    await screen.findByText(/^Newer messages couldn't be read/);
    expect(screen.getByText("Kept.")).toBeInTheDocument();
  });

  it("shows them out of reach, says they are not live, and reads once it is back", async () => {
    const { now, read } = homeOf([answered(1, "Kept.")]);
    const on = phone(RUNNING, read, "chats");
    await readOnce(on, "Kept.");
    on.show({ ...RUNNING, reached: false });
    const reads = read.mock.calls.length;
    await on.open(/^Order page/);
    expect(screen.getByText("Kept.")).toBeInTheDocument();
    expect(screen.getByText(/This is the chat as it last was/)).toBeInTheDocument();
    expect(read).toHaveBeenCalledTimes(reads);
    now.talk = [answered(1, "Kept."), answered(2, "Said meanwhile.")];
    on.show(RUNNING);
    await untilDrawn("Said meanwhile.");
  });

  it("reads earlier messages from where the newest page now begins", async () => {
    const { now, read } = homeOf(longTalk(40));
    const on = phone(RUNNING, read, "chats");
    await on.open(/^Order page/);
    await waitFor(() => expect(drawnNow()).toBe(50));
    await on.leave();
    const first = byHand();
    now.answer = first.answer;
    await on.open(/^Order page/);
    await on.press("Show earlier messages");
    now.answer = undefined;
    now.talk = longTalk(41);
    const newest = await pagesOf(() => longTalk(41))(ORDER_PAGE);
    await act(async () => first.waits[0].answer(newest));
    await waitFor(() => expect(drawnNow()).toBe(100));
    expect(read).toHaveBeenLastCalledWith(ORDER_PAGE, { before: 74 });
  });
});

describe("what a phone forgets of its conversations", () => {
  /** Order page read, left and seen to be kept, then what `then` does, then opened with no read
   *  answered. */
  async function openedAfter(
    then: (on: ReturnType<typeof phone>, now: ReturnType<typeof homeOf>["now"]) => unknown,
  ) {
    const { now, read } = homeOf([answered(1, "Read before.")]);
    const on = phone(RUNNING, read, "chats");
    await readOnce(on, "Read before.");
    now.answer = never;
    await on.open(/^Order page/);
    expect(screen.getByText("Read before.")).toBeInTheDocument();
    await on.leave();
    now.answer = undefined;
    await then(on, now);
    now.answer = never;
    await on.open(/^Order page/);
    return { on, now };
  }
  const isForgotten = () => {
    expect(screen.queryByText("Read before.")).toBeNull();
    expect(screen.getByText("Reading the conversation")).toBeInTheDocument();
  };

  it("forgets all of it when it is shown another computer", async () => {
    await openedAfter((on) => {
      on.show(shownWith({ home: "01J9HME0000000000000000002" }));
      on.show(RUNNING);
    });
    isForgotten();
  });

  it("forgets a run that is no longer in the snapshot", async () => {
    await openedAfter((on) => {
      on.show(moved({ run: "r5" }));
      on.show(RUNNING);
    });
    isForgotten();
  });

  it("forgets a chat that is no longer in the snapshot", async () => {
    await openedAfter((on) => {
      on.show(shownWith({ chats: [] }));
      on.show(RUNNING);
    });
    isForgotten();
  });

  it("forgets a chat the home will not have read, and shows none of it", async () => {
    await openedAfter(async (on, now) => {
      now.answer = () => Promise.resolve({ masked: false });
      await on.open(/^Order page/);
      await screen.findByText("The conversation can't be shown on a phone");
      expect(screen.queryByText("Read before.")).toBeNull();
      await on.leave();
    });
    isForgotten();
  });

  it("forgets a chat the home will not have read, where it was left before the answer", async () => {
    await openedAfter(async (on, now) => {
      const { waits, answer } = byHand();
      now.answer = answer;
      await on.open(/^Order page/);
      expect(waits).toHaveLength(1);
      await on.leave();
      await act(async () => waits[0].answer({ masked: false }));
    });
    isForgotten();
  });

  it("draws an entry the home now withholds as not shown, in place of its words", async () => {
    await openedAfter(async (on, now) => {
      now.talk = [{ ...answered(1, ""), kind: { withheld: {} } }];
      await on.open(/^Order page/);
      await screen.findByText("Not shown on a phone");
      await on.leave();
    });
    expect(screen.queryByText("Read before.")).toBeNull();
    expect(screen.getByText("Not shown on a phone")).toBeInTheDocument();
  });

  it("keeps the chats not on screen for ten minutes out of reach, and no longer", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { on } = await openedAfter(async (on) => {
      on.show({ ...RUNNING, reached: false });
      await act(() => vi.advanceTimersByTimeAsync(9 * MINUTE));
    });
    expect(screen.getByText("Read before.")).toBeInTheDocument();
    // The one on screen stays as it is, and goes once it is left.
    await act(() => vi.advanceTimersByTimeAsync(2 * MINUTE));
    expect(screen.getByText("Read before.")).toBeInTheDocument();
    await on.leave();
    await on.open(/^Order page/);
    isForgotten();
  });

  it("keeps no more of a chat that stayed on screen meanwhile, until its newest page is read whole", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { now, read } = homeOf([answered(1, "Read before.")]);
    const on = phone(RUNNING, read, "chats");
    await on.open(/^Order page/);
    await untilDrawn("Read before.");
    on.show({ ...RUNNING, reached: false });
    await act(() => vi.advanceTimersByTimeAsync(11 * MINUTE));
    now.talk = [answered(1, "Read before."), answered(2, "Said since.")];
    on.show(RUNNING);
    await untilDrawn("Said since.");
    // Only what is new was read, and it is drawn under what was there.
    expect(read).toHaveBeenCalledWith(ORDER_PAGE, { after: 1 });
    expect(screen.getByText("Read before.")).toBeInTheDocument();
    await on.leave();
    now.answer = never;
    await on.open(/^Order page/);
    isForgotten();
    await on.leave();
    now.answer = undefined;
    await readOnce(on, "Said since.");
    now.answer = never;
    await on.open(/^Order page/);
    expect(screen.getByText("Read before.")).toBeInTheDocument();
  });

  it("keeps no more of a chat drawn from memory, where the first read once back fails", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { now, read } = homeOf([answered(1, "Read before.")]);
    const on = phone(RUNNING, read, "chats");
    await readOnce(on, "Read before.");
    on.show({ ...RUNNING, reached: false });
    await on.open(/^Order page/);
    await act(() => vi.advanceTimersByTimeAsync(11 * MINUTE));
    expect(screen.getByText("Read before.")).toBeInTheDocument();
    now.answer = () => Promise.reject(new Error("lost"));
    on.show(RUNNING);
    await screen.findByText(/^Newer messages couldn't be read/);
    await on.leave();
    now.answer = never;
    await on.open(/^Order page/);
    isForgotten();
  });

  it.each([
    ["forgets", 11],
    ["keeps", 9],
  ])("%s what it read, where the app was away for %i minutes", async (does, minutes) => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const sees = vi.spyOn(document, "visibilityState", "get");
    await openedAfter(() => {
      const turns = (to: DocumentVisibilityState) => {
        sees.mockReturnValue(to);
        act(() => void document.dispatchEvent(new Event("visibilitychange")));
      };
      turns("hidden");
      // No timer runs in an app that is put away: only the clock moves.
      vi.setSystemTime(Date.now() + minutes * MINUTE);
      turns("visible");
    });
    if (does === "forgets") isForgotten();
    else expect(screen.getByText("Read before.")).toBeInTheDocument();
  });

  it("forgets all of it with the layout, as when the pairing is removed", async () => {
    const { now, read } = homeOf([answered(1, "Read before.")]);
    const on = phone(RUNNING, read, "chats");
    await readOnce(on, "Read before.");
    on.close();
    now.answer = never;
    await phone(RUNNING, read, "chats").open(/^Order page/);
    isForgotten();
  });

  it("keeps the newest page of a chat it read further back, and the way to the rest", async () => {
    const { now, read } = homeOf(longTalk(40));
    const on = phone(RUNNING, read, "chats");
    await on.open(/^Order page/);
    await waitFor(() => expect(drawnNow()).toBe(50));
    await on.press("Show earlier messages");
    await waitFor(() => expect(drawnNow()).toBe(100));
    await on.leave();
    now.answer = never;
    await on.open(/^Order page/);
    expect(drawnNow()).toBe(50);
    expect(screen.getByRole("button", { name: "Show earlier messages" })).toBeInTheDocument();
  });

  it("keeps less than a page of a chat whose messages are long", async () => {
    const long = Array.from({ length: 30 }, (_, n) => answered(n + 1, "word ".repeat(1_600)));
    const { now, read } = homeOf(long);
    const on = phone(RUNNING, read, "chats");
    await on.open(/^Order page/);
    await waitFor(() => expect(drawnNow()).toBe(30));
    await on.leave();
    now.answer = never;
    await on.open(/^Order page/);
    expect(drawnNow()).toBeGreaterThan(0);
    expect(drawnNow()).toBeLessThan(10);
  });

  it("keeps nothing of a chat whose newest message alone is too long to keep", async () => {
    const long = "word ".repeat(14_000);
    expect(long.length).toBeGreaterThan(65_536);
    const { now, read } = homeOf([answered(1, "Read before."), answered(2, long)]);
    const on = phone(RUNNING, read, "chats");
    await on.open(/^Order page/);
    await waitFor(() => expect(drawnNow()).toBe(2));
    await on.leave();
    now.answer = never;
    await on.open(/^Order page/);
    expect(screen.queryByText("Nothing to show yet")).toBeNull();
    isForgotten();
  });

  it("keeps twenty chats, and lets go of the one opened longest ago", async () => {
    const chats = Array.from({ length: 21 }, (_, n): Chat => ({
      chat: `chat-${n + 1}`,
      project: "shop",
      run: "r1",
      state: "running",
      name: `Chat number ${n + 1}.`,
    }));
    const { now, read } = homeOf([answered(1, "Read before.")]);
    const on = phone(shownWith({ chats, projects: undefined }), read, "chats");
    const visit = async (n: number) => {
      await on.open(new RegExp(`^Chat number ${n}\\.`));
      await untilDrawn("Read before.");
      await on.leave();
    };
    for (let n = 1; n <= 20; n += 1) await visit(n);
    // The first is opened again, so the second is the one opened longest ago.
    await visit(1);
    await visit(21);
    now.answer = never;
    await on.open(/^Chat number 1\./);
    expect(screen.getByText("Read before.")).toBeInTheDocument();
    await on.leave();
    await on.open(/^Chat number 2\./);
    isForgotten();
  }, 30_000);
});

describe("what the Inbox reads ahead", () => {
  const finished = (...chats: Finished[]) => shownWith({ finished: chats });

  it("opens a finished chat at once the first time, on the page its row was read from", async () => {
    const { now, read } = homeOf(FOOTER_TALK);
    const on = phone(finished({ chat: FOOTER, at: NOW - 60 }), read, "inbox");
    await screen.findByRole("row", { name: /The footer links are fixed/ });
    now.answer = never;
    await on.open(/^Footer links/);
    expect(drawnNow()).toBe(FOOTER_TALK.length);
  });

  it("waits while the chat that is open is read, so one read is always left", async () => {
    const { waits, answer } = byHand();
    const on = phone(
      finished({ chat: FOOTER, at: NOW - 60 }, { chat: PRICE_IMPORT, at: NOW - 90 }),
      answer,
      "inbox",
    );
    await waitFor(() => expect(waits.map((one) => one.chat)).toEqual([FOOTER]));
    await on.open(/^Footer links/);
    await waitFor(() => expect(waits).toHaveLength(2));
    // The read ahead ends, and the next one gives way to the chat still being read.
    await act(async () => waits[0].answer(page(FOOTER_TALK)));
    expect(waits.map((one) => one.chat)).toEqual([FOOTER, FOOTER]);
    await act(async () => waits[1].answer(page(FOOTER_TALK)));
    await waitFor(() =>
      expect(waits.map((one) => one.chat)).toEqual([FOOTER, FOOTER, PRICE_IMPORT]),
    );
  });

  it("never puts an older page in place of what the open chat read since", async () => {
    const { waits, answer } = byHand();
    const on = phone(finished({ chat: FOOTER, at: NOW - 60 }), answer, "inbox");
    await waitFor(() => expect(waits).toHaveLength(1));
    await on.open(/^Footer links/);
    await waitFor(() => expect(waits).toHaveLength(2));
    await act(async () => waits[1].answer(page([answered(1, "The later page.")])));
    await act(async () => waits[0].answer(page([answered(1, "The earlier page.")])));
    await on.leave();
    await on.open(/^Footer links/);
    expect(screen.getByText("The later page.")).toBeInTheDocument();
  });

  it("keeps no page read ahead of a chat the home has since not let be read", async () => {
    const { waits, answer } = byHand();
    const on = phone(finished({ chat: FOOTER, at: NOW - 60 }), answer, "inbox");
    await waitFor(() => expect(waits).toHaveLength(1));
    await on.open(/^Footer links/);
    await waitFor(() => expect(waits).toHaveLength(2));
    await act(async () => waits[1].answer({ masked: false }));
    expect(screen.getByText("The conversation can't be shown on a phone")).toBeInTheDocument();
    await act(async () => waits[0].answer(page(FOOTER_TALK)));
    await on.leave();
    await on.open(/^Footer links/);
    expect(drawnNow()).toBe(0);
    expect(screen.getByText("Reading the conversation")).toBeInTheDocument();
  });

  it("keeps no page asked for before ten minutes out of reach, and answered after", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { waits, answer } = byHand();
    const shown = finished({ chat: FOOTER, at: NOW - 60 });
    const on = phone(shown, answer, "inbox");
    await waitFor(() => expect(waits).toHaveLength(1));
    on.show({ ...shown, reached: false });
    await act(() => vi.advanceTimersByTimeAsync(11 * MINUTE));
    on.show(shown);
    await act(async () => waits[0].answer(page(FOOTER_TALK)));
    await on.open(/^Footer links/);
    expect(drawnNow()).toBe(0);
    expect(screen.getByText("Reading the conversation")).toBeInTheDocument();
  });
});
