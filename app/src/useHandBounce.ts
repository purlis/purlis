// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { type BounceEvent, type Holds, reduceBounce, type Schedule, STILL } from "./handBounce";
import { useNotificationPrefs } from "./notificationPrefs";
import { type HeldNow, nowStore } from "./nowStore";
import { quietNow } from "./quiet";
import type { Bounce } from "./RegionFrame";
import { motionReduced } from "./theme/motion";

/**
 * **The ✋'s bounce in one project's view** (#6343, ADR 0121 amended 2026-11-12): the schedule of
 * `handBounce.ts`, fed by its timer and by what the view is told.
 *
 * - `waiting`: whether a Blocking ask waits in this project (the ✋'s count is above 0).
 * - `arrived`: a number that goes up as asks arrive here (`useAsksArrival`'s `here`).
 * - `answered`: the newest answer noted in this project (`useAnswered`); a new one is an answer.
 * - `opened`: whether Asks is open in this project, in front; its opening resets the backoff.
 * - `inFront`: whether this project is the one in front; behind it, nothing bounces.
 *
 * How often it reminds is the person's Remind me (`notificationPrefs.ts`), followed as it changes.
 *
 * The holds are read as a bounce would play, never drawn from: Quiet as the core said it last,
 * reduced motion, and whether this window has the focus. The bounce is put in `into`, from its
 * start until `onBounced` is told its animation ended. **The schedule is no state of React's**
 * (#11108): a reminder that comes due draws the bars that read `into`, and nothing besides.
 */
export function useHandBounce({
  waiting,
  arrived,
  answered,
  opened,
  inFront,
  into,
}: {
  waiting: boolean;
  arrived: number;
  answered: unknown;
  opened: boolean;
  inFront: boolean;
  into: HeldNow<Bounce>;
}): void {
  const { remind } = useNotificationPrefs();
  const [schedule] = useState(() => nowStore<Schedule>({ ...STILL, remind }));
  const [ended] = useState(() => nowStore(0));
  const front = useRef(inFront);
  useEffect(() => {
    front.current = inFront;
  }, [inFront]);
  const holds = useCallback(
    (): Holds => ({
      quiet: quietNow().quiet,
      reduced: motionReduced(),
      behind: !front.current || !document.hasFocus(),
    }),
    [],
  );
  const tell = useCallback(
    (event: BounceEvent) => schedule.change((was) => reduceBounce(was, event)),
    [schedule],
  );

  // Before the effects below tell it anything, so none of what they tell goes unheard.
  useLayoutEffect(() => {
    const bounced = () => ended.change(() => schedule.held().bounces);
    const show = () => {
      const view = schedule.held().bounces > ended.held() ? "asks" : undefined;
      into.change((was) =>
        was.view === view && was.onBounced === bounced ? was : { view, onBounced: bounced },
      );
    };
    show();
    const stops = [schedule.subscribe(show), ended.subscribe(show)];
    return () => {
      for (const stop of stops) stop();
    };
  }, [ended, into, schedule]);

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let set: number | null = null;
    const follow = () => {
      const { due } = schedule.held();
      if (due === set) return;
      set = due;
      clearTimeout(timer);
      if (due === null) return;
      // Told no earlier than it was due, so a timer that fires a hair early still moves it on.
      timer = setTimeout(
        () => tell({ kind: "tick", at: Math.max(Date.now(), due), holds: holds() }),
        Math.max(0, due - Date.now()),
      );
    };
    follow();
    const stop = schedule.subscribe(follow);
    return () => {
      stop();
      clearTimeout(timer);
    };
  }, [holds, schedule, tell]);

  useEffect(() => tell({ kind: "waiting", waiting, at: Date.now() }), [waiting, tell]);
  useEffect(() => tell({ kind: "remind", remind, at: Date.now() }), [remind, tell]);

  // Each of these is told on a change, never as it is first read.
  const seen = useRef({ arrived, answered, opened });
  useEffect(() => {
    const was = seen.current;
    seen.current = { arrived, answered, opened };
    const at = Date.now();
    if (arrived !== was.arrived) tell({ kind: "arrived", at, holds: holds() });
    if (answered !== was.answered) tell({ kind: "answered", at });
    if (opened && !was.opened) tell({ kind: "opened", at });
  }, [arrived, answered, opened, tell, holds]);
}
