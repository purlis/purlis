// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useSyncExternalStore } from "react";
import { commands, type UsageDataStanding, type UsageDataTerms } from "../bindings";

/**
 * **Usage data as Settings shows it** (#10708, spec #10702): what the core holds, read each time
 * the page is opened and as the window comes to the front, since a send may have left meanwhile.
 * The core keeps the answer and decides what is sent (`purlis_core::usagedata`).
 */
export type Standing = UsageDataStanding & {
  /** What this build asks and would send (#10707): none in a build with no recipient. */
  question?: { asks: boolean; terms: UsageDataTerms; sample: string } | null;
};

export type HeldHere = {
  /** What the core said, or none until it has and where it could not. */
  standing: Standing | undefined;
  /** Why it could not be read, in the core's words. */
  unread: string | undefined;
  /** Why the last answer could not be kept, in the core's words. */
  trouble: string | undefined;
  /** An answer being kept, drawn as the person's already. */
  choosing: boolean | undefined;
  /**
   * Every ID the last no deleted, oldest first, until the person closes the offer to have what was
   * sent under them deleted. **In this window's memory alone, and never written anywhere**: the
   * core tells them once and keeps them nowhere.
   */
  deleted: readonly string[];
};

const FRESH: HeldHere = {
  standing: undefined,
  unread: undefined,
  trouble: undefined,
  choosing: undefined,
  deleted: [],
};

let held: HeldHere = FRESH;
/** Counts what was asked of the core, so that an older reading never speaks over a newer one. */
let turn = 0;
/** One answer is kept at a time, in the order they were given. */
let keeping: Promise<void> = Promise.resolve();
const listeners = new Set<() => void>();

function become(next: Partial<HeldHere>): void {
  held = { ...held, ...next };
  for (const listener of listeners) listener();
}

const failed = (err: unknown) => ({ status: "error" as const, error: String(err) });

async function read(): Promise<void> {
  const mine = ++turn;
  const said = await commands.usageData().catch(failed);
  if (mine !== turn) return;
  if (said.status === "error") become({ standing: undefined, unread: said.error });
  // Only the core's own shape is what it holds.
  else if (said.data) become({ standing: said.data, unread: undefined });
}

const readAgain = () => void read();

function listen(listener: () => void): () => void {
  if (listeners.size === 0) {
    readAgain();
    window.addEventListener("focus", readAgain);
  }
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) window.removeEventListener("focus", readAgain);
  };
}

export function useUsageDataHere(): HeldHere {
  return useSyncExternalStore(listen, () => held);
}

/** Keeps the person's answer. Where the core cannot, what it still holds is shown, with why. */
export function answerHere(yes: boolean): Promise<void> {
  become({ choosing: yes, trouble: undefined });
  keeping = keeping.then(async () => {
    // Every control leaves this call (`void`), so a call that fails is said, not thrown.
    const kept = await commands.answerUsageData(yes).catch(failed);
    if (kept.status === "error") become({ trouble: kept.error });
    else {
      const ids: unknown = kept.data;
      if (Array.isArray(ids) && ids.length > 0)
        become({ deleted: [...held.deleted, ...(ids as string[])] });
    }
    await read();
    become({ choosing: undefined });
  });
  return keeping;
}

/** The person closed the offer: the IDs are gone from here too. */
export function forgetDeletedIds(): void {
  become({ deleted: [] });
}

/** Forgets what this launch read and was told, as a new launch would. For tests and stories. */
export function forgetUsageDataHere(): void {
  turn += 1;
  keeping = Promise.resolve();
  become(FRESH);
}
