// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useMemo, useState } from "react";
import type { PoolSetupStanding, PoolSetupStepTime } from "../bindings";
import { clockNow } from "../rowClock";
import { Button } from "../ui/button/Button";
import { Disclosure } from "../ui/disclosure/Disclosure";
import { StatusCell } from "../ui/status/StatusItem";
import { everyWhileShown } from "../whileShown";
import { TITLES } from "./ConnectStep";
import { Say } from "./parts";
import { type PoolState, type PoolStatus } from "./poolState";
import { stepSaid } from "./stepWords";

/**
 * **One status bar at the top of Pool setup** (#7191, #7865 part 1): the pool's state and what
 * can be done about it, in one place. Window notices and Settings › Pools only point here.
 *
 * **One source for the state** (the verdict's bar C, ruling of #8335's review): where the window
 * keeps a link to the pool, what that link says ([`PoolSetupStanding`], what `purlis pool status`
 * prints); only where it says nothing, Pool setup's own state (`poolState.ts`). Under the
 * headline, the link's try and the next, the last try's cause, its round trip and what the last
 * check found; the last link's steps are folded under them. Every word is the window's own, and a
 * step's or a cause's name it has no words for is shown as it is.
 */

/** The bar's states: Pool setup's five, and those a kept link adds. */
type BarState = PoolState | "linked" | "connecting" | "key-changed";

const TITLE: Record<BarState, string> = {
  linked: "Linked",
  connecting: "Connecting",
  unreachable: "Unreachable",
  // Not "Refused": a stop is "blocked" in the window's words (ui-copy R-170), and this is no
  // stop of purlis's: the machine or cluster would not take the pool.
  refused: "Not added",
  "host-key-changed": "Host key changed",
  "key-changed": "Runner key changed",
  "runner-gone": "Runner gone",
  "pool-forgotten": "Pool forgotten",
};

const TONE: Record<BarState, "news" | "attention" | "trouble"> = {
  linked: "news",
  connecting: "news",
  unreachable: "attention",
  refused: "trouble",
  "host-key-changed": "trouble",
  "key-changed": "trouble",
  "runner-gone": "attention",
  "pool-forgotten": "attention",
};

/** A kept link's state, as the bar names it: `not-linked` says nothing. */
const FROM_THE_LINK: Record<string, BarState> = {
  linked: "linked",
  connecting: "connecting",
  unreachable: "unreachable",
  refused: "refused",
  "host-key-changed": "host-key-changed",
  "key-changed": "key-changed",
  "runner-gone": "runner-gone",
};

/** Why the link's last try failed, in words (`steps.rs`'s `Cause`). */
const CAUSE: Record<string, string> = {
  unreachable: "couldn't reach it",
  refused: "it answered and refused",
  host_key_changed: "its host key changed",
  key_changed: "its runner's key changed",
  gone: "its runner is gone",
  handshake: "the link's greeting failed",
  timed_out: "it took too long",
  ended: "the connection ended",
};

const OUTCOME: Record<string, string> = {
  refused: "failed",
  cancelled: "cancelled",
  gave_up: "gave up",
};

/** **The bar's state**: the kept link's, else Pool setup's, else none. */
export function barStateOf(
  standing: PoolSetupStanding | undefined,
  status: PoolStatus | undefined,
): BarState | undefined {
  return (standing && FROM_THE_LINK[standing.state]) ?? status?.state;
}

/** Where the pool is: a machine with Docker, or a cluster's kubeconfig context. */
export type Where = { kind: "machine"; host: string } | { kind: "cluster"; context: string };

/**
 * The bar's headline. `link` is the kept link's last cause where the state is the link's: a made
 * pool the link was refused to was added, so it is never said to be not added.
 */
function headline(
  state: BarState,
  reason: string | undefined,
  where: Where,
  link: { cause: string | null } | undefined,
): string {
  const cluster = where.kind === "cluster";
  const name = cluster ? `the cluster (context ${where.context})` : where.host;
  if (state === "refused" && link !== undefined) {
    const why =
      link.cause && link.cause !== "refused" ? `: ${CAUSE[link.cause] ?? link.cause}` : "";
    return `${name} answered and turned the link away${why}. purlis stopped trying.`;
  }
  switch (state) {
    case "linked":
      return `purlis is linked to the runner on ${name}.`;
    case "connecting":
      return `purlis is reaching ${name}.`;
    case "unreachable":
      return `purlis can't reach ${name} and keeps trying.`;
    case "refused": {
      const why = reason ?? "no reason was given";
      return cluster
        ? `${capital(name)} did not take the pool: ${why}. purlis stopped trying.`
        : `${name} answered, and the pool was not added: ${why}. purlis stopped trying.`;
    }
    case "host-key-changed":
      return `${name} shows a different host key. purlis stopped and waits for your OK.`;
    case "key-changed":
      return `The runner on ${name} answered with another key than the one paired. purlis stopped.`;
    case "runner-gone":
      return `The runner on ${name} is gone. Its home volume, with your sign-ins, is still there.`;
    case "pool-forgotten":
      return "Forgotten on this desktop.";
  }
}

