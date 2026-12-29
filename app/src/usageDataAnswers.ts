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
  /** Why the last answer could not be kept, in the core's words. */
  trouble: string | undefined;
  /**
   * Every ID a no deleted since this window opened, oldest first: the one way to have what was
   * sent under them deleted, which Settings offers. **In memory alone, never written anywhere.**
   */
  deleted: readonly string[];
};

const FRESH: HeldUsageData = {
  standing: undefined,
  known: false,
  asks: false,
  trouble: undefined,
  deleted: [],
};

let held: HeldUsageData = FRESH;
let reading: Promise<void> | undefined;
/** Counts the answers given, so a reading begun before one never speaks over it. */
let answers = 0;
const listeners = new Set<() => void>();

function become(next: HeldUsageData): void {
  held = next;
  for (const listener of listeners) listener();
}

/** Reads what the core holds. */
async function readUsageData(): Promise<void> {
  const before = answers;
  const said = await commands.usageData().catch(() => undefined);
  if (answers !== before) return;
  // What was never read is not asked about; what was stays as it was where a later reading fails.
  const standing = said?.status === "ok" ? (said.data ?? undefined) : held.standing;
  become({ ...held, standing, known: true, asks: standing?.question?.asks === true });
}

/** Whether this build has somewhere to send Usage data, as far as the core has said. */
export const hasARecipient = (): boolean => !!held.standing?.question;

/** What this machine holds of Usage data, read from the core the first time it is asked for. */
export function useUsageData(): HeldUsageData {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      reading ??= readUsageData();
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

/** Every ID `standing` holds, oldest first. */
const idsOf = (standing: UsageDataStanding | undefined): string[] =>
  standing ? [...standing.previous_ids, ...(standing.id === null ? [] : [standing.id])] : [];

/**
 * Keeps the person's answer. It is no longer asked for at once; where the core could not keep
 * it, it is asked for again, with why.
 *
 * A no deletes the IDs from this machine, so they are held here first, for {@link HeldUsageData}'s
 * `deleted`: the ones the core answers, or the ones last read where it answers none. A no can be
 * kept and still fail, on deleting the sent list, and its IDs are gone then too.
 */
export async function answerUsageData(yes: boolean): Promise<void> {
  const mine = (answers += 1);
  const before = idsOf(held.standing);
  become({ ...held, asks: false, trouble: undefined });
  // Every control leaves this call (`void`), so a call that fails is said as trouble, not thrown.
  const kept = await commands
    .answerUsageData(yes)
    .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
  await readUsageData();
  const told: unknown = kept.status === "ok" ? kept.data : undefined;
  const gone = Array.isArray(told) && told.length > 0 ? (told as string[]) : before;
  if (!yes && (kept.status === "ok" || held.standing?.sends === "said_no"))
    become({ ...held, deleted: [...new Set([...held.deleted, ...gone])] });
  if (kept.status === "error" && answers === mine) become({ ...held, trouble: kept.error });
}

/** Forgets what this launch read and was told, as a new launch would. For tests and stories. */
export function forgetUsageData(): void {
  reading = undefined;
  answers += 1;
  become(FRESH);
}
