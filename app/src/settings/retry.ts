// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useSyncExternalStore } from "react";

/**
 * **Try again, after Back** (#10002, spec #9987 § Back to the chat): a chat Settings was entered
 * from, and left by its Back, offers one press that types {@link TRY_AGAIN} into its input,
 * never sent. After a change to a group that applies only at a chat's start
 * (`catalogue.ts`'s `startsOnly`), the press restarts the chat first, and the words go into the
 * new run once it waits for the person. Nothing is retried by itself.
 *
 * Held for the window's life, by project and chat: an offer stands until it is pressed or put
 * away, and one waiting on a restart follows the chat into the session it restarted as.
 */

/** What Try again types into the chat's input. */
export const TRY_AGAIN = "Try again";

/**
 * What a chat offers or is owed: the press, and whether it restarts first; a restart asked for,
 * which nothing is typed into while it runs on; or the words, owed to the run the restart
 * started, which is typed once it waits for the person.
 */
export type Retry = { kind: "offer"; restart: boolean } | { kind: "restarting" } | { kind: "owed" };

let held = new Map<string, Retry>();
const listeners = new Set<() => void>();

const keyOf = (plane: string, session: number) => `${plane}\u0000${session}`;

function put(plane: string, session: number, retry: Retry | undefined): void {
  const next = new Map(held);
  if (retry === undefined) next.delete(keyOf(plane, session));
  else next.set(keyOf(plane, session), retry);
  held = next;
  for (const listener of listeners) listener();
}

/** **Back left Settings for chat `session` of `plane`**: it offers Try again, restarting first
 *  where `restart`. */
export function offerRetry(plane: string, session: number, restart: boolean): void {
  put(plane, session, { kind: "offer", restart });
}

/** The press was made, or the offer put away: nothing more is offered or owed. */
export function dropRetry(plane: string, session: number): void {
  put(plane, session, undefined);
}

/** Restart chat and try again was pressed: nothing is typed into the run that is ending, and
 *  the words are owed to the run the restart starts. */
export function retryAfterRestart(plane: string, session: number): void {
  put(plane, session, { kind: "restarting" });
}

/** The restart Try again asked for was refused: the press is offered again, as it was. */
export function retryRestartRefused(plane: string, session: number): void {
  if (held.get(keyOf(plane, session))?.kind === "restarting")
    put(plane, session, { kind: "offer", restart: true });
}

/** Typing the words owed after a restart failed: the plain press is offered, to try again. */
export function retryTypingFailed(plane: string, session: number): void {
  if (held.get(keyOf(plane, session))?.kind === "owed")
    put(plane, session, { kind: "offer", restart: false });
}

/** **Chat `was` restarted as `to`**: a restart Try again asked for owes the new run its words;
 *  an offer not yet pressed stays an offer, with no restart of its own, since the new run
 *  already starts on what was changed. */
export function retryFollowsRestart(plane: string, was: number, to: number): void {
  const retry = held.get(keyOf(plane, was));
  if (retry === undefined || was === to) return;
  put(plane, was, undefined);
  put(
    plane,
    to,
    retry.kind === "restarting" ? { kind: "owed" } : { kind: "offer", restart: false },
  );
}

/** What chat `session` of `plane` offers or is owed, redrawn as it changes. */
export function useRetry(plane: string, session: number): Retry | undefined {
  return useSyncExternalStore(subscribe, () => held.get(keyOf(plane, session)));
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Forgets every offer: a fresh window's state, for tests. */
export function forgetRetries(): void {
  held = new Map();
  for (const listener of listeners) listener();
}
