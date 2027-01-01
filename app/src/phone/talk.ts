// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **How a phone has a chat's conversation and keeps up with it** (#9917, #10104, #10351): it follows
 * the chat while its page is open, and older pages are read as they are asked for.
 *
 * **Followed** (client protocol 1.8, `docs/phone-follow.md`):
 *
 * - The home sends the newest page, then each entry as it is said or changes. Nothing is read on a
 *   timer.
 * - **A new start takes the place of everything held.** Where the person had scrolled back, older
 *   pages are read until the entry they were at is there again.
 * - **An older page and what moved may cross**: the copy of an entry with the higher count stays, and
 *   a page of another epoch is dropped and read again.
 * - Followed no more while another tab is shown, and gone on with from the cursor on the way back.
 *
 * **Read by page** (protocol 1.5, ADR 0138), where the home, or its window, can't be followed:
 *
 * - **One read at a time, and a while between them.** The home has at most two of a phone's reads
 *   at work, and a chat at work moves many times a second.
 * - **Nothing is read while the conversation is not the tab shown**: what came is read on the way
 *   back.
 * - **What is new is read until a page has none**: a page `after` an entry is the oldest ones past
 *   it, so a chat that did much at once takes several.
 * - **An entry changes in place and keeps its id**: a message is delivered, an ask or a task ends.
 *   So each entry still open is read again, with the page it stands in, where the chat's state,
 *   its turn or its asks moved, and now and then beside.
 *
 * Either way:
 *
 * - **What was read stays** when a later read comes to nothing, which is said beside it, but for
 *   {@link useIsHidden ten minutes} without a link.
 * - **What the home said to let go of** while it is followed stands until the start that takes its
 *   place, and goes where the follow is over or the link is lost before one came. The chat is
 *   followed afresh for that start, so one made before the word never passes for it.
 * - **A page asked for before that word** is not drawn, whenever it is answered.
 * - **A chat read before is drawn at once** from the page's memory (`memory.ts`, #10350), and the
 *   home's newest page, sent or read whole behind it, takes its place: an entry may have changed,
 *   been masked anew or gone since, which what is new alone would not say.
 * - **A read that is rejected says nothing of the chat's words**, so what is drawn stays: the
 *   computer did not answer, could not read it now, or has the run no more. Where it will not have
 *   the chat read on a phone, it answers so (`masked: false`), and the words go.
 */
import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import type { ChatCursor, Conversation, Entry, FollowSaid, Home, PageOf, Read } from "./home";
import { useIsHidden } from "./hidden";
import type { Kept, TalkMemory } from "./memory";

/** How often a running chat's conversation is asked for what is new, in ms. */
const EVERY = 5_000;

/** Every which time the entries still open are read again too, where nothing else said the chat
 *  moved: it reads whole pages. */
const OPEN_EVERY = 3;

/** The least time from the end of one read to the next one the phone makes by itself, in ms. */
const APART = 1_500;

/** How often an older page of another epoch than the conversation's is asked for again. */
const MOST_TRIES = 3;
/** How long the read behind a chat drawn from memory takes before it is said, in ms: most are
 *  answered before a line about them could be read. */
const SAID_AFTER = 1_000;

/** The least time between two follows asked for because the home said to let go of what is held, in
 *  ms: it takes 60 follows a minute from a phone, and may learn many values one after another. */
const AFRESH_APART = 2_000;

/** Why something was not read: the computer did not answer, keeps it to itself, or reads it no
 *  more, since the chat has ended. */
export type NotRead = "failed" | "withheld" | "ended";

/** What a phone has of a chat's conversation. */
export type Talk =
  | { is: "reading" }
  | { is: "failed" }
  | { is: "ended" }
  | { is: "withheld"; tooLarge?: true; waits?: true }
  | {
      is: "shown";
      /** Oldest first. */
      entries: readonly Entry[];
      /** Where the home holds older ones: the id to read `before`. */
      earlier?: number;
      /** Whether the home still holds the run's first entry. */
      fromStart: boolean;
      /** How the read of older ones stands. */
      older?: "reading" | NotRead;
      /** Why what is new could not be read, where it could not: `over` is a chat that ended, all
       *  it said being here. */
      newer?: NotRead | "over";
      /** Whether the computer has yet to say that this is the chat as it is now. */
      isBehind?: true;
      /** The entry the person was at before the conversation started again, to be brought back
       *  where it was once it is held. */
      place?: number;
    };

