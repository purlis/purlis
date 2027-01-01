// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** A chat's conversation as a phone follows it (#10351, `docs/phone-follow.md`), over a stand-in
 *  home: what each batch does to what is held, what an older page that crosses one does, and when
 *  the phone reads by page after all. */
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Conversation, Entry, FollowSaid, Home, PageOf, Read, Shown } from "./home";
import { lastIn } from "./lastSaid";
import { Phone } from "./Phone";
import { FOOTER_TALK, NOW, pagesOf, RUNNING, sampleHome, sampleUnlock } from "./sample";
import type { Kept } from "./memory";
import { follow, type Talk } from "./talk";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const said = (id: number, text = `entry ${id}`): Entry => ({
  id,
  at: NOW,
  kind: { answered: { text } },
});
const start = (epoch: string, count: number, entries: Entry[], earlier?: number): FollowSaid => ({
  is: "start",
  cursor: { epoch, count },
  entries,
  from_start: true,
  ...(earlier === undefined ? {} : { earlier }),
});
const moved = (epoch: string, count: number, entries: Entry[] = []): FollowSaid => ({
  is: "moved",
  cursor: { epoch, count },
  entries,
});
const page = (
  epoch: string,
  count: number,
  entries: Entry[],
  earlier?: number,
): Read<Conversation> => ({
  masked: true,
  shown: {
    entries,
    from_start: true,
    cursor: { epoch, count },
    ...(earlier === undefined ? {} : { earlier }),
  },
});

/** A follow of a home whose follows and reads are answered by hand. */
function followed({ top, kept }: { top?: number; kept?: Kept } = {}) {
  let talk: Talk = kept === undefined ? { is: "reading" } : { is: "shown", ...kept };
  const drawn: Talk[] = [];
  const opened: { since?: { epoch: string; count: number }; isLeft: boolean }[] = [];
  const tells: ((one: FollowSaid) => void)[] = [];
  const reads: { page?: PageOf; answer: (got: Read<Conversation>) => void }[] = [];
  const following = follow(
    (of) => new Promise((answer) => reads.push({ page: of, answer })),
    (to) => {
      talk = to;
      drawn.push(to);
    },
    () => false,
    kept,
    {
      opens: (since, told) => {
        const one = { since, isLeft: false };
        opened.push(one);
        tells.push(told);
        return () => {
          one.isLeft = true;
        };
      },
      top: () => top,
    },
  );
  following.open();
  const shown = () => {
    if (talk.is !== "shown") throw new Error(`not shown: ${talk.is}`);
    return talk;
  };
  const read = async (n: number) => {
    await vi.waitFor(() => expect(reads.length).toBeGreaterThan(n));
    return reads[n];
  };
  return {
    following,
    drawn,
    opened,
    reads,
    read,
    says: (one: FollowSaid) => tells.at(-1)?.(one),
    /** What the `n`th follow says, whether or not another took its place. */
    saysOn: (n: number, one: FollowSaid) => tells[n](one),
    is: () => talk,
    shown,
    texts: () =>
      shown().entries.map(({ kind }) => ("answered" in kind ? kind.answered.text : "other")),
  };
}

