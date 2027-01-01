// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a finished chat said last, for its row in the Inbox** (#9917, #10104): the first lines of
 * its last answer, from the newest page of its conversation, masked by the home.
 *
 * - **The list never waits for it.** A row is read once it is in sight, one chat at a time, since
 *   the home has at most two of a phone's reads at work, and what is open on the phone needs one.
 * - **Each is read once** for the time it finished at. One that finishes again is read again, and
 *   one gone from the list is forgotten.
 * - **One not answered is read again later**, less and less often, and at once when the computer is
 *   next reached: the home refuses a read while two of the phone's are at work.
 * - **All are let go of, and read again,** where the home says so (`forgotten`), and after ten
 *   minutes without a link.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import type { Conversation, Finished, Home, Read } from "./home";
import { useIsHidden } from "./hidden";
import { oneLine } from "./said";

/** What the phone has of a finished chat's last words: not yet read is nothing. */
export type LastSaid =
  | { is: "said"; text: string }
  /** Its latest turn ended with no answer. */
  | { is: "silent" }
  /** The home heard no turn of it, so what it said last is not known here. */
  | { is: "nothing" }
  /** The home keeps it to itself. */
  | { is: "withheld" }
  /** The computer did not answer. */
  | { is: "failed" };

/** The most characters of an answer a row is given: more than its two lines hold. */
const MOST = 280;

/** The first lines of `text` as plain words on one line, without the marks of its layout. */
export function plainly(text: string): string {
  const words = text
    .split("\n")
    .filter((line) => !/^\s*(```|~~~|\|?\s*:?-{3,})/.test(line))
    .map((line) =>
      line
        .replace(/^\s*(#{1,6}\s+|>\s?|[-*+]\s+(\[[ xX]\]\s+)?)/, "")
        .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
        .replace(/\*\*|`/g, "")
        .trim(),
    )
    .filter((line) => line !== "")
    .join(" ");
  // Cut between characters, never inside one.
  return oneLine([...words].slice(0, MOST).join(""));
}

/** What a chat said last, from the newest page of its conversation: in its latest turn alone, so
 *  an earlier turn's answer is never said to be its last. */
export function lastIn(read: Read<Conversation>): LastSaid {
  // One that may be shown soon is read again, as one not answered is.
  if (!read.masked) return { is: read.waits ? "failed" : "withheld" };
  const { entries } = read.shown;
  const latest = Math.max(0, ...entries.map((one) => one.turn ?? 0));
  for (const { kind, turn = 0 } of [...entries].reverse()) {
    if (turn !== latest) continue;
    if ("withheld" in kind) return { is: "withheld" };
    if (!("answered" in kind)) continue;
    const text = plainly(kind.answered.text);
    if (text !== "") return { is: "said", text };
  }
  return { is: latest === 0 ? "nothing" : "silent" };
}

/** How long after a read not answered it is made again, in ms: twice as long each time, to the
 *  most. */
const AGAIN_AFTER = 5_000;
const AGAIN_AT_MOST = 60_000;

const keyOf = ({ chat, at }: Finished) => `${at} ${chat}`;

/** **Reads what each of `finished` said last while its row is in sight.** */
export function useLastSaid(
  finished: readonly Finished[],
  conversation: Home["conversation"],
  reached: boolean,
  forgotten?: number,
): {
  saidBy: (one: Finished) => LastSaid | undefined;
  /** Says whether a chat's row is in sight. */
  sight: (chat: string, isIn: boolean) => void;
} {
  const [all, setAll] = useState<ReadonlyMap<string, LastSaid>>(new Map());
  const inSight = useRef(new Set<string>());
  const next = useRef<() => void>(() => undefined);
  const has = useRef(new Map<string, LastSaid>());
  // Each one not answered: how often, and when it is read again.
  const failed = useRef(new Map<string, { times: number; again: number }>());

  const isHidden = useIsHidden(reached);
  // Which read may still be kept: one begun before all were let go of may not.
  const life = useRef(0);
  const forgottenAt = useRef(forgotten);
  useEffect(() => {
    if (!isHidden && forgottenAt.current === forgotten) return;
    forgottenAt.current = forgotten;
    life.current += 1;
    has.current = new Map();
    failed.current = new Map();
    setAll(new Map());
    next.current();
  }, [isHidden, forgotten]);

  // The queue outlives a change of the list, so what it reads next is asked of the newest one.
  const now = useRef({ finished, conversation, reached });
  useEffect(() => {
    const back = reached && !now.current.reached;
    now.current = { finished, conversation, reached };
    const listed = new Set(finished.map(keyOf));
    for (const [key, one] of has.current) {
      if (listed.has(key) && !(back && one.is === "failed")) continue;
      has.current.delete(key);
      failed.current.delete(key);
    }
    next.current();
  }, [finished, conversation, reached]);

  useEffect(() => {
    let left = false;
    let busy = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    /** The row to read now: one not read yet, before one to read again. Where there is none yet,
     *  it is looked for again once there is. */
    const nextRow = () => {
      const rows = now.current.finished.filter((row) => inSight.current.has(row.chat));
      const unread = rows.find((row) => !has.current.has(keyOf(row)));
      if (unread !== undefined) return unread;
      const againOf = (row: Finished) => failed.current.get(keyOf(row))?.again ?? Infinity;
      const soonest = Math.min(...rows.map(againOf));
      const wait = soonest - Date.now();
      if (wait <= 0) return rows.find((row) => againOf(row) === soonest);
      if (soonest !== Infinity) timer = setTimeout(() => void read(), wait);
      return undefined;
    };
    const read = async () => {
      if (left || busy) return;
      clearTimeout(timer);
      if (!now.current.reached) return;
      const one = nextRow();
      if (one === undefined) return;
      busy = true;
      const begun = life.current;
      const got = await now.current.conversation(one.chat).then(lastIn, () => {
        return { is: "failed" } as const;
      });
      busy = false;
      if (left) return;
      if (begun !== life.current) return void read();
      const key = keyOf(one);
      if (got.is === "failed") {
        const times = failed.current.get(key)?.times ?? 0;
        const again = Date.now() + Math.min(AGAIN_AFTER * 2 ** times, AGAIN_AT_MOST);
        failed.current.set(key, { times: times + 1, again });
      } else failed.current.delete(key);
      has.current.set(key, got);
      setAll(new Map(has.current));
      void read();
    };
    next.current = () => void read();
    next.current();
    return () => {
      left = true;
      clearTimeout(timer);
    };
  }, []);

  return {
    saidBy: (one) => all.get(keyOf(one)),
    sight: useCallback((chat, isIn) => {
      if (isIn) inSight.current.add(chat);
      else inSight.current.delete(chat);
      // Rows come into sight together, told one by one: all are heard first, so the top one is read
      // first.
      if (isIn) setTimeout(() => next.current());
    }, []),
  };
}
