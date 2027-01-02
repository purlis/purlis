// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useSyncExternalStore } from "react";
import { commands, type UsageDataStanding } from "./bindings";

/**
 * **Usage data as this machine holds it** (#10707, spec #10702), and the person's answer. The core
 * keeps the answer and decides whether there is one to ask for (`purlis_core::usagedata`); this
 * window only reads it and hands an answer on. It is apart from the answers about reports
 * (`reportAnswers.ts`): neither is ever read as the other.
 */
export type HeldUsageData = {
  /** What the core said, or none until it has and where it could not. */
  standing: UsageDataStanding | undefined;
  /** Whether the core has answered, if only that it could not: until then nothing is asked. */
  known: boolean;
  /** Whether the person is to be asked now. */
  asks: boolean;
  /** Why it could not be read the last time, in the core's words: `standing` may be out of date. */
  unread: string | undefined;
  /** Why the last answer could not be kept, in the core's words, while what stood before it does. */
  trouble: string | undefined;
  /** An answer being kept now, drawn as the person's already. */
  choosing: boolean | undefined;
  /**
   * Every ID a no deleted since this window opened, oldest first, until the person closes Settings'
   * offer of them or the window, whichever comes first: the one way to have what was sent under them deleted. **In memory alone, never
   * written anywhere.**
   */
  deleted: readonly string[];
  /** Why the last no left the list of what was sent on this machine, in the core's words. */
  sentListLeft: string | undefined;
};

const FRESH: HeldUsageData = {
  standing: undefined,
  known: false,
  asks: false,
  unread: undefined,
  trouble: undefined,
  choosing: undefined,
  deleted: [],
  sentListLeft: undefined,
};

let held: HeldUsageData = FRESH;
/** What stood when the last answer could not be kept, once that was read: `trouble` is about that
 *  alone. */
let stood: string | undefined;
let latest: Promise<void> | undefined;
/** Counts the readings, so an older one never speaks over a newer one or over an answer. */
let turn = 0;
/** One answer is kept at a time, in the order they were given: how many are not kept yet. */
let keeping: Promise<void> = Promise.resolve();
let unkept = 0;
/** Counts what tests and stories call a launch: an answer given in one says nothing in the next. */
let launch = 0;
const listeners = new Set<() => void>();

function become(next: Partial<HeldUsageData>): void {
  held = { ...held, ...next };
  held.asks = asksNow(held);
  for (const listener of listeners) listener();
}

/**
 * Whether to ask: the core says so, or a no could not be kept and the yes it was about still sends,
 * which the core has no reason to ask about. Never while an answer is being kept.
 */
function asksNow({ standing, choosing, trouble }: HeldUsageData): boolean {
  if (choosing !== undefined) return false;
  return standing?.question?.asks === true || (trouble !== undefined && standing?.sends === "yes");
}

/** Tells one yes from the next, whose ID is its own. */
const markOf = (standing: UsageDataStanding | undefined): string =>
  `${standing?.sends} ${standing?.id}`;

const failed = (err: unknown) => ({ status: "error" as const, error: String(err) });

/** Reads what the core holds. Settles once that, or something newer, is what is held. */
export function readUsageData(): Promise<void> {
  return (latest = readNow());
}

async function readNow(): Promise<void> {
  const mine = (turn += 1);
  const said = await commands.usageData().catch(failed);
  if (mine !== turn) return latest;
  // Where a reading fails, what was read before it stands: what was never read is not asked about,
  // and what was answered since is not asked again.
  if (said.status === "error") return become({ known: true, unread: said.error });
  const standing = said.data ?? undefined;
  become({
    standing,
    known: true,
    unread: undefined,
    // Another window was answered since: what this one could not keep is no longer the matter.
    ...(stood === undefined || markOf(standing) === stood ? {} : { trouble: undefined }),
  });
  stood ??= markOf(standing);
}

const recipientIn = ({ standing }: HeldUsageData): boolean =>
  standing !== undefined && standing.sends !== "no_recipient";

/** Whether this build has somewhere to send Usage data, as far as the core has said. */
export const hasARecipient = (): boolean => recipientIn(held);

/** {@link hasARecipient}, for what is drawn. */
export const useHasARecipient = (): boolean => recipientIn(useUsageData());

/** What this machine holds of Usage data, read from the core the first time it is asked for. */
export function useUsageData(): HeldUsageData {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      if (latest === undefined) void readUsageData();
      return () => listeners.delete(listener);
    },
    () => held,
  );
}

/**
 * Reads again as the window comes to the front, while something `asks`: another window may have
 * been answered since, and a no from this one must not undo that yes.
 */
export function useReadAgainInFront(asks: boolean): void {
  useEffect(() => {
    if (!asks) return;
    const read = () => void readUsageData();
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, [asks]);
}

/**
 * Keeps the person's answer, after any given before it. It is no longer asked for at once; where
 * the core could not keep it, what stood before it still does, and `trouble` says why.
 *
 * A no deletes the IDs from this machine and the core tells them this once, so they are held here
 * ({@link HeldUsageData}'s `deleted`). A yes given while a no is being kept is not taken: that no
 * is about to offer the IDs it deletes, and to say that usage data is off. A no always is.
 */
export function answerUsageData(yes: boolean): Promise<void> {
  if (yes && held.choosing === false) return keeping;
  unkept += 1;
  become({ choosing: yes, trouble: undefined });
  const mine = launch;
  return (keeping = keeping.then(() => keep(yes, mine)));
}

async function keep(yes: boolean, mine: number): Promise<void> {
  // Every control leaves this call (`void`), so a call that fails is said as trouble, not thrown.
  const kept = await commands.answerUsageData(yes).catch(failed);
  if (mine !== launch) return;
  if (kept.status === "ok")
    become({
      standing: held.standing && answered(held.standing, yes),
      deleted: [...held.deleted, ...kept.data.ids],
      sentListLeft: kept.data.sent_list_left ?? undefined,
    });
  await readUsageData();
  if (mine !== launch) return;
  unkept -= 1;
  // A newer answer speaks for itself.
  if (unkept > 0) return;
  stood = held.standing && markOf(held.standing);
  become({ choosing: undefined, trouble: kept.status === "error" ? kept.error : undefined });
}

/** `standing` once `yes` was kept, for as long as it cannot be read again. */
function answered(standing: UsageDataStanding, yes: boolean): UsageDataStanding {
  const { sends, question } = standing;
  return {
    ...standing,
    sends: sends === "no_recipient" ? sends : yes ? "yes" : "said_no",
    question: question && { ...question, asks: false },
  };
}

/** The person closed Settings' offer of the deleted IDs: they are gone from here too. */
export function forgetDeletedIds(): void {
  become({ deleted: [] });
}

/** Forgets what this launch read and was told, as a new launch would. For tests and stories. */
export function forgetUsageData(): void {
  latest = undefined;
  stood = undefined;
  turn += 1;
  launch += 1;
  keeping = Promise.resolve();
  unkept = 0;
  become(FRESH);
}