describe("a followed conversation", () => {
  it("draws the newest page and then each entry as it comes, and reads nothing", () => {
    const phone = followed();
    phone.says(start("a", 2, [said(1), said(2)]));
    phone.says(moved("a", 4, [said(2, "changed"), said(3)]));
    phone.following.refresh(true, true);
    phone.following.poll();
    expect(phone.texts()).toEqual(["entry 1", "changed", "entry 3"]);
    expect(phone.reads).toEqual([]);
    expect(phone.opened).toEqual([{ since: undefined, isLeft: false }]);
  });

  it("puts a new start in place of everything held", () => {
    const phone = followed();
    phone.says(start("a", 2, [said(1, "a value"), said(2)]));
    phone.says(start("b", 2, [said(2, "***")]));
    expect(phone.texts()).toEqual(["***"]);
  });

  it("keeps what it holds until the start that takes its place, and none once it is withheld", () => {
    const phone = followed();
    phone.says(start("a", 1, [said(1)]));
    phone.says({ is: "withheld", waits: true });
    expect(phone.is()).toEqual({ is: "withheld", waits: true });
    phone.says({ is: "withheld" });
    expect(phone.is()).toEqual({ is: "withheld" });
    phone.says(start("b", 1, [said(1, "***")]));
    expect(phone.texts()).toEqual(["***"]);
  });

  it.each(["the page first", "the batch first"])(
    "gives the same conversation where a page and a batch cross: %s",
    async (order) => {
      const phone = followed();
      phone.says(start("a", 6, [said(5), said(6)], 5));
      phone.following.older();
      const { page: of, answer } = await phone.read(0);
      expect(of).toEqual({ before: 5 });
      // Taken before entry 3 changed.
      const answers = async () => {
        answer(page("a", 6, [said(3), said(4)], 3));
        await vi.waitFor(() => expect(phone.shown().earlier).toBe(3));
      };
      const moves = () => phone.says(moved("a", 8, [said(3, "changed"), said(7)]));
      if (order === "the page first") {
        await answers();
        moves();
      } else {
        moves();
        // It is of a page not read yet, so it is not drawn with a gap under it.
        expect(phone.texts()).toEqual(["entry 5", "entry 6", "entry 7"]);
        await answers();
      }
      expect(phone.texts()).toEqual(["changed", "entry 4", "entry 5", "entry 6", "entry 7"]);
    },
  );

  it("takes a page read later over what had moved in it before", async () => {
    const phone = followed();
    phone.says(start("a", 6, [said(5)], 5));
    phone.says(moved("a", 7, [said(4, "changed")]));
    phone.following.older();
    (await phone.read(0)).answer(page("a", 9, [said(4, "changed again")]));
    await vi.waitFor(() => expect(phone.texts()).toEqual(["changed again", "entry 5"]));
  });

  it("drops an older page of another epoch and asks for it again", async () => {
    const phone = followed();
    phone.says(start("a", 6, [said(5, "a value")], 5));
    phone.following.older();
    const first = await phone.read(0);
    phone.says(start("b", 6, [said(5, "***")], 5));
    first.answer(page("a", 6, [said(4, "a value")]));
    const second = await phone.read(1);
    expect(second.page).toEqual({ before: 5 });
    expect(phone.texts()).toEqual(["***"]);
    second.answer(page("b", 6, [said(4, "***")]));
    await vi.waitFor(() => expect(phone.texts()).toEqual(["***", "***"]));
    expect(phone.shown().older).toBeUndefined();
  });

  it("says an older page couldn't be read where each is of another epoch", async () => {
    const phone = followed();
    phone.says(start("a", 6, [said(5)], 5));
    phone.following.older();
    for (let n = 0; n < 3; n += 1) (await phone.read(n)).answer(page("b", 6, [said(4)]));
    await vi.waitFor(() => expect(phone.shown().older).toBe("failed"));
    expect(phone.reads).toHaveLength(3);
    expect(phone.texts()).toEqual(["entry 5"]);
  });

  it("reads back to the entry at the top of the view after a new start", async () => {
    const phone = followed({ top: 3 });
    phone.says(start("a", 9, [said(1), said(2), said(3), said(8), said(9)]));
    phone.says(start("b", 9, [said(8), said(9)], 8));
    expect(phone.shown().place).toBe(3);
    const first = await phone.read(0);
    expect(first.page).toEqual({ before: 8 });
    first.answer(page("b", 9, [said(6), said(7)], 6));
    const second = await phone.read(1);
    // What comes meanwhile does not end the way back.
    phone.says(moved("b", 10, [said(10)]));
    expect(phone.shown().place).toBe(3);
    second.answer(page("b", 9, [said(3), said(4), said(5)], 3));
    await vi.waitFor(() => expect(phone.shown().entries[0].id).toBe(3));
    expect(phone.shown().place).toBe(3);
    phone.says(moved("b", 11, [said(11)]));
    expect(phone.shown().place).toBeUndefined();
    expect(phone.reads).toHaveLength(2);
  });

  it("reads no page back after a new start where the person was at the newest", () => {
    const phone = followed();
    phone.says(start("a", 2, [said(1), said(2)]));
    phone.says(start("b", 2, [said(2)], 2));
    expect(phone.shown().place).toBeUndefined();
    expect(phone.reads).toEqual([]);
  });

  it("goes on from its cursor where it was followed no more for a while", () => {
    const phone = followed();
    phone.says(start("a", 2, [said(1)]));
    phone.says(moved("a", 5));
    phone.following.close();
    phone.following.open();
    expect(phone.opened).toEqual([
      { since: undefined, isLeft: true },
      { since: { epoch: "a", count: 5 }, isLeft: false },
    ]);
    phone.says(moved("a", 6, [said(2)]));
    expect(phone.texts()).toEqual(["entry 1", "entry 2"]);
  });

  it("asks for the newest page where a batch is of nothing it holds", () => {
    const phone = followed();
    phone.says(start("a", 2, [said(1)]));
    phone.says(moved("b", 3, [said(2)]));
    expect(phone.opened.map((one) => one.since)).toEqual([undefined, undefined]);
    expect(phone.opened[0].isLeft).toBe(true);
    expect(phone.texts()).toEqual(["entry 1"]);
  });

  it("is said to be as it last was from a lost link to the first answer on the next", () => {
    const phone = followed();
    phone.says(start("a", 2, [said(1)]));
    phone.following.away();
    expect(phone.shown().isBehind).toBe(true);
    phone.says(moved("a", 2));
    expect(phone.shown().isBehind).toBeUndefined();
  });

  it("is read by page once it can't be followed, from the page it held on", async () => {
    const phone = followed();
    phone.says(start("a", 2, [said(1)]));
    phone.says({ is: "refused" });
    expect(phone.texts()).toEqual(["entry 1"]);
    expect(phone.shown().isBehind).toBe(true);
    const newer = await phone.read(0);
    expect(newer.page).toEqual({ after: 1 });
    newer.answer(page("a", 3, []));
    await vi.waitFor(() => expect(phone.reads.length > 1 || !phone.shown().isBehind).toBe(true));
    // The next link may do better.
    phone.following.open();
    expect(phone.opened).toHaveLength(2);
    expect(phone.opened[1].since).toBeUndefined();
  });

  it("says a chat has ended after its last words, which stay", () => {
    const phone = followed();
    phone.says(start("a", 1, [said(1)]));
    phone.says(moved("a", 2, [said(2, "the last")]));
    phone.says({ is: "gone" });
    expect(phone.texts()).toEqual(["entry 1", "the last"]);
    expect(phone.shown().newer).toBe("over");
    phone.following.open();
    expect(phone.opened).toHaveLength(1);
  });

  it("lets go of what it holds where the home says so, unless it is followed", () => {
    const phone = followed();
    phone.says(start("a", 1, [said(1, "a value")]));
    phone.following.forget();
    expect(phone.texts()).toEqual(["a value"]);
    phone.following.close();
    phone.following.forget();
    expect(phone.is()).toEqual({ is: "reading" });
    phone.following.open();
    expect(phone.opened.at(-1)?.since).toBeUndefined();
  });
});