type Shown = Extract<Talk, { is: "shown" }>;

/** What the phone has before anything was read. */
const READING: Talk = { is: "reading" };

/** What the phone has where it keeps some of the conversation from before. */
const fromMemory = (kept: Kept): Talk => ({ is: "shown", ...kept });

/** Whether an entry may still change: a message that waits, an ask or a task not ended. */
export function isOpen({ kind }: Entry): boolean {
  if ("sent" in kind) return kind.sent.state === "waiting";
  if ("ask" in kind) return kind.ask.outcome === undefined;
  return "task" in kind && kind.task.ended === undefined;
}

/** `had` with `page`'s entries, each in its place, and one read again in place of itself: `had`
 *  itself where the page says nothing new. */
export function joined(had: readonly Entry[], page: readonly Entry[]): readonly Entry[] {
  const all = new Map(had.map((one) => [one.id, one]));
  let isNew = false;
  for (const one of page) {
    const was = all.get(one.id);
    if (was !== undefined && JSON.stringify(was) === JSON.stringify(one)) continue;
    all.set(one.id, one);
    isNew = true;
  }
  return isNew ? [...all.values()].sort((a, b) => a.id - b.id) : had;
}

const newestIn = (entries: readonly Entry[]) => entries.at(-1)?.id ?? 0;

/** A chat's conversation as it is followed. */
export interface Following {
  /** Reads what is new, and with `open` each entry still open again: once the last read is a
   *  while ago, or `atOnce`. */
  refresh: (open: boolean, atOnce?: boolean) => void;
  /** Reads what is new as time passes: nothing where the last answer was that the computer keeps
   *  it to itself, or that the chat has ended, which time alone does not change. */
  poll: () => void;
  /** Reads the page before the oldest entry held. */
  older: () => void;
  /** Reads the first page again, where none was read. */
  again: () => void;
  /** Follows the conversation, from what is held: nothing where it is followed already, has
   *  ended, or can only be read. */
  open: () => void;
  /** Follows it no more, and keeps what is held to go on from, but for what is to be let go of. */
  close: () => void;
  /** The computer is not reached: what is held is said to be the chat as it last was. */
  away: () => void;
  /** Lets go of what is held. Where it is followed, it is followed afresh and stands until the
   *  start of that, and goes if the follow is over or the computer is not reached first. */
  forget: () => void;
  /** Lets go of what is held, followed or not. */
  hide: () => void;
  leave: () => void;
}

/** What a conversation that can be followed is followed with. */
export interface Stream {
  /** {@link Home.follow} of the chat. */
  opens: (since: ChatCursor | undefined, told: (said: FollowSaid) => void) => () => void;
  /** The entry the person has scrolled back to, none where they are at the newest. */
  top: () => number | undefined;
}

/**
 * **Follows one run's conversation**, saying each time what the phone has of it. A read that is
 * refused says nothing of why, and the home refuses every read of a chat that `hasEnded`. What is
 * `kept` of it from before stands until the newest page takes its place.
 */
