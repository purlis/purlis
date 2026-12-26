// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a phone keeps of the conversations it read** (#10350), so a chat opened again is drawn at
 * once, before the home answers. It is a copy the home puts right: `talk.ts` reads the newest page
 * behind it and draws that in its place.
 *
 * - **In the page's memory alone.** Nothing is written on the phone (#10366), and all of it goes
 *   with the layout, as when the pairing is removed.
 * - **Only the home's own entries, as it sent them**, masked. Nothing here makes one up.
 * - **It is dropped** when the home is another one, for a chat or a run no longer in the snapshot,
 *   where the home will not have the chat read, and once the home was out of reach for
 *   {@link AWAY_AT_MOST}: what it learned to mask meanwhile, it could not say. The chat on screen
 *   goes then too (`talk.ts`). It is all dropped as well where the home says it learned a value to
 *   mask (#10351).
 * - **What was dropped is not kept again** from a page asked for before, nor from what a screen
 *   still draws of one: only from a newest page asked for since ({@link TalkMemory.begins}).
 * - **It is bounded**: the newest entries of a chat, a page of them at most, and
 *   {@link CHATS_AT_MOST} chats, the one opened longest ago dropped first.
 */
import { useLayoutEffect, useMemo, useState } from "react";
import type { Conversation, Entry, Home, Read, Shown, Snapshot } from "./home";

/** The most chats kept. */
const CHATS_AT_MOST = 20;
/** The most entries kept of one chat: a page, as the home cuts them. */
const ENTRIES_AT_MOST = 50;
/** The most characters kept of one chat, as its entries are written: about a page of them. */
const CHARACTERS_AT_MOST = 65_536;
/** How long the home may be out of reach before what is kept goes, in ms. */
export const AWAY_AT_MOST = 10 * 60_000;

/** What is kept of one run's conversation: its newest entries, oldest first. */
export interface Kept {
  entries: readonly Entry[];
  /** Where the home holds older ones: the id to read `before`. */
  earlier?: number;
  fromStart: boolean;
}

interface Held {
  run?: string;
  kept: Kept;
  /** When it was last opened, counted: 0 for a chat only read ahead. */
  opened: number;
}

/** The newest entries there is room for: none where the newest alone is too long. */
function newestOf({ entries, earlier, fromStart }: Kept): Kept | undefined {
  let from = entries.length;
  let characters = 0;
  while (from > 0 && entries.length - from < ENTRIES_AT_MOST) {
    characters += JSON.stringify(entries[from - 1]).length;
    if (characters > CHARACTERS_AT_MOST) break;
    from -= 1;
  }
  if (from === 0) return { entries, earlier, fromStart };
  if (from === entries.length) return undefined;
  const newest = entries.slice(from);
  return { entries: newest, earlier: newest[0]?.id, fromStart };
}

/** The conversations a phone keeps, and what of them it may still show. */
export class TalkMemory {
  private readonly held = new Map<string, Held>();
  /** The run each chat of the home is in, as the snapshot last said. */
  private runs = new Map<string, string | undefined>();
  private home = "";
  private opens = 0;
  private awaySince?: number;
  private forgotten?: number;
  /** How many times something was dropped, and at which of them each chat, and all of them, last
   *  were. */
  private drops = 0;
  private readonly droppedAt = new Map<string, number>();
  private allDroppedAt = 0;

  /** Hears what the home holds now: another home, chat or run leaves nothing of the one before. */
  hears({ home, store, chats }: Snapshot) {
    const from = `${home} ${store}`;
    if (from !== this.home) this.dropAll();
    this.home = from;
    const were = this.runs;
    this.runs = new Map(chats.map(({ chat, run }) => [chat, run]));
    for (const [chat, run] of were) if (!this.isIn(chat, run)) this.drop(chat);
  }

  /** Hears `forgotten`, which goes up each time the home says to let go of what is kept. */
  forgets(forgotten?: number) {
    if (forgotten !== this.forgotten) this.dropAll();
    this.forgotten = forgotten;
  }

  /** Hears whether the home is in reach. */
  reaches(isReached: boolean) {
    if (this.isStale()) this.dropAll();
    if (isReached) this.awaySince = undefined;
    else this.awaySince ??= Date.now();
  }

  /** Since when the home is out of reach. */
  readonly away = () => this.awaySince;

  /** What is kept of `chat` in its run `run`. */
  of(chat: string, run?: string): Kept | undefined {
    const one = this.held.get(chat);
    return one === undefined || one.run !== run || this.isStale() ? undefined : one.kept;
  }

  /** The person opened `chat`: what is kept of it. */
  open(chat: string, run?: string): Kept | undefined {
    const one = this.held.get(chat);
    if (one !== undefined) one.opened = this.opens += 1;
    return this.of(chat, run);
  }

  /** The mark of a read of a newest page that begins now: what comes of it is kept with
   *  {@link keep} only where the chat was not dropped since. */
  begins(): number {
    return this.drops;
  }

  /** Keeps what the page of an open chat has of it now, which stands on the newest page whose read
   *  had the mark `began`. */
  keep(chat: string, run: string | undefined, kept: Kept, began: number) {
    if (this.isSince(chat, began)) this.put(chat, run, kept, (this.opens += 1));
  }

  /** Drops what is kept of `chat`, and whatever a read that began before now says of it. */
  drop(chat: string) {
    this.held.delete(chat);
    this.droppedAt.set(chat, (this.drops += 1));
  }

  /** What takes the answer of a read of `chat` made ahead now. An answer that comes after the
   *  chat's own page read it, after it was dropped, or after its run is over, is not kept. */
  ahead(chat: string): (read: Read<Conversation>) => void {
    const run = this.runs.get(chat);
    const was = this.held.get(chat);
    const began = this.begins();
    return (read) => {
      if (!read.masked) this.drop(chat);
      else if (this.isSince(chat, began) && this.held.get(chat) === was) {
        const { entries, earlier, from_start: fromStart } = read.shown;
        this.put(chat, run, { entries, earlier, fromStart }, was?.opened ?? 0);
      }
    };
  }

  private put(chat: string, run: string | undefined, kept: Kept, opened: number) {
    if (!this.isIn(chat, run) || this.isStale()) return;
    const newest = newestOf(kept);
    if (newest === undefined) return this.drop(chat);
    this.held.set(chat, { run, kept: newest, opened });
    if (this.held.size <= CHATS_AT_MOST) return;
    // Of those never opened, the last one read ahead goes: the Inbox reads its top row first.
    const [oldest] = [...this.held].reduce((a, b) => (b[1].opened <= a[1].opened ? b : a));
    this.drop(oldest);
  }

  private dropAll() {
    this.held.clear();
    this.droppedAt.clear();
    this.allDroppedAt = this.drops += 1;
  }

  /** Whether a read with the mark `began` began after `chat` was last dropped. */
  private isSince(chat: string, began: number) {
    return began >= Math.max(this.allDroppedAt, this.droppedAt.get(chat) ?? 0);
  }

  private isIn(chat: string, run?: string) {
    return this.runs.has(chat) && this.runs.get(chat) === run;
  }

  /** Asked each time beside the timer, which stands still while the app is put away. */
  private isStale() {
    return this.awaySince !== undefined && Date.now() - this.awaySince >= AWAY_AT_MOST;
  }
}

/** **The memory of a phone that shows `shown`**, told what the home says and whether it is in
 *  reach. An app put away has no link, so it counts as out of reach. */
export function useTalkMemory({ snapshot, reached, forgotten }: Shown): TalkMemory {
  const [memory] = useState(() => new TalkMemory());
  // Before any read of this snapshot's chats is made, which effects do.
  useLayoutEffect(() => memory.hears(snapshot), [memory, snapshot]);
  useLayoutEffect(() => memory.forgets(forgotten), [memory, forgotten]);
  useLayoutEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const hear = () => {
      const isReached = reached && document.visibilityState !== "hidden";
      clearTimeout(timer);
      memory.reaches(isReached);
      if (!isReached) timer = setTimeout(hear, AWAY_AT_MOST);
    };
    hear();
    document.addEventListener("visibilitychange", hear);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", hear);
    };
  }, [memory, reached]);
  return memory;
}

/**
 * **The home as an open screen reads it, and the read ahead that gives way to it.** The home has at
 * most two of a phone's reads at work: the Inbox reads ahead one chat at a time, and begins none
 * while a screen the person opened is being read.
 */
export function useReads(
  home: Home,
  memory: TalkMemory,
): { home: Home; ahead: Home["conversation"] } {
  return useMemo(() => {
    const open = new Set<Promise<unknown>>();
    const first = <T>(read: Promise<T>): Promise<T> => {
      open.add(read);
      const over = () => open.delete(read);
      read.then(over, over);
      return read;
    };
    return {
      home: {
        ...home,
        report: (chat) => first(home.report(chat)),
        changes: (chat) => first(home.changes(chat)),
        conversation: (...of) => first(home.conversation(...of)),
        history: (...of) => first(home.history(...of)),
      },
      ahead: async (chat) => {
        while (open.size > 0) await Promise.allSettled(open);
        const took = memory.ahead(chat);
        const read = await home.conversation(chat);
        took(read);
        return read;
      },
    };
  }, [home, memory]);
}