describe("a followed conversation the home says to let go of", () => {
  /** A followed chat, told to let go of what is kept while its words are drawn. */
  const toldToForget = (kept?: Kept) => {
    const phone = followed({ kept });
    if (kept === undefined) phone.says(start("a", 1, [said(1, "as it was")]));
    phone.following.forget();
    // The start that takes their place is yet to come.
    expect(phone.shown().entries.length).toBeGreaterThan(0);
    return phone;
  };

  it("holds none of its words once the chat is gone with no new start", () => {
    const phone = toldToForget();
    phone.says({ is: "gone" });
    expect(phone.is()).toEqual({ is: "ended" });
  });

  it("holds none of what memory kept once the chat is gone with no new start", () => {
    const phone = toldToForget({ entries: [said(3), said(4)], fromStart: true });
    phone.says({ is: "gone" });
    expect(phone.is()).toEqual({ is: "ended" });
  });

  it("holds none of its words where it can't be followed, and is read whole", async () => {
    const phone = toldToForget();
    phone.says({ is: "refused" });
    expect(phone.is()).toEqual({ is: "reading" });
    const { page: of, answer } = await phone.read(0);
    expect(of).toBeUndefined();
    answer(page("b", 1, [said(1, "as it is")]));
    await vi.waitFor(() => expect(phone.texts()).toEqual(["as it is"]));
  });

  it("holds none of its words where the follow ends with no answer", () => {
    const phone = toldToForget();
    phone.says({ is: "ended" });
    expect(phone.is()).toEqual({ is: "failed" });
  });

  it("still lets go of them where it was followed no more for a while", () => {
    const phone = toldToForget();
    phone.following.close();
    expect(phone.is()).toEqual({ is: "reading" });
    phone.following.open();
    phone.says({ is: "gone" });
    expect(phone.is()).toEqual({ is: "ended" });
  });

  it("still lets go of them after a batch that puts only some entries right", () => {
    const phone = toldToForget();
    phone.says(moved("a", 2, [said(2)]));
    phone.says({ is: "gone" });
    expect(phone.is()).toEqual({ is: "ended" });
  });

  it("is followed afresh, from nothing held", () => {
    const phone = toldToForget();
    expect(phone.opened).toEqual([
      { since: undefined, isLeft: true },
      { since: undefined, isLeft: false },
    ]);
  });

  it("holds none of a start that was made before and came after, once the chat is gone", () => {
    const phone = toldToForget();
    phone.saysOn(0, start("b", 2, [said(1, "made before")]));
    phone.says({ is: "gone" });
    expect(phone.is()).toEqual({ is: "ended" });
  });

  it("is followed afresh once in two seconds, however often it is told to let go", () => {
    vi.useFakeTimers();
    const phone = toldToForget();
    phone.following.forget();
    phone.following.forget();
    expect(phone.opened).toHaveLength(2);
    // Of a follow asked for before the last word: it is drawn, and not yet to be kept.
    phone.says(start("b", 1, [said(1, "masked in part")]));
    expect(phone.texts()).toEqual(["masked in part"]);
    vi.advanceTimersByTime(2_000);
    expect(phone.opened).toHaveLength(3);
    phone.says(start("c", 1, [said(1, "as it is")]));
    phone.says({ is: "gone" });
    expect(phone.texts()).toEqual(["as it is"]);
  });

  it("holds none of its words once the link is lost before the new start", () => {
    const phone = toldToForget();
    phone.following.away();
    expect(phone.is()).toEqual({ is: "failed" });
    // The next link alone brings nothing back.
    phone.following.open();
    expect(phone.is()).toEqual({ is: "failed" });
    phone.says(start("b", 1, [said(1, "as it is")]));
    expect(phone.texts()).toEqual(["as it is"]);
  });

  it("holds none of its words where it is told so while the link is lost", () => {
    const phone = followed();
    phone.says(start("a", 1, [said(1, "as it was")]));
    phone.following.away();
    expect(phone.texts()).toEqual(["as it was"]);
    phone.following.forget();
    expect(phone.is()).toEqual({ is: "failed" });
  });

  it("draws no older page that was asked for before, and reads it again after the start", async () => {
    const phone = followed();
    phone.says(start("a", 6, [said(5, "as it was")], 5));
    phone.following.older();
    const before = await phone.read(0);
    expect(before.page).toEqual({ before: 5 });
    phone.following.forget();
    before.answer(page("a", 6, [said(4, "made before")], 4));
    // Long enough for an answer to be drawn.
    await new Promise((done) => setTimeout(done, 20));
    expect(phone.texts()).toEqual(["as it was"]);
    phone.says(start("b", 6, [said(5, "as it is")], 5));
    const again = await phone.read(1);
    expect(again.page).toEqual({ before: 5 });
    again.answer(page("b", 6, [said(4, "read since")], 4));
    await vi.waitFor(() => expect(phone.texts()).toEqual(["read since", "as it is"]));
    expect(phone.shown().older).toBeUndefined();
  });

  it("keeps the words of a start that came since, once the chat is gone", () => {
    const phone = toldToForget();
    phone.says(start("b", 1, [said(1, "as it is")]));
    phone.says({ is: "gone" });
    expect(phone.texts()).toEqual(["as it is"]);
    expect(phone.shown().newer).toBe("over");
  });
});