const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** A step of the last link, in words, with how long it took. */
function took(step: PoolSetupStepTime, pool: string): string {
  const what = stepSaid(step.step, pool);
  return step.outcome === "done"
    ? `${what}: ${step.ms} ms`
    : `${what}: ${OUTCOME[step.outcome] ?? step.outcome} after ${step.ms} ms`;
}

/** What the last check of the pool's machine found, in the window's words. */
function lastCheck(found: string): string {
  return found === "passed" ? "Last check passed" : `Last check: ${TITLES[found] ?? found}`;
}

/**
 * **The milliseconds to the next try**, counted down between reads, every second while the window
 * is shown: from the window's clock (`rowClock.ts`), which a story pins.
 */
function useLeft(ms: number | null | undefined): number | null {
  // The moment it is due, from the moment it was said.
  const due = useMemo(() => (ms == null ? null : clockNow() + ms), [ms]);
  const [, setBeat] = useState(0);
  useEffect(() => {
    if (due === null) return;
    return everyWhileShown(1000, () => setBeat((was) => was + 1));
  }, [due]);
  return due === null ? null : Math.max(0, due - clockNow());
}

export function PoolStatusBar({
  pool,
  where,
  status,
  standing,
  onTryNow,
  onCheckPool,
  onCheckKey,
  onRemake,
  onForget,
}: {
  pool: string;
  /** What the pool is on: a host the person named, or a cluster's kubeconfig context. */
  where: Where;
  /** Pool setup's own state of the pool, where it has one. */
  status?: PoolStatus;
  /** What the link the window keeps to the pool says, where it keeps one (#7865). */
  standing?: PoolSetupStanding;
  onTryNow: () => void;
  onCheckPool: () => void;
  onCheckKey: () => void;
  onRemake: () => void;
  onForget: () => void;
}) {
  const state = barStateOf(standing, status);
  const left = useLeft(state === "unreachable" ? standing?.next_try_in_ms : null);
  if (state === undefined || state === "pool-forgotten") return null;
  const linked = standing !== undefined && FROM_THE_LINK[standing.state] !== undefined;
  const cause = state === "unreachable" ? standing?.cause : null;
  return (
    <section aria-label={`Pool ${pool}`} className="pool-setup-statusbar">
      <Say
        tone={TONE[state]}
        title={`${linked && state === "refused" ? "Turned away" : TITLE[state]}: pool ${pool}`}
        actions={
          <>
            {state === "unreachable" && (
              <Button variant="primary" onPress={onTryNow}>
                Try now
              </Button>
            )}
            {(state === "refused" || state === "key-changed") && (
              <Button variant="primary" onPress={onCheckPool}>
                Check pool
              </Button>
            )}
            {state === "host-key-changed" && (
              <Button variant="primary" onPress={onCheckKey}>
                Check the new key
              </Button>
            )}
            {state === "runner-gone" && (
              <Button variant="primary" onPress={onRemake}>
                Make the runner again
              </Button>
            )}
            <Button variant="secondary" onPress={onForget}>
              Forget pool…
            </Button>
          </>
        }
      >
        <p>{headline(state, status?.reason, where, linked ? standing : undefined)}</p>
        {linked && standing && (
          <div className="pool-setup-link">
            <div className="pool-setup-link-row">
              {standing.attempt > 0 && <StatusCell>Try {standing.attempt}</StatusCell>}
              {left !== null && (
                <StatusCell tone="waiting">
                  {left > 0 ? `Next try in ${Math.ceil(left / 1000)} s` : "Trying again now"}
                </StatusCell>
              )}
              {cause && <StatusCell>Last try: {CAUSE[cause] ?? cause}</StatusCell>}
              {standing.rtt_ms !== null && <StatusCell>Round trip {standing.rtt_ms} ms</StatusCell>}
              {standing.last_found && <StatusCell>{lastCheck(standing.last_found)}</StatusCell>}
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
          </div>
        )}
      </Say>
    </section>
  );
}