export function follow(
  read: (page?: PageOf) => Promise<Read<Conversation>>,
  told: (talk: Talk) => void,
  hasEnded: () => boolean,
  kept?: Kept,
  stream?: Stream,
): Following {
  let talk: Talk = kept === undefined ? READING : fromMemory(kept);
  // Whether all that is shown is from memory: nothing the home said since.
  let isOld = kept !== undefined;
  let left = false;
  let line: Promise<unknown> = Promise.resolve();
  let atWork = 0;
  let readAt = -Infinity;
  let polls = 0;
  // A refresh asked for while one waits is that one.
  let waiting: { open: boolean } | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;

  // Of a conversation that is followed: how far it is held, the count each entry was last sent at,
  // and what moved in pages not read yet.
  let isPaged = stream === undefined;
  let at: ChatCursor | undefined;
  let counts = new Map<number, number>();
  let early = new Map<number, { entry: Entry; count: number }>();
  let isOver = false;
  let shut: (() => void) | undefined;
  /** The entry looked for in older pages after a new start. */
  let sought: number | undefined;
  /** Whether the home said to let go of what is held while it was followed, and nothing made
   *  since took the place of all of it. */
  let isForgotten = false;
  /** How often the home said to let go of what is held, and at which of them the follow was asked
   *  for: what a follow or a read asked for before the last of them says was made without it. */
  let forgets = 0;
  let followedAt = 0;
  /** When it was last followed afresh for that, and what does it again. */
  let afreshAt = -Infinity;
  let afresh: ReturnType<typeof setTimeout> | undefined;
  /** Whether the computer is not reached. */
  let isAway = false;
  /** Whether older ones are to be read once the home has said what is newest. */
  let wantsOlder = false;
  let late: ReturnType<typeof setTimeout> | undefined;

  const say = (to: Talk) => {
    if (left || to === talk) return;
    talk = to;
    told(to);
  };
  const inTurn = (work: () => Promise<void>) => {
    atWork += 1;
    line = line
      .then(() => (left ? undefined : work()))
      .catch(() => undefined)
      .then(() => {
        atWork -= 1;
        readAt = Date.now();
        whenApart();
      });
  };
  const notRead = (): "failed" | "ended" => (hasEnded() ? "ended" : "failed");
  /** The conversation as it is now, with `change`: nothing is said where nothing changes. */
  const change = (to: Partial<Shown>) => {
    if (talk.is !== "shown") return;
    const now = talk;
    const moved = (Object.keys(to) as (keyof Shown)[]).some((key) => to[key] !== now[key]);
    if (moved) say({ ...now, ...to });
  };
  const take = (page: readonly Entry[]) => {
    if (talk.is === "shown") change({ entries: joined(talk.entries, page) });
  };

  /** Says that what is from memory may be old, where the home takes a while to put it right. */
  const saysOldLate = () => {
    clearTimeout(late);
    if (isOld) late = setTimeout(() => change({ isBehind: true }), SAID_AFTER);
  };
  const first = async () => {
    saysOldLate();
    const asked = forgets;
    try {
      const got = await read();
      // One asked for before the home said to let go is read again, which waits behind this.
      if (!isPaged || asked !== forgets) return;
      isOld = false;
      if (got.masked) {
        const { entries, earlier, from_start: fromStart } = got.shown;
        const older = talk.is === "shown" && earlier !== undefined ? talk.older : undefined;
        say({ is: "shown", entries, earlier, fromStart, older });
      } else if (
        talk.is !== "withheld" ||
        talk.tooLarge !== got.tooLarge ||
        talk.waits !== got.waits
      )
        say({ is: "withheld", tooLarge: got.tooLarge, waits: got.waits });
    } catch {
      if (!isPaged || asked !== forgets) return;
      const is = notRead();
      if (isOld) change({ newer: is, isBehind: undefined });
      else if (talk.is !== is) say({ is });
    } finally {
      clearTimeout(late);
    }
  };

  /** Reads the page after `after`: its entries, or none where the computer keeps it to itself. */
  const pageAfter = async (after: number): Promise<readonly Entry[] | undefined> => {
    const asked = forgets;
    const got = await read({ after });
    if (left || !isPaged || asked !== forgets) return undefined;
    if (!got.masked) {
      // Too large is this page alone. Else the home will not have the chat read: its words go.
      if (got.tooLarge) change({ newer: "withheld" });
      else say({ is: "withheld", waits: got.waits });
      return undefined;
    }
    take(got.shown.entries);
    return got.shown.entries;
  };

  /** Lets go of each message still waiting from `from` to `to` that `page`, all the home holds
   *  there, has no more: the chat never took it, so the home took it back. */
  const letsGoOfTakenBack = (from: number, to: number, page: readonly Entry[]) => {
    if (talk.is !== "shown") return;
    const isThere = new Set(page.map(({ id }) => id));
    const entries = talk.entries.filter(
      (one) =>
        !("sent" in one.kind && isOpen(one)) || one.id < from || one.id > to || isThere.has(one.id),
    );
    if (entries.length < talk.entries.length) change({ entries });
  };

  const newer = async (open: boolean) => {
    if (talk.is !== "shown" || isOld) return first();
    const held = talk.entries;
    try {
      for (let after = newestIn(held); ;) {
        const page = await pageAfter(after);
        if (page === undefined) return;
        const to = newestIn(page);
        if (to <= after) break;
        after = to;
      }
      let past = 0;
      for (const { id } of open ? held.filter(isOpen) : []) {
        if (id <= past) continue;
        const page = await pageAfter(id - 1);
        if (page === undefined) return;
        past = Math.max(id, newestIn(page));
        letsGoOfTakenBack(id, past, page);
      }
      change({ newer: undefined, isBehind: undefined });
    } catch {
      if (isPaged) change({ newer: notRead(), isBehind: undefined });
    }
  };

  const start = () => {
    clearTimeout(timer);
    timer = undefined;
    const open = waiting?.open === true;
    waiting = undefined;
    inTurn(() => newer(open));
  };
  /** Starts the refresh that waits, now or once the last read is {@link APART} ago. */
  const whenApart = () => {
    if (left || waiting === undefined || atWork > 0 || timer !== undefined) return;
    // A clock set back never makes the wait longer.
    const wait = Math.min(readAt + APART - Date.now(), APART);
    if (wait <= 0) start();
    else timer = setTimeout(start, wait);
  };
  const refresh = (open: boolean, atOnce = false) => {
    // The home sends what is new of a conversation that is followed.
    if (!isPaged) return;
    waiting = { open: open || waiting?.open === true };
    if (atOnce) start();
    else whenApart();
  };

  /** Those of `entries`, sent at `count`, that are no older than what is held of them. */
  const sentAt = (entries: readonly Entry[], count: number): Entry[] => {
    const newest = entries.filter((one) => (counts.get(one.id) ?? 0) <= count);
    for (const { id } of newest) counts.set(id, count);
    return newest;
  };
  /** `had`, with a page of older entries and what had moved in it before it was read. */
  const withPage = (had: readonly Entry[], page: Conversation): readonly Entry[] => {
    let all = joined(had, sentAt(page.entries, page.cursor?.count ?? 0));
    const from = page.earlier === undefined ? 0 : (page.entries[0]?.id ?? Infinity);
    for (const [id, { entry, count }] of early) {
      if (id < from) continue;
      all = joined(all, sentAt([entry], count));
      early.delete(id);
    }
    return all;
  };

  /** Reads the page before the oldest entry held: `again` where it is of another epoch than what is
   *  held, so nothing of it can stand beside that. */
  const pageBefore = async (before: number): Promise<"read" | "again" | "not_read"> => {
    const asked = forgets;
    try {
      const got = await read({ before });
      if (left || talk.is !== "shown") return "not_read";
      if (!got.masked) {
        // Too large is this page alone. Else the home will not have the chat read: its words go.
        if (got.tooLarge) change({ older: "withheld" });
        else withheld(got.waits);
        return "not_read";
      }
      if (isForgotten) {
        // The start to come says what is oldest then, and older ones are read from there.
        if (talk.older === "reading") wantsOlder = true;
        return "not_read";
      }
      if (asked !== forgets) return "again";
      const { entries, earlier, from_start: fromStart, cursor } = got.shown;
      if (!isPaged && cursor?.epoch !== at?.epoch) return "again";
      const all = isPaged ? joined(talk.entries, entries) : withPage(talk.entries, got.shown);
      change({ entries: all, earlier, fromStart, older: undefined, place: sought });
      return "read";
    } catch {
      change({ older: notRead() });
      return "not_read";
    }
  };
  /** Reads the page before the oldest entry held, as that is by then, and whether it was. */
  const readOlder = async (): Promise<boolean> => {
    for (let tries = 0; tries < MOST_TRIES; tries += 1) {
      if (talk.is !== "shown" || talk.earlier === undefined) break;
      const came = await pageBefore(talk.earlier);
      if (came !== "again") return came === "read";
    }
    if (talk.is === "shown")
      change({ older: talk.earlier === undefined ? undefined : "failed", place: sought });
    return false;
  };
  const older = () => {
    if (talk.is !== "shown" || talk.earlier === undefined) return;
    if (talk.older === "reading" || talk.older === "ended") return;
    change({ older: "reading" });
    if (!isPaged && (isOld || isForgotten)) wantsOlder = true;
    else readsOlder();
  };
  const readsOlder = () => {
    wantsOlder = false;
    inTurn(async () => {
      // Older than the newest page, never than what is from memory.
      if (isPaged && isOld) await first();
      if (talk.is !== "shown") return;
      if (isPaged && isOld) return change({ older: notRead() });
      if (talk.earlier === undefined) return change({ older: undefined });
      await readOlder();
    });
  };
  /** Reads back to the entry `place` after a new start, or to the first one there is. */
  const readBackTo = (place: number) => {
    sought = place;
    inTurn(async () => {
      const isThere = () => talk.is !== "shown" || (talk.entries[0]?.id ?? 0) <= place;
      while (!left && sought === place && !isThere()) if (!(await readOlder())) break;
      // A start still to come reads back to the same entry.
      if (sought !== place || isForgotten) return;
      sought = undefined;
      if (!isThere()) change({ place: undefined });
    });
  };

  const letGo = () => {
    at = undefined;
    sought = undefined;
    counts = new Map();
    early = new Map();
  };
  const close = () => {
    clearTimeout(late);
    clearTimeout(afresh);
    shut?.();
    shut = undefined;
  };
  const drop = () => {
    letGo();
    isOld = false;
    wantsOlder = false;
    isForgotten = false;
    if (talk.is === "shown") say({ is: isOver ? "ended" : "reading" });
  };
  /** Lets go of the words of a chat the home will not have read on a phone. */
  const withheld = (waits?: true) => {
    clearTimeout(late);
    letGo();
    isOld = false;
    wantsOlder = false;
    isForgotten = false;
    say({ is: "withheld", waits });
  };
  const starts = (said: Extract<FollowSaid, { is: "start" }>) => {
    // Made before the home said to let go, or it may be: it stands no longer than what it replaces.
    const isBefore = followedAt !== forgets;
    if (isBefore && isAway) return;
    const was = talk.is === "shown" ? talk : undefined;
    // A second start while the first is read back from looks for the same entry.
    const place = was === undefined ? undefined : (sought ?? stream?.top());
    letGo();
    clearTimeout(late);
    isOld = false;
    isForgotten = isBefore;
    at = said.cursor;
    sentAt(said.entries, said.cursor.count);
    const { entries, earlier, from_start: fromStart } = said;
    const older = was?.older === "reading" ? "reading" : undefined;
    say({ is: "shown", entries, earlier, fromStart, older, place });
    if (isForgotten) {
      sought = place;
      return;
    }
    if (wantsOlder) readsOlder();
    if (place !== undefined && (entries[0]?.id ?? 0) > place) readBackTo(place);
  };
  const moves = ({ cursor, entries }: Extract<FollowSaid, { is: "moved" }>) => {
    if (talk.is !== "shown" || cursor.epoch !== at?.epoch) {
      // It is of nothing held here: the newest page is asked for.
      close();
      letGo();
      return opens();
    }
    at = cursor;
    const oldest = talk.earlier === undefined ? 0 : (talk.entries[0]?.id ?? 0);
    const now = entries.filter((one) => one.id >= oldest);
    for (const entry of entries)
      if (entry.id < oldest) early.set(entry.id, { entry, count: cursor.count });
    change({
      entries: joined(talk.entries, sentAt(now, cursor.count)),
      newer: undefined,
      isBehind: undefined,
      place: sought,
    });
  };
  const heard = (said: FollowSaid) => {
    switch (said.is) {
      case "start":
        return starts(said);
      case "moved":
        return moves(said);
      case "withheld":
        return withheld(said.waits);
      case "refused":
        close();
        letGo();
        isPaged = true;
        if (isForgotten) drop();
        change({ isBehind: true, place: undefined });
        if (wantsOlder) return readsOlder();
        return refresh(true, true);
      case "gone":
        close();
        isOver = true;
        if (isForgotten) drop();
        if (talk.is !== "shown") return say({ is: "ended" });
        // What is from memory may lack what it said last.
        return change({
          newer: isOld ? "ended" : "over",
          isBehind: undefined,
          older: wantsOlder ? "ended" : talk.older,
        });
      case "ended":
        close();
        if (isForgotten) drop();
        return away();
    }
  };
  function open() {
    isAway = false;
    opens();
  }
  function opens() {
    if (stream === undefined || left || isOver || shut !== undefined) return;
    isPaged = false;
    followedAt = forgets;
    if (isForgotten) at = undefined;
    clearTimeout(timer);
    timer = undefined;
    waiting = undefined;
    saysOldLate();
    let isMine = true;
    const end = stream.opens(at, (said) => {
      if (isMine) heard(said);
    });
    shut = () => {
      isMine = false;
      end();
    };
  }
  /** Follows it again from nothing held, now or once the last time is {@link AFRESH_APART} ago. */
  function opensAfresh() {
    clearTimeout(afresh);
    // A clock set back never makes the wait longer.
    const wait = Math.min(afreshAt + AFRESH_APART - Date.now(), AFRESH_APART);
    if (wait > 0) {
      afresh = setTimeout(opensAfresh, wait);
      return;
    }
    afreshAt = Date.now();
    close();
    opens();
  }
  function away() {
    isAway = true;
    if (isPaged || isOver) return;
    // Nothing says when the next link comes, and with it the start that takes their place.
    if (isForgotten) drop();
    if (talk.is === "reading") say({ is: "failed" });
    else if (wantsOlder) change({ isBehind: true, older: "failed" });
    else change({ isBehind: true });
    wantsOlder = false;
  }

  return {
    refresh,
    poll: () => {
      const last = talk.is === "shown" ? talk.newer : talk.is;
      const waits = talk.is === "withheld" && talk.waits;
      if ((last === "withheld" && !waits) || last === "ended") return;
      polls += 1;
      refresh(polls % OPEN_EVERY === 0);
    },
    older,
    again: () => {
      isOld = false;
      isForgotten = false;
      say({ is: "reading" });
      if (stream === undefined) return refresh(false, true);
      close();
      letGo();
      isOver = false;
      open();
    },
    open,
    close: () => {
      close();
      // Not on screen now, so nothing is to stand until the new start.
      if (isForgotten) drop();
    },
    away,
    forget: () => {
      forgets += 1;
      if (shut === undefined) {
        drop();
        refresh(false, true);
        return;
      }
      isForgotten = true;
      opensAfresh();
      if (isAway) away();
    },
    hide: () => {
      close();
      drop();
      if (talk.is === "reading") say({ is: "failed" });
    },
    leave: () => {
      left = true;
      clearTimeout(late);
      close();
      clearTimeout(timer);
    },
  };
}