describe("a conversation read by page", () => {
  it("holds none of its words once the home will not have the chat read", async () => {
    const phone = followed();
    phone.says(start("a", 1, [said(1)]));
    phone.says({ is: "refused" });
    const { page: of, answer } = await phone.read(0);
    expect(of).toEqual({ after: 1 });
    expect(phone.texts()).toEqual(["entry 1"]);
    answer({ masked: false });
    await vi.waitFor(() => expect(phone.is()).toEqual({ is: "withheld" }));
  });

  it("draws no page that was asked for before the home said to let go, and is read whole", async () => {
    const phone = followed();
    phone.says({ is: "refused" });
    const before = await phone.read(0);
    expect(before.page).toBeUndefined();
    phone.following.forget();
    before.answer(page("a", 1, [said(1, "made before")]));
    const whole = await phone.read(1);
    expect(whole.page).toBeUndefined();
    whole.answer(page("b", 1, [said(1, "as it is")]));
    await vi.waitFor(() => expect(phone.texts()).toEqual(["as it is"]));
    const drawn = phone.drawn.flatMap((one) => (one.is === "shown" ? one.entries : []));
    expect(drawn).toEqual([said(1, "as it is")]);
  });

  it("lets go of a message that was taken back, and keeps one that still waits", async () => {
    const sent = (id: number): Entry => ({
      id,
      at: NOW,
      kind: { sent: { text: `message ${id}`, by: "phone", state: "waiting" } },
    });
    const phone = followed();
    phone.says(start("a", 1, [said(1), sent(2), said(3), sent(4)]));
    phone.says({ is: "refused" });
    (await phone.read(0)).answer(page("b", 1, []));
    const open = await phone.read(1);
    expect(open.page).toEqual({ after: 1 });
    open.answer(page("b", 1, [said(3), sent(4)]));
    await vi.waitFor(() => expect(phone.shown().entries.map(({ id }) => id)).toEqual([1, 3, 4]));
  });
});

