// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useMemo, useState } from "react";
import type { PoolSetupStanding, PoolSetupStepTime } from "../bindings";
import { READS, useRead } from "../reads";
import { clockNow } from "../rowClock";
import { everyWhileShown } from "../whileShown";
import { Button } from "../ui/button/Button";
import { Disclosure } from "../ui/disclosure/Disclosure";
import { StatusCell, type StatusTone } from "../ui/status/StatusItem";
import { TITLES } from "./ConnectStep";
import { stepSaid } from "./stepWords";

/**
 * **Where the pool's link stands, under its status bar** (#7865 part 1, the prototype's bar C):
 * a strip of the link's state, its try and the next, and its round trip, with the last link's
 * steps folded under it. What `purlis pool status` says, read from the links the window keeps;
 * every word is the window's own, never a step's or a cause's name from the log.
 */

const STATE: Record<string, { said: string; tone: StatusTone }> = {
  linked: { said: "Linked", tone: "success" },
  connecting: { said: "Connecting", tone: "waiting" },
  unreachable: { said: "Unreachable", tone: "waiting" },
  // No stop of purlis's (ui-copy R-170): the machine would not take the link.
  refused: { said: "Turned away", tone: "failed" },
  "host-key-changed": { said: "Host key changed", tone: "failed" },
  "key-changed": { said: "Runner key changed", tone: "failed" },
  "runner-gone": { said: "Runner gone", tone: "failed" },
  "not-linked": { said: "Not linked now", tone: "quiet" },
};

const OUTCOME: Record<string, string> = {
  refused: "failed",
  cancelled: "cancelled",
  gave_up: "gave up",
};

/** A step of the last link, in words, with how long it took. */
function took(step: PoolSetupStepTime, pool: string): string {
  const what = stepSaid(step.step, pool);
  return step.outcome === "done"
    ? `${what}: ${step.ms} ms`
    : `${what}: ${OUTCOME[step.outcome] ?? "ended"} after ${step.ms} ms`;
}

/** What the last check of the pool's machine found, in the window's words. */
function lastCheck(found: string): string {
  if (found === "passed") return "Last check: passed";
  const title = TITLES[found];
  return title ? `Last check: ${title}` : "Last check found a problem";
}

/**
 * **The milliseconds to the next try**, counted down here between reads, every second while the
 * window is shown: from the window's clock (`rowClock.ts`), which a story pins.
 */
function useLeft(ms: number | null): number | null {
  // The moment it is due, from the moment it was said.
  const due = useMemo(() => (ms === null ? null : clockNow() + ms), [ms]);
  const [, setBeat] = useState(0);
  useEffect(() => {
    if (due === null) return;
    return everyWhileShown(1000, () => setBeat((was) => was + 1));
  }, [due]);
  return due === null ? null : Math.max(0, due - clockNow());
}

export function LinkStrip({
  pool,
  standing,
  onTryNow,
}: {
  pool: string;
  standing: PoolSetupStanding;
  onTryNow: () => void;
}) {
  const state = STATE[standing.state] ?? { said: "Not known", tone: "quiet" as const };
  const left = useLeft(standing.next_try_in_ms);
  return (
    <section aria-label={`Link to pool ${pool}`} className="pool-setup-link">
      <div className="pool-setup-link-row">
        <StatusCell variant="pill" tone={state.tone} strong>
          {state.said}
        </StatusCell>
        {standing.attempt > 0 && <StatusCell>Try {standing.attempt}</StatusCell>}
        {left !== null && (
          <StatusCell tone="waiting">
            {left > 0 ? `Next try in ${Math.ceil(left / 1000)} s` : "Trying again now"}
          </StatusCell>
        )}
        {standing.rtt_ms !== null && <StatusCell>Round trip {standing.rtt_ms} ms</StatusCell>}
        {standing.last_found && <StatusCell>{lastCheck(standing.last_found)}</StatusCell>}
        {standing.state === "unreachable" && (
          <Button variant="secondary" size="sm" onPress={onTryNow}>
            Try now
          </Button>
        )}
      </div>
      {standing.last_link.length > 0 && (
        <Disclosure label="Last link" size="sm">
          <ul className="pool-setup-link-steps">
            {standing.last_link.map((step, at) => (
              <li key={`${at}-${step.step}`}>{took(step, pool)}</li>
            ))}
          </ul>
        </Disclosure>
      )}
    </section>
  );
}

/** How often the strip asks again: the window counts the seconds between. */
export const ASK_AGAIN_MS = 2000;

/**
 * **The strip for pool `pool`, read from the window's links**: asked as it is drawn and every
 * {@link ASK_AGAIN_MS} after, and nothing until the first answer.
 */
export function PoolLinkStrip({ pool, onTryNow }: { pool: string; onTryNow: () => void }) {
  const [asked, setAsked] = useState(0);
  useEffect(() => everyWhileShown(ASK_AGAIN_MS, () => setAsked((was) => was + 1)), []);
  const standing = useRead(READS.poolSetupStanding(pool), asked);
  return standing ? <LinkStrip pool={pool} standing={standing} onTryNow={onTryNow} /> : null;
}