/**
 * **The conversation of `chat` in its run `run`**, while the page that draws it is open: followed
 * while it is the tab that `isShown`, where the home does that. Where it is read by page, it is
 * read again when `moved` or `changed` changes, which hold all the home says of the chat that could
 * mean more was said, and from time to time while the chat is `running`; neither while the computer
 * is not `reached`, nor while it is not the tab that `isShown`. Another run is another
 * conversation. What `memory` keeps of it is drawn first, and what is read is kept there.
 */
export function useTalk({
  chat,
  run,
  conversation,
  follow: follows,
  forgotten,
  memory,
  moved,
  changed,
  reached,
  running,
  isShown,
}: {
  chat: string;
  run?: string;
  conversation: Home["conversation"];
  follow?: Home["follow"];
  /** Moves when what is kept of a conversation not followed is to go. */
  forgotten?: number;
  memory: TalkMemory;
  /** Moves when the chat may have said more. */
  moved: string;
  /** Moves when an entry still open may have ended, too. */
  changed: string;
  reached: boolean;
  running: boolean;
  isShown: boolean;
}): {
  talk: Talk;
  older: () => void;
  again: () => void;
  refresh: () => void;
  /** What says which entry the person has scrolled back to: the list's, while it is drawn. */
  topRef: RefObject<Stream["top"] | undefined>;
} {
  const of = `${chat} ${run ?? ""}`;
  const remembered = () => {
    const kept = memory.of(chat, run);
    return { of, talk: kept === undefined ? READING : fromMemory(kept) };
  };
  const [got, setGot] = useState(remembered);
  if (got.of !== of) setGot(remembered());
  const following = useRef<Following>(undefined);
  const topRef = useRef<Stream["top"]>(undefined);
  const isHidden = useIsHidden(reached, memory.away);
  const isRunning = useRef(running);
  useEffect(() => {
    isRunning.current = running;
  }, [running]);
  // What the home said of the chat when it was last read: none before the first read.
  const readFor = useRef<{ moved?: string; changed?: string }>(undefined);
  useEffect(() => {
    const kept = memory.open(chat, run);
    // The mark of the newest page that what is drawn stands on: none while it is from memory.
    let stoodOn: number | undefined;
    const now = follow(
      async (page) => {
        const began = memory.begins();
        const got = await (page === undefined ? conversation(chat) : conversation(chat, page));
        // Heard here, so it is dropped where the chat was left meanwhile, too. An older page too
        // large to send says nothing of the newest ones, which are what is kept.
        if (!got.masked && !(got.tooLarge && page !== undefined && "before" in page))
          memory.drop(chat);
        if (page === undefined) stoodOn = began;
        return got;
      },
      (talk) => {
        if (talk.is === "shown" && stoodOn !== undefined) memory.keep(chat, run, talk, stoodOn);
        setGot({ of, talk });
      },
      () => !isRunning.current,
      kept,
      follows && {
        opens: (since, told) => {
          // A start is as new as its follow, or as the last word that the chat is not to be read:
          // it may have been made before anything dropped since.
          let began = memory.begins();
          return follows(chat, since, (said) => {
            if (said.is === "start") stoodOn = began;
            if (said.is === "withheld") {
              memory.drop(chat);
              began = memory.begins();
            }
            told(said);
          });
        },
        top: () => topRef.current?.(),
      },
    );
    following.current = now;
    // Drawn from memory, it is read once the computer is reached; with nothing to draw, now.
    readFor.current = kept === undefined ? undefined : {};
    return () => now.leave();
  }, [chat, run, of, conversation, follows, memory]);
  useEffect(() => {
    if (isHidden) following.current?.hide();
  }, [of, conversation, follows, memory, isHidden]);
  const forgottenAt = useRef(forgotten);
  useEffect(() => {
    if (forgottenAt.current === forgotten) return;
    forgottenAt.current = forgotten;
    following.current?.forget();
  }, [forgotten]);
  const isOpen = isShown && !isHidden;
  useEffect(() => {
    if (!isOpen) return;
    const now = following.current;
    now?.open();
    return () => now?.close();
  }, [of, conversation, follows, memory, isOpen]);
  useEffect(() => {
    if (!isOpen) return;
    // One that could only be read by page is tried again on each link.
    if (reached) following.current?.open();
    else following.current?.away();
  }, [of, conversation, follows, memory, isOpen, reached]);
  useEffect(() => {
    const was = readFor.current;
    if (!isShown || (was !== undefined && !reached)) {
      // What comes meanwhile is read on the way back.
      if (was !== undefined) readFor.current = {};
      return;
    }
    if (was !== undefined && was.moved === moved && was.changed === changed) return;
    readFor.current = { moved, changed };
    following.current?.refresh(was?.changed !== changed);
  }, [of, conversation, follows, memory, moved, changed, reached, isShown]);
  useEffect(() => {
    if (!reached || !running || !isShown) return;
    const timer = setInterval(() => {
      if (document.visibilityState !== "hidden") following.current?.poll();
    }, EVERY);
    return () => clearInterval(timer);
  }, [reached, running, isShown]);
  return {
    talk: got.of === of ? got.talk : READING,
    older: useCallback(() => following.current?.older(), []),
    again: useCallback(() => {
      following.current?.again();
      if (!reached) following.current?.away();
    }, [reached]),
    refresh: useCallback(() => following.current?.refresh(true, true), []),
    topRef,
  };
}