describe("a conversation whose older page the home will not have read", () => {
  it("holds none of its words where it is followed, and draws the start that comes", async () => {
    const phone = followed();
    phone.says(start("a", 6, [said(5)], 5));
    phone.following.older();
    const { page: of, answer } = await phone.read(0);
    expect(of).toEqual({ before: 5 });
    answer({ masked: false });
    await vi.waitFor(() => expect(phone.is()).toEqual({ is: "withheld" }));
    // What moved is of nothing held, so the newest page is asked for.
    phone.says(moved("a", 7, [said(6)]));
    expect(phone.opened.at(-1)?.since).toBeUndefined();
    expect(phone.opened).toHaveLength(2);
    phone.says(start("a", 7, [said(5), said(6)], 5));
    expect(phone.texts()).toEqual(["entry 5", "entry 6"]);
  });

  it("holds none of its words where it is read by page", async () => {
    const phone = followed();
    phone.says({ is: "refused" });
    (await phone.read(0)).answer(page("a", 6, [said(5)], 5));
    await vi.waitFor(() => expect(phone.texts()).toEqual(["entry 5"]));
    phone.following.older();
    const { page: of, answer } = await phone.read(1);
    expect(of).toEqual({ before: 5 });
    answer({ masked: false });
    await vi.waitFor(() => expect(phone.is()).toEqual({ is: "withheld" }));
  });

  it("keeps its words where that page alone is too large to send", async () => {
    const phone = followed();
    phone.says(start("a", 6, [said(5)], 5));
    phone.following.older();
    (await phone.read(0)).answer({ masked: false, tooLarge: true });
    await vi.waitFor(() => expect(phone.shown().older).toBe("withheld"));
    expect(phone.texts()).toEqual(["entry 5"]);
  });
});

const ORDER_PAGE = RUNNING.snapshot.chats.find((one) => one.name === "Order page")?.chat;
const HELD: FollowSaid = start("a", 4, [...FOOTER_TALK]);

