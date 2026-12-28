// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The marks this phone sends of an ask** (#10102, #10455): seen or snoozed, each sent once, and
 * what became of it.
 *
 * - **An ask takes one mark at a time.** The computer answers a mark before its snapshot shows it,
 *   so the row offers none until the snapshot has the mark, or the mark was not made.
 * - **A mark whose answer has not come when the computer is lost is late**: the app keeps it for
 *   five minutes and sends it again on the next link (`ios/bridge/src/client.rs`).
 * - **What a newer mark came to stays** when an older one's answer comes after it.
 */
import { useEffect, useRef, useState } from "react";
import { snoozeEnds, type SnoozeFor } from "../AsksSnooze";
import {
  isSeen,
  type Ask,
  type Home,
  type Mark,
  type Outcome,
  type Shown,
  type Snapshot,
} from "./home";

/** What a mark came to where it was not made, or where no one can say. */
export type NotMarked = Exclude<Outcome, { done: object }>;

/** A mark sent, until the computer shows it or did not make it. */
interface Sent {
  /** Goes up with each mark. */
  n: number;
  ask: Ask;
  as: Mark;
  /** Whether the computer said it was made. */
  isMade: boolean;
}

/** **How long a row waits for the snapshot to show a mark the computer made**, in ms: past it the
 *  ask can be marked again, whatever the snapshot shows. */
const SHOWN_WITHIN = 10_000;

/** Whether the snapshot shows `ask` marked `as`. */
const showsMark = (as: Mark, ask: Ask, snapshot: Snapshot): boolean =>
  "seen" in as
    ? isSeen(ask, snapshot)
    : (snapshot.marks?.snoozed ?? []).some(
        (one) =>
          one.ask === ask.ask && one.project === ask.project && one.until === as.snoozed.until,
      );

export function useMarks(act: Home["act"], { snapshot, reached }: Shown) {
  const [sent, setSent] = useState<readonly Sent[]>([]);
  const [failed, setFailed] = useState<{ n: number; outcome: NotMarked }>();
  /** The last mark whose lateness was dismissed. */
  const [lateRead, setLateRead] = useState(0);
  const last = useRef(0);
  /** What waits to let go of each mark made: none once the page is gone. */
  const waits = useRef<Set<ReturnType<typeof setTimeout>>>(undefined);
  useEffect(() => {
    const mine = new Set<ReturnType<typeof setTimeout>>();
    waits.current = mine;
    return () => {
      waits.current = undefined;
      mine.forEach(clearTimeout);
    };
  }, []);

  const mark = (ask: Ask, as: Mark) => {
    last.current += 1;
    const n = last.current;
    const letGo = () => setSent((was) => was.filter((one) => one.n !== n));
    const notMade = (outcome: NotMarked) => {
      letGo();
      setFailed((was) => (was !== undefined && was.n > n ? was : { n, outcome }));
    };
    setFailed(undefined);
    setSent((was) => [...was, { n, ask, as, isMade: false }]);
    act({ mark: { project: ask.project, item: ask.ask, digest: ask.digest, mark: as } }).then(
      ({ outcome }) => {
        const waiting = waits.current;
        // The page went before the answer came.
        if (waiting === undefined) return;
        if ("done" in outcome) {
          setSent((was) => was.map((one) => (one.n === n ? { ...one, isMade: true } : one)));
          const wait = setTimeout(() => {
            waiting.delete(wait);
            letGo();
          }, SHOWN_WITHIN);
          waiting.add(wait);
        } else notMade(outcome);
      },
      () => {
        if (waits.current !== undefined) notMade({ not_known: {} });
      },
    );
  };

  return {
    mark,
    /** Whether a mark of `ask`, as it is shown now, is on its way. */
    isMarking: (ask: Ask): boolean =>
      sent.some(
        (one) =>
          one.ask.ask === ask.ask &&
          one.ask.project === ask.project &&
          one.ask.digest === ask.digest &&
          !(one.isMade && showsMark(one.as, ask, snapshot)),
      ),
    /** What the newest mark that was not made came to, until it is dismissed. */
    failed,
    dismissFailed: () => setFailed(undefined),
    /** Whether a mark waits for a computer that can't be reached, until that is dismissed. */
    isLate: !reached && sent.some((one) => !one.isMade && one.n > lateRead),
    dismissLate: () => setLateRead(last.current),
  };
}

/** **The hour the night before still lasts to**: "tomorrow" said before it is the morning to
 *  come, not the one after. */
const NIGHT_ENDS = 5;

/** **When a snooze chosen on the phone at `now` ends**, in seconds since 1970: the window's own
 *  times (`snoozeEnds`), but for a "tomorrow" said after midnight. */
export function snoozeUntil(chosen: Exclude<SnoozeFor, "new-ask">, now: Date): number | null {
  const isNight = chosen === "tomorrow" && now.getHours() < NIGHT_ENDS;
  const from = isNight ? new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1, 12) : now;
  return snoozeEnds(chosen, from);
}

/** The longest a timer may wait, in ms. */
const MOST_WAIT = 2 ** 31 - 1;

/**
 * **The home's clock, read again as each snooze ends** (#10455): the snapshot's own `now` until
 * the first snooze it holds runs out, then what that clock says by this phone's. So a snooze that
 * is over leaves the Snoozed list though the computer has sent nothing since.
 */
export function useSnoozeClock(snapshot: Snapshot): number {
  const [read, setRead] = useState<{ of: Snapshot; now: number }>();
  useEffect(() => {
    const came = Date.now();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const waitFrom = (now: number) => {
      const ends = (snapshot.marks?.snoozed ?? [])
        .map((one) => one.until)
        .filter((until) => until !== undefined && until > now);
      if (ends.length === 0) return;
      const next = Math.min(...ends.map(Number));
      const wait = (next - snapshot.now) * 1000 - (Date.now() - came);
      timer = setTimeout(
        () => {
          const passed = Math.floor((Date.now() - came) / 1000);
          const reads = snapshot.now + Math.max(0, passed);
          if (reads >= next) setRead({ of: snapshot, now: reads });
          waitFrom(reads);
        },
        Math.min(Math.max(wait, 0), MOST_WAIT),
      );
    };
    waitFrom(snapshot.now);
    return () => clearTimeout(timer);
  }, [snapshot]);
  return read?.of === snapshot ? read.now : snapshot.now;
}
