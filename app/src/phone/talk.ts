// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **How a phone reads a chat's conversation and keeps up with it** (#9917, #10104; client
 * protocol 1.5, ADR 0138): the newest page first, older pages as they are asked for, and what is
 * new or changed since, while the chat's page is open.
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
 * - **What was read stays** when a later read comes to nothing, which is said beside it.
 * - **A chat read before is drawn at once** from the page's memory (`memory.ts`, #10350), and the
 *   newest page, read whole behind it, takes its place: an entry may have changed, been masked
 *   anew or gone since, which a read of what is new alone would not say.
 * - **A read that is rejected says nothing of the chat's words**, so what is drawn stays: the
 *   computer did not answer, could not read it now, or has the run no more. Where it will not have
 *   the chat read on a phone, it answers so (`masked: false`), and the words go.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import type { Conversation, Entry, Home, PageOf, Read } from "./home";
import type { Kept, TalkMemory } from "./memory";

/** How often a running chat's conversation is asked for what is new, in ms. */
const EVERY = 5_000;

/** Every which time the entries still open are read again too, where nothing else said the chat
 *  moved: it reads whole pages. */
const OPEN_EVERY = 3;

/** The least time from the end of one read to the next one the phone makes by itself, in ms. */
const APART = 1_500;

/** How long the read behind a chat drawn from memory takes before it is said, in ms: most are
 *  answered before a line about them could be read. */
const SAID_AFTER = 1_000;

/** Why something was not read: the computer did not answer, keeps it to itself, or reads it no
 *  more, since the chat has ended. */
export type NotRead = "failed" | "withheld" | "ended";

/** What a phone has of a chat's conversation. */
export type Talk =
  | { is: "reading" }
  | { is: "failed" }
  | { is: "ended" }
  | { is: "withheld"; tooLarge?: true }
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
      /** Why what is new could not be read, where it could not, or that what is shown is from
       *  memory and the read behind it takes a while. */
      newer?: "reading" | NotRead;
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
  leave: () => void;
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

  const first = async () => {
    const late = isOld ? setTimeout(() => change({ newer: "reading" }), SAID_AFTER) : undefined;
    try {
      const got = await read();
      isOld = false;
      if (got.masked) {
        const { entries, earlier, from_start: fromStart } = got.shown;
        const older = talk.is === "shown" && earlier !== undefined ? talk.older : undefined;
        say({ is: "shown", entries, earlier, fromStart, older });
      } else if (talk.is !== "withheld" || talk.tooLarge !== got.tooLarge)
        say({ is: "withheld", tooLarge: got.tooLarge });
    } catch {
      const is = notRead();
      if (isOld) change({ newer: is });
      else if (talk.is !== is) say({ is });
    } finally {
      clearTimeout(late);
    }
  };

  /** Reads the page after `after`: its entries, or none where the computer keeps it to itself. */
  const pageAfter = async (after: number): Promise<readonly Entry[] | undefined> => {
    const got = await read({ after });
    if (left) return undefined;
    if (!got.masked) {
      change({ newer: "withheld" });
      return undefined;
    }
    take(got.shown.entries);
    return got.shown.entries;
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
      }
      change({ newer: undefined });
    } catch {
      change({ newer: notRead() });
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
    waiting = { open: open || waiting?.open === true };
    if (atOnce) start();
    else whenApart();
  };

  const older = () => {
    if (talk.is !== "shown" || talk.earlier === undefined) return;
    if (talk.older === "reading" || talk.older === "ended") return;
    change({ older: "reading" });
    inTurn(async () => {
      // Older than the newest page, never than what is from memory.
      if (isOld) await first();
      if (talk.is !== "shown") return;
      if (isOld) return change({ older: notRead() });
      const before = talk.earlier;
      if (before === undefined) return change({ older: undefined });
      try {
        const got = await read({ before });
        if (talk.is !== "shown") return;
        if (!got.masked) return change({ older: "withheld" });
        const { entries, earlier, from_start: fromStart } = got.shown;
        change({ entries: joined(talk.entries, entries), earlier, fromStart, older: undefined });
      } catch {
        change({ older: notRead() });
      }
    });
  };

  return {
    refresh,
    poll: () => {
      const last = talk.is === "shown" ? talk.newer : talk.is;
      if (last === "withheld" || last === "ended") return;
      polls += 1;
      refresh(polls % OPEN_EVERY === 0);
    },
    older,
    again: () => {
      say({ is: "reading" });
      refresh(false, true);
    },
    leave: () => {
      left = true;
      clearTimeout(timer);
    },
  };
}

/**
 * **The conversation of `chat` in its run `run`**, while the page that draws it is open. It is
 * read again when `moved` or `changed` changes, which hold all the home says of the chat that could
 * mean more was said, and from time to time while the chat is `running`; neither while the computer
 * is not `reached`, nor while it is not the tab that `isShown`. Another run is another
 * conversation. What `memory` keeps of it is drawn first, and what is read is kept there.
 */
export function useTalk({
  chat,
  run,
  conversation,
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
  memory: TalkMemory;
  /** Moves when the chat may have said more. */
  moved: string;
  /** Moves when an entry still open may have ended, too. */
  changed: string;
  reached: boolean;
  running: boolean;
  isShown: boolean;
}): { talk: Talk; older: () => void; again: () => void; refresh: () => void } {
  const of = `${chat} ${run ?? ""}`;
  const remembered = () => {
    const kept = memory.of(chat, run);
    return { of, talk: kept === undefined ? READING : fromMemory(kept) };
  };
  const [got, setGot] = useState(remembered);
  if (got.of !== of) setGot(remembered());
  const following = useRef<Following>(undefined);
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
        // Heard here, so it is dropped where the chat was left meanwhile, too. An older page not
        // shown says nothing of the newest ones, which are what is kept.
        if (!got.masked && (page === undefined || "after" in page)) memory.drop(chat);
        if (page === undefined) stoodOn = began;
        return got;
      },
      (talk) => {
        if (talk.is === "shown" && stoodOn !== undefined) memory.keep(chat, run, talk, stoodOn);
        setGot({ of, talk });
      },
      () => !isRunning.current,
      kept,
    );
    following.current = now;
    // Drawn from memory, it is read once the computer is reached; with nothing to draw, now.
    readFor.current = kept === undefined ? undefined : {};
    return () => now.leave();
  }, [chat, run, of, conversation, memory]);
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
  }, [of, conversation, memory, moved, changed, reached, isShown]);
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
    again: useCallback(() => following.current?.again(), []),
    refresh: useCallback(() => following.current?.refresh(true, true), []),
  };
}