/** The phone on Order page, with a home that is followed: what it says is said by hand. */
function phone(over: Partial<Home> = {}) {
  const asked: (PageOf | undefined)[] = [];
  const pages = pagesOf(() => FOOTER_TALK);
  const follows: { since: unknown; told: (one: FollowSaid) => void; isLeft: boolean }[] = [];
  const held = sampleHome({
    conversation: (chat, of) => {
      // The Inbox reads what a finished chat said last, whatever is open.
      if (chat === ORDER_PAGE) asked.push(of);
      return pages(chat, of);
    },
    follow: (_chat, since, told) => {
      const one = { since, told, isLeft: false };
      follows.push(one);
      return () => {
        one.isLeft = true;
      };
    },
    // What the screen shows is beside the point here.
    screen: () => () => undefined,
    ...over,
  });
  const draw = (now: Shown) => (
    <Phone shown={now} home={held} unlock={sampleUnlock} settleMs={0} start="chats" />
  );
  const { rerender } = render(draw(RUNNING));
  return {
    user: userEvent.setup({ delay: null }),
    asked,
    follows,
    says: (one: FollowSaid) => act(() => follows.at(-1)?.told(one)),
    show: (now: Shown) => rerender(draw(now)),
  };
}
const openChat = (user: ReturnType<typeof phone>["user"]) =>
  user.click(screen.getByRole("row", { name: /^Order page/ }));
const count = () => within(screen.getByRole("list", { name: "Messages" })).getAllByRole("listitem");

/** What the page's memory kept of a chat read before. */
const KEPT: Kept = { entries: [said(3), said(4)], earlier: 3, fromStart: true };

describe("a followed conversation drawn from memory", () => {
  it("stands until the start that takes its place, which is asked for whole", () => {
    const phone = followed({ kept: KEPT });
    expect(phone.opened[0].since).toBeUndefined();
    phone.says(start("a", 5, [said(4, "masked since"), said(5)], 4));
    expect(phone.texts()).toEqual(["masked since", "entry 5"]);
    expect(phone.reads).toEqual([]);
  });

  it("reads older ones only once the home has said what is newest", async () => {
    const phone = followed({ kept: KEPT });
    phone.following.older();
    await Promise.resolve();
    expect(phone.reads).toEqual([]);
    phone.says(start("a", 5, [said(4), said(5)], 4));
    const { page: of, answer } = await phone.read(0);
    expect(of).toEqual({ before: 4 });
    answer(page("a", 5, [said(2), said(3)]));
    await vi.waitFor(() => expect(phone.shown().entries).toHaveLength(4));
    expect(phone.shown().older).toBeUndefined();
  });

  it("is read whole where it can't be followed", async () => {
    const phone = followed({ kept: KEPT });
    phone.says({ is: "refused" });
    const { page: of, answer } = await phone.read(0);
    expect(of).toBeUndefined();
    answer(page("a", 5, [said(5)]));
    await vi.waitFor(() => expect(phone.texts()).toEqual(["entry 5"]));
  });

  it("says that it may lack the last words of a chat that has ended", () => {
    const phone = followed({ kept: KEPT });
    phone.says({ is: "gone" });
    expect(phone.texts()).toEqual(["entry 3", "entry 4"]);
    expect(phone.shown().newer).toBe("ended");
  });
});

