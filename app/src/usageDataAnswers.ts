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
  /** Why the last no left the list of what was sent on this machine, in the core's words. */
  sentListLeft: string | undefined;
};

const FRESH: HeldUsageData = {
  standing: undefined,
  known: false,
  asks: false,
  trouble: undefined,
  deleted: [],
  sentListLeft: undefined,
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
  // Where a reading fails, what was read before it stands: what was never read is not asked about,
  // and what was answered since is not asked again.
  if (said?.status !== "ok") return become({ ...held, known: true });
  const standing = said.data ?? undefined;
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

/**
 * Keeps the person's answer. It is no longer asked for at once; where the core could not keep
 * it, it is asked for again, with why, and nothing was deleted.
 *
 * A no deletes the IDs from this machine and the core tells them this once, so they are held here
 * ({@link HeldUsageData}'s `deleted`).
 */
export async function answerUsageData(yes: boolean): Promise<void> {
  const mine = (answers += 1);
  become({ ...held, asks: false, trouble: undefined, sentListLeft: undefined });
  // Every control leaves this call (`void`), so a call that fails is said as trouble, not thrown.
  const kept = await commands
    .answerUsageData(yes)
    .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
  if (kept.status === "ok")
    become({
      ...held,
      deleted: [...held.deleted, ...kept.data.ids],
      sentListLeft: kept.data.sent_list_left ?? undefined,
    });
  // A newer answer speaks for itself.
  else if (answers === mine) become({ ...held, asks: true, trouble: kept.error });
  if (kept.status === "ok") await readUsageData();
}

/** Forgets what this launch read and was told, as a new launch would. For tests and stories. */
export function forgetUsageData(): void {
  reading = undefined;
  answers += 1;
  become(FRESH);
}
