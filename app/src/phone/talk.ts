// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **How a phone reads a chat's conversation and keeps up with it** (#9917, #10104; client
 * protocol 1.5, ADR 0138): the newest page first, older pages as they are asked for, and what is
 * new or changed since, while the chat's page is open.
 *
 * - **One read at a time.** The home has at most two of a phone's reads at work.
 * - **What is new is read until a page has none**: a page `after` an entry is the oldest ones past
 *   it, so a chat that did much at once takes several.
 * - **An entry changes in place and keeps its id**: a message is delivered, an ask or a task ends.
 *   So each entry still open is read again, with the page it stands in.
 * - **What was read stays** when a later read comes to nothing, which is said beside it.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import type { Conversation, Entry, Home, PageOf, Read } from "./home";

/** How often a running chat's conversation is asked for what is new, in ms. */
const EVERY = 5_000;

/** Every which time the entries still open are read again too, where nothing else said the chat
 *  moved: it reads whole pages. */
const OPEN_EVERY = 3;

/** Why something was not read: the computer did not answer, or keeps it to itself. */
export type NotRead = "failed" | "withheld";

/** What a phone has of a chat's conversation. */
export type Talk =
  | { is: "reading" }
  | { is: "failed" }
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
      /** Why what is new could not be read, where it could not. */
      newer?: NotRead;
    };

type Shown = Extract<Talk, { is: "shown" }>;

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
  /** Reads what is new, and with `open` each entry still open again. */
  refresh: (open: boolean) => void;
  /** Reads the page before the oldest entry held. */
  older: () => void;
  /** Reads the first page again, where none was read. */
  again: () => void;
  leave: () => void;
}

/** **Follows one run's conversation**, saying each time what the phone has of it. */
export function follow(
  read: (page?: PageOf) => Promise<Read<Conversation>>,
  told: (talk: Talk) => void,
): Following {
  let talk: Talk = { is: "reading" };
  let left = false;
  let line: Promise<unknown> = Promise.resolve();
  // A refresh asked for while one waits its turn is that one.
  let waiting: { open: boolean } | undefined;

  const say = (to: Talk) => {
    if (left || to === talk) return;
    talk = to;
    told(to);
  };
  const inTurn = (work: () => Promise<void>) => {
    line = line.then(() => (left ? undefined : work())).catch(() => undefined);
  };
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
    try {
      const got = await read();
      if (got.masked) {
        const { entries, earlier, from_start: fromStart } = got.shown;
        say({ is: "shown", entries, earlier, fromStart });
      } else say({ is: "withheld", tooLarge: got.tooLarge });
    } catch {
      say(talk.is === "failed" ? talk : { is: "failed" });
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
    if (talk.is !== "shown") return first();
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
      change({ newer: "failed" });
    }
  };

  const refresh = (open: boolean) => {
    if (waiting !== undefined) {
      waiting.open ||= open;
      return;
    }
    const mine = { open };
    waiting = mine;
    inTurn(() => {
      waiting = undefined;
      return newer(mine.open);
    });
  };

  const older = () => {
    if (talk.is !== "shown" || talk.earlier === undefined || talk.older === "reading") return;
    const before = talk.earlier;
    change({ older: "reading" });
    inTurn(async () => {
      try {
        const got = await read({ before });
        if (talk.is !== "shown") return;
        if (!got.masked) return change({ older: "withheld" });
        const { entries, earlier, from_start: fromStart } = got.shown;
        change({ entries: joined(talk.entries, entries), earlier, fromStart, older: undefined });
      } catch {
        change({ older: "failed" });
      }
    });
  };

  return {
    refresh,
    older,
    again: () => {
      say({ is: "reading" });
      refresh(false);
    },
    leave: () => {
      left = true;
    },
  };
}

/** What the phone has before anything was read. */
const READING: Talk = { is: "reading" };

/**
 * **The conversation of `chat` in its run `run`**, while the page that draws it is open. It is
 * read again when `moved` changes, which holds all the home says of the chat that could mean
 * more was said, and from time to time while the chat is `running`; neither while the computer is
 * not `reached`. Another run is another conversation.
 */
export function useTalk({
  chat,
  run,
  conversation,
  moved,
  reached,
  running,
}: {
  chat: string;
  run?: string;
  conversation: Home["conversation"];
  moved: string;
  reached: boolean;
  running: boolean;
}): { talk: Talk; older: () => void; again: () => void; refresh: () => void } {
  const [got, setGot] = useState<{ of: string; talk: Talk }>();
  const following = useRef<Following>(undefined);
  const of = `${chat} ${run ?? ""}`;
  useEffect(() => {
    const now = follow(
      (page) => conversation(chat, page),
      (talk) => setGot({ of, talk }),
    );
    following.current = now;
    now.refresh(false);
    return () => now.leave();
  }, [chat, of, conversation]);
  const was = useRef(moved);
  useEffect(() => {
    if (was.current === moved) return;
    was.current = moved;
    if (reached) following.current?.refresh(true);
  }, [moved, reached]);
  useEffect(() => {
    if (!reached || !running) return;
    let times = 0;
    const timer = setInterval(() => {
      if (document.visibilityState === "hidden") return;
      times += 1;
      following.current?.refresh(times % OPEN_EVERY === 0);
    }, EVERY);
    return () => clearInterval(timer);
  }, [reached, running]);
  return {
    talk: got?.of === of ? got.talk : READING,
    older: useCallback(() => following.current?.older(), []),
    again: useCallback(() => following.current?.again(), []),
    refresh: useCallback(() => following.current?.refresh(true), []),
  };
}