describe("an open chat whose home is followed", () => {
  it("is drawn from memory when it is opened again, with all that came since it was read", async () => {
    const { user, asked, says } = phone();
    await openChat(user);
    says(HELD);
    says(moved("a", 5, [said(90, "Pushed as it was said.")]));
    await user.click(screen.getByRole("button", { name: /^Back to/ }));
    await openChat(user);
    expect(screen.getByText("Pushed as it was said.")).toBeInTheDocument();
    expect(asked).toEqual([]);
  });

  it("is not drawn from memory once the home learned a value to mask", async () => {
    const { user, says, show } = phone();
    await openChat(user);
    says(HELD);
    await user.click(screen.getByRole("button", { name: /^Back to/ }));
    show({ ...RUNNING, forgotten: 1 });
    await openChat(user);
    expect(screen.queryByRole("list", { name: "Messages" })).toBeNull();
    // What the home sends since is kept again.
    says(HELD);
    await user.click(screen.getByRole("button", { name: /^Back to/ }));
    await openChat(user);
    expect(count().length).toBeGreaterThan(0);
  });

  it("draws none of its words once it is gone after the home said to let go of them", async () => {
    const { user, says, show } = phone();
    await openChat(user);
    says(HELD);
    show({ ...RUNNING, forgotten: 1 });
    expect(count().length).toBeGreaterThan(0);
    says({ is: "gone" });
    expect(screen.queryByRole("list", { name: "Messages" })).toBeNull();
    await user.click(screen.getByRole("button", { name: /^Back to/ }));
    await openChat(user);
    expect(screen.queryByRole("list", { name: "Messages" })).toBeNull();
  });

  it("keeps nothing of a start that was made before the home said to let go", async () => {
    const { user, follows, says, show } = phone();
    await openChat(user);
    says(HELD);
    show({ ...RUNNING, forgotten: 1 });
    act(() => follows[0].told(HELD));
    await user.click(screen.getByRole("button", { name: /^Back to/ }));
    await openChat(user);
    expect(screen.queryByRole("list", { name: "Messages" })).toBeNull();
  });

  it("draws none of its words once the link is lost before the new start", async () => {
    const { user, says, show } = phone();
    await openChat(user);
    says(HELD);
    show({ ...RUNNING, forgotten: 1 });
    expect(count().length).toBeGreaterThan(0);
    show({ ...RUNNING, forgotten: 1, reached: false });
    expect(screen.queryByRole("list", { name: "Messages" })).toBeNull();
    show({ ...RUNNING, forgotten: 1 });
    expect(screen.queryByRole("list", { name: "Messages" })).toBeNull();
    says(HELD);
    expect(count().length).toBeGreaterThan(0);
  });

  it("is not drawn from memory once an older page of it is kept to the computer", async () => {
    const { user, says } = phone({
      conversation: () => Promise.resolve({ masked: false }),
    });
    await openChat(user);
    says(start("a", 4, [...FOOTER_TALK], FOOTER_TALK[0].id));
    await user.click(screen.getByRole("button", { name: "Show earlier messages" }));
    await waitFor(() => expect(screen.queryByRole("list", { name: "Messages" })).toBeNull());
    await user.click(screen.getByRole("button", { name: /^Back to/ }));
    await openChat(user);
    expect(screen.queryByRole("list", { name: "Messages" })).toBeNull();
  });

  it("is not drawn from memory once the home keeps it to itself", async () => {
    const { user, says } = phone();
    await openChat(user);
    says(HELD);
    says({ is: "withheld" });
    await user.click(screen.getByRole("button", { name: /^Back to/ }));
    await openChat(user);
    expect(screen.queryByRole("list", { name: "Messages" })).toBeNull();
  });

  it("makes no read, however long it is open and whatever moves", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { user, asked, says, show } = phone();
    await openChat(user);
    says(HELD);
    expect(count().length).toBeGreaterThan(0);
    const { chats } = RUNNING.snapshot;
    show({
      ...RUNNING,
      snapshot: { ...RUNNING.snapshot, chats: chats.map((one) => ({ ...one, turn: "t99" })) },
    });
    await act(() => vi.advanceTimersByTimeAsync(60_000));
    says(moved("a", 5, [said(90, "Pushed as it was said.")]));
    expect(screen.getByText("Pushed as it was said.")).toBeInTheDocument();
    expect(asked).toEqual([]);
  });

  it("is followed no more while another tab is shown, and gone on with on the way back", async () => {
    const { user, follows, says } = phone();
    await openChat(user);
    says(HELD);
    await user.click(screen.getByRole("tab", { name: "Screen" }));
    expect(follows[0].isLeft).toBe(true);
    await user.click(screen.getByRole("tab", { name: "Conversation" }));
    expect(follows).toHaveLength(2);
    expect(follows[1].since).toEqual({ epoch: "a", count: 4 });
    expect(screen.queryByText(/^Reading the conversation/)).toBeNull();
  });

  it("keeps its words through a lost link, with no new follow and no flash of reading", async () => {
    const { user, follows, says, show } = phone();
    await openChat(user);
    says(HELD);
    show({ ...RUNNING, reached: false });
    expect(screen.getByText(/This is the chat as it last was/)).toBeInTheDocument();
    show(RUNNING);
    expect(screen.getByText("Reading newer messages…")).toBeInTheDocument();
    says(moved("a", 4));
    expect(screen.queryByText("Reading newer messages…")).toBeNull();
    expect(count().length).toBeGreaterThan(0);
    expect(follows).toHaveLength(1);
  });

  it("hides its words after ten minutes without a link, and starts afresh on the next", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { user, follows, says, show } = phone();
    await openChat(user);
    says(HELD);
    show({ ...RUNNING, reached: false });
    await act(() => vi.advanceTimersByTimeAsync(9 * 60_000));
    expect(count().length).toBeGreaterThan(0);
    await act(() => vi.advanceTimersByTimeAsync(61_000));
    expect(screen.queryByRole("list", { name: "Messages" })).toBeNull();
    expect(follows[0].isLeft).toBe(true);
    show(RUNNING);
    await waitFor(() => expect(follows).toHaveLength(2));
    expect(follows[1].since).toBeUndefined();
  });

  it("keeps the entry at the top of the view where it was through a new start", async () => {
    // Each message is 100 px tall, in a panel 200 px tall: jsdom lays nothing out.
    const rows = () => [...document.querySelectorAll<HTMLElement>("[data-entry]")];
    const panel = () => screen.getByRole("tabpanel", { name: "Conversation" });
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
      this: HTMLElement,
    ) {
      const at = rows().indexOf(this);
      return new DOMRect(0, at < 0 ? 0 : at * 100 - panel().scrollTop, 300, at < 0 ? 200 : 100);
    });
    vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockImplementation(
      () => rows().length * 100,
    );
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(200);
    const all = Array.from({ length: 12 }, (_, n) => said(n + 1));
    // The home holds the first two no more.
    const older = vi.fn<Home["conversation"]>(() =>
      Promise.resolve(page("b", 12, all.slice(2, 9))),
    );
    const { user, says } = phone({ conversation: older });
    await openChat(user);
    says(start("a", 12, all));
    const list = panel();
    act(() => {
      list.scrollTop = 1000;
      list.dispatchEvent(new Event("scroll"));
      list.scrollTop = 430;
      list.dispatchEvent(new Event("scroll"));
    });
    says(start("b", 12, all.slice(9), 10));
    // The shorter list ends there, which is no place the person went to.
    act(() => {
      list.scrollTop = 100;
      list.dispatchEvent(new Event("scroll"));
    });
    await waitFor(() => expect(rows()).toHaveLength(10));
    expect(rows()[2].dataset.entry).toBe("5");
    expect(list.scrollTop).toBe(230);
    vi.restoreAllMocks();
  });

  it("reads by page where it can't be followed, and tries to follow on the next link", async () => {
    const { user, asked, follows, says, show } = phone();
    await openChat(user);
    says({ is: "refused" });
    await screen.findByRole("list", { name: "Messages" });
    expect(asked[0]).toBeUndefined();
    show({ ...RUNNING, reached: false });
    show(RUNNING);
    expect(follows).toHaveLength(2);
  });

  it("asks to follow again where the person tries again", async () => {
    const { user, follows, show } = phone();
    show({ ...RUNNING, reached: false });
    await openChat(user);
    await screen.findByText("The conversation couldn't be read");
    show(RUNNING);
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(follows).toHaveLength(2);
    expect(follows[0].isLeft).toBe(true);
  });
});

describe("a finished chat's row", () => {
  it("is read again once the home says to let go of what is kept", async () => {
    const answers = ["a value stands here", "masked words stand here"];
    const conversation = vi.fn<Home["conversation"]>(() =>
      Promise.resolve(page("a", 1, [{ ...said(1, answers.shift()), turn: 1 }])),
    );
    const shown: Shown = {
      ...RUNNING,
      forgotten: 1,
      snapshot: {
        ...RUNNING.snapshot,
        asks: [],
        finished: [{ chat: RUNNING.snapshot.chats[0].chat, at: NOW }],
      },
    };
    const draw = (now: Shown) => (
      <Phone shown={now} home={sampleHome({ conversation })} unlock={sampleUnlock} settleMs={0} />
    );
    const { rerender } = render(draw(shown));
    await screen.findByText("a value stands here");
    rerender(draw({ ...shown, forgotten: 2 }));
    expect(screen.queryByText("a value stands here")).toBeNull();
    await screen.findByText("masked words stand here");
  });

  it("takes what a chat said last from a page with a cursor as from one without", () => {
    expect(lastIn(page("a", 1, [{ ...said(1, "Done."), turn: 1 }]))).toEqual({
      is: "said",
      text: "Done.",
    });
  });
});
