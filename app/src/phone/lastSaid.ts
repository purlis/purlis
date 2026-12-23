// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a finished chat said last, for its row in the Inbox** (#9917, #10104): the first lines of
 * its last answer, from the newest page of its conversation, masked by the home.
 *
 * - **The list never waits for it.** A row is read once it is in sight, one chat at a time, since
 *   the home has at most two of a phone's reads at work, and what is open on the phone needs one.
 * - **Each is read once** for the time it finished at. One that finishes again is read again, one
 *   not answered is read again when the computer is next reached, and one gone from the list is
 *   forgotten.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import type { Conversation, Finished, Home, Read } from "./home";
import { oneLine } from "./said";

/** What the phone has of a finished chat's last words: not yet read is nothing. */
export type LastSaid =
  | { is: "said"; text: string }
  /** The page holds no answer: the chat ended on something else. */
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

/** What a chat said last, from the newest page of its conversation. */
export function lastIn(read: Read<Conversation>): LastSaid {
  if (!read.masked) return { is: "withheld" };
  for (const { kind } of [...read.shown.entries].reverse()) {
    if ("withheld" in kind) return { is: "withheld" };
    if (!("answered" in kind)) continue;
    const text = plainly(kind.answered.text);
    if (text !== "") return { is: "said", text };
  }
  return { is: "nothing" };
}

const keyOf = ({ chat, at }: Finished) => `${at} ${chat}`;

/** **Reads what each of `finished` said last while its row is in sight.** */
export function useLastSaid(
  finished: readonly Finished[],
  conversation: Home["conversation"],
  reached: boolean,
): {
  saidBy: (one: Finished) => LastSaid | undefined;
  /** Says whether a chat's row is in sight. */
  sight: (chat: string, isIn: boolean) => void;
} {
  const [all, setAll] = useState<ReadonlyMap<string, LastSaid>>(new Map());
  const inSight = useRef(new Set<string>());
  const next = useRef<() => void>(() => undefined);
  const has = useRef(new Map<string, LastSaid>());

  // The queue outlives a change of the list, so what it reads next is asked of the newest one.
  const now = useRef({ finished, conversation, reached });
  useEffect(() => {
    const back = reached && !now.current.reached;
    now.current = { finished, conversation, reached };
    const listed = new Set(finished.map(keyOf));
    for (const [key, one] of has.current)
      if (!listed.has(key) || (back && one.is === "failed")) has.current.delete(key);
    next.current();
  }, [finished, conversation, reached]);

  useEffect(() => {
    let left = false;
    let busy = false;
    const read = async () => {
      if (left || busy || !now.current.reached) return;
      const one = now.current.finished.find(
        (row) => inSight.current.has(row.chat) && !has.current.has(keyOf(row)),
      );
      if (one === undefined) return;
      busy = true;
      const got = await now.current.conversation(one.chat).then(lastIn, () => {
        return { is: "failed" } as const;
      });
      busy = false;
      if (left) return;
      has.current.set(keyOf(one), got);
      setAll(new Map(has.current));
      void read();
    };
    next.current = () => void read();
    next.current();
    return () => {
      left = true;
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
