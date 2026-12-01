// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import type { StartStep } from "./bindings";
import { clockNow } from "./rowClock";
import { everyWhileShown } from "./whileShown";

/**
 * **The step a Start is on, and the seconds since it began, from its first second** (#7865 part
 * 2, #8489): read at once as `running` turns on, then each second while the window is shown,
 * from the window's clock (`rowClock.ts`), which a story pins. Start chat and Pool setup's
 * Create both read their Start this way.
 *
 * `keepLast` keeps the last step said through a read of none, as a start between steps does
 * (Start chat). Without it a read of none clears it, so a line says only what is under way now
 * (Pool setup: a download that has ended is not said to go on).
 */
export function useStepUnderWay(
  running: boolean,
  readStep: (() => Promise<StartStep | null>) | undefined,
  keepLast: boolean,
): { step: StartStep | undefined; seconds: number | undefined } {
  const [startedAt, setStartedAt] = useState(() => (running ? clockNow() : undefined));
  const [step, setStep] = useState<StartStep | undefined>();
  const [wasRunning, setWasRunning] = useState(running);
  if (running !== wasRunning) {
    setWasRunning(running);
    setStartedAt(running ? clockNow() : undefined);
    setStep(undefined);
  }
  const [, setBeat] = useState(0);
  useEffect(() => {
    if (startedAt === undefined) return;
    let left = false;
    const ask = () => {
      void (readStep?.() ?? Promise.resolve(null)).then(
        (now) => {
          if (left) return;
          if (now !== null) setStep(now);
          else if (!keepLast) setStep(undefined);
        },
        () => {},
      );
    };
    ask();
    const stop = everyWhileShown(1000, () => {
      setBeat((was) => was + 1);
      ask();
    });
    return () => {
      left = true;
      stop();
    };
  }, [startedAt, readStep, keepLast]);
  return {
    step,
    seconds:
      startedAt === undefined
        ? undefined
        : Math.max(0, Math.floor((clockNow() - startedAt) / 1000)),
  };
}
