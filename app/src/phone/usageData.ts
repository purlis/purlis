// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **This iPhone's own Usage data, as its page holds it** (#10713, spec #10702). The app's native half
 * keeps it and sends it, with no computer in reach and none told (`ios/App/UsageData.swift`); the page
 * shows what that holds and hands over the person's answer.
 *
 * What a no deleted is held here and nowhere else: it is gone once the person closes the offer to
 * have what was sent deleted too, or the app quits.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { UsageDataDeleted, UsageDataStanding } from "../bindings";

/** What the page asks of the native half. Each rejects with why, in words for the person. */
export interface UsageDataWays {
  standing(): Promise<UsageDataStanding>;
  /** Keeps the person's answer, and answers what a no deleted. */
  answer(send: boolean): Promise<UsageDataDeleted>;
}

export interface PhoneUsageData {
  /** What the phone holds, once it has been read. */
  standing?: UsageDataStanding;
  /** Why it could not be read. */
  unread?: string;
  /** Why the last answer was not kept. */
  trouble?: string;
  /** The answer being kept now. */
  choosing?: boolean;
  /** The IDs a no deleted, until the person is done with them. */
  deleted: readonly string[];
  /** Why the list of what was sent is still on the phone after a no. */
  sentListLeft?: string;
  /** Keeps the person's answer. Whether it was kept. */
  answer(send: boolean): Promise<boolean>;
  reread(): void;
  forgetDeleted(): void;
}

const NONE: readonly string[] = [];

const saidOf = (why: unknown) => (why instanceof Error ? why.message : String(why));

/** **Holds what `ways` says**: read as the page opens, after each answer, and as the app comes back to
 *  the front, when something may have been sent. */
export function usePhoneUsageData(ways: UsageDataWays): PhoneUsageData {
  const [held, setHeld] = useState<
    Pick<PhoneUsageData, "standing" | "unread" | "trouble" | "choosing" | "sentListLeft">
  >({});
  const [deleted, setDeleted] = useState(NONE);
  // Counts what was asked: a reading begun before an answer is not taken as what came of it.
  const turn = useRef(0);
  const answering = useRef(false);

  const read = useCallback(async () => {
    turn.current += 1;
    const mine = turn.current;
    try {
      const standing = await ways.standing();
      if (turn.current === mine) setHeld((was) => ({ ...was, standing, unread: undefined }));
    } catch (why) {
      if (turn.current === mine) setHeld((was) => ({ ...was, unread: saidOf(why) }));
    }
  }, [ways]);

  useEffect(() => {
    void read();
    const back = () => {
      if (document.visibilityState === "visible") void read();
    };
    document.addEventListener("visibilitychange", back);
    return () => {
      turn.current += 1;
      document.removeEventListener("visibilitychange", back);
    };
  }, [read]);

  const answer = useCallback(
    async (send: boolean) => {
      if (answering.current) return false;
      answering.current = true;
      setHeld((was) => ({ ...was, choosing: send, trouble: undefined }));
      let trouble: string | undefined;
      try {
        const { ids, sent_list_left } = await ways.answer(send);
        setHeld((was) => ({ ...was, sentListLeft: sent_list_left ?? undefined }));
        // Kept through a yes: they are still the one way to what was sent under them.
        if (ids.length > 0) setDeleted((was) => [...was, ...ids]);
      } catch (why) {
        trouble = saidOf(why);
      }
      await read();
      setHeld((was) => ({ ...was, choosing: undefined, trouble }));
      answering.current = false;
      return trouble === undefined;
    },
    [ways, read],
  );

  // Each the same from one reading to the next: the page reads again as it opens, and a `reread` made
  // anew by every reading would have it read for ever.
  const reread = useCallback(() => void read(), [read]);
  const forgetDeleted = useCallback(() => setDeleted(NONE), []);

  return useMemo(
    () => ({ ...held, deleted, answer, reread, forgetDeleted }),
    [held, deleted, answer, reread, forgetDeleted],
  );
}
