// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What is half written in a reply box of Asks, held outside its row** (#11265), so that it
 * outlives the ask. A row is keyed by its ask, and an ask goes when its chat moves on or it is
 * answered elsewhere: the words stay here, and Asks draws their row as one that can no longer be
 * sent, until the person throws them away. Kept for as long as the project is open in this window.
 */
import { createContext, useCallback, useContext, useSyncExternalStore } from "react";
import type { Shown } from "./bindings";
import { askKey, onForgetInbox, type Listed } from "./inboxRules";

/** An ask whose box holds words, as it was when the first of them was typed. */
export type Held = { ask: Listed; gone: boolean };

/** One name for an ask's wait, however many of that name there have been. */
const waitOf = (ask: Shown) => askKey({ ...ask, nth: undefined } as Listed);

const holdsWords = (text: string) => text.trim() !== "";

/**
 * **Whether `now` is still the wait `was` was typed for.** A chat's wait on a reply has one name
 * after every turn, so the turn tells them apart: words typed for one are never sent as the
 * answer to the next, even where the chat says the same again. Within a turn, a message read
 * late is the same wait, and a different one is not.
 */
export const sameWait = (was: Shown, now: Shown) => {
  if (was.session !== now.session || was.ask !== now.ask) return false;
  if (was.source !== "question") return true;
  if ((was.turn ?? null) !== (now.turn ?? null)) return false;
  const said = was.last_message ?? null;
  return said === (now.last_message ?? null) || (said === null && was.turn != null);
};

export function createDrafts() {
  const texts = new Map<string, string>();
  /** Why each box's last send was refused. */
  const refusals = new Map<string, string>();
  /** The sends on their way, and whether each box was written afresh since. */
  const flights = new Map<string, { sent: string; afresh: boolean }>();
  /** How many of each wait's boxes have gone: a later wait of the same name is a row of its own. */
  const counts = new Map<string, number>();
  let held: readonly Held[] = [];
  const readers = new Set<() => void>();
  const write = (ask: Listed, text: string) => {
    const key = askKey(ask);
    texts.set(key, text);
    const flight = flights.get(key);
    if (flight !== undefined && !text.startsWith(flight.sent)) flight.afresh = true;
    const has = held.some((one) => askKey(one.ask) === key);
    // `held` is a new list only where a box starts or stops holding words, so typing draws the
    // box alone and never the list.
    if (holdsWords(text) && !has) held = [...held, { ask, gone: false }];
    else if (!holdsWords(text) && has) held = held.filter((one) => askKey(one.ask) !== key);
    // A reason is about the words: none outlives them, to be said of the next box.
    if (!holdsWords(text)) refusals.delete(key);
    changed();
  };
  const textOf = (ask: Listed) => texts.get(askKey(ask)) ?? "";
  const changed = () => {
    for (const reader of readers) reader();
  };
  return {
    subscribe: (reader: () => void) => {
      readers.add(reader);
      return () => void readers.delete(reader);
    },
    held: () => held,
    textOf,
    write,
    /** The box of `ask` is being sent, as `sent`: until that is settled, none sends it again. */
    sending: (ask: Listed, sent: string) => {
      flights.set(askKey(ask), { sent, afresh: false });
      refusals.delete(askKey(ask));
      changed();
    },
    busy: (ask: Listed) => flights.has(askKey(ask)),
    /** The send was refused, and why: the words stay, and with none there is no reason to keep. */
    refused: (ask: Listed, why: string) => {
      flights.delete(askKey(ask));
      if (holdsWords(textOf(ask))) refusals.set(askKey(ask), why);
      changed();
    },
    /** The refusal is done with. */
    clearRefusal: (ask: Listed) => {
      if (refusals.delete(askKey(ask))) changed();
    },
    refusalOf: (ask: Listed) => refusals.get(askKey(ask)),
    /**
     * `sent` was taken: it leaves the box, and nothing typed since does. A box written afresh
     * while it was on its way is left whole, even where the new words begin as the old did.
     */
    sent: (ask: Listed, sent: string) => {
      const afresh = flights.get(askKey(ask))?.afresh === true;
      flights.delete(askKey(ask));
      const text = textOf(ask);
      if (!afresh && text.startsWith(sent)) write(ask, text.slice(sent.length).trimStart());
      else changed();
    },
    /** The boxes of `keys` can no longer be sent, from now on. */
    gone: (keys: ReadonlySet<string>) => {
      if (!held.some((one) => !one.gone && keys.has(askKey(one.ask)))) return;
      held = held.map((one) => {
        if (one.gone || !keys.has(askKey(one.ask))) return one;
        counts.set(waitOf(one.ask), (one.ask.nth ?? 0) + 1);
        return { ...one, gone: true };
      });
      changed();
    },
    nthOf: (ask: Shown) => counts.get(waitOf(ask)) ?? 0,
  };
}

export type Drafts = ReturnType<typeof createDrafts>;

/**
 * **Each project's drafts**, held outside its view, which the window stops drawing once enough
 * other projects were visited. In memory, until the project is closed (`forgetDrafts`).
 */
const stores = new Map<string, Drafts>();
onForgetInbox(() => stores.clear());

export function draftsOf(plane: string): Drafts {
  const has = stores.get(plane);
  if (has !== undefined) return has;
  const made = createDrafts();
  stores.set(plane, made);
  return made;
}

/** `plane` was closed here: what was half written in it goes. */
export const forgetDrafts = (plane: string) => void stores.delete(plane);

/**
 * **A project's asks, with the ones gone from it whose boxes hold words**: `live`, each stamped
 * with its number where an earlier wait of its name is kept, and `kept`, marked `gone`. An ask in
 * `aside`, snoozed or cooling off, still waits: its words are held, unlisted, until it is back.
 */
export function withDrafts(
  asks: readonly Shown[],
  held: readonly Held[],
  nthOf: (ask: Shown) => number,
  aside: readonly Shown[],
): { live: readonly Listed[]; kept: readonly Listed[] } {
  const matched = new Set<Held>();
  const live = asks.map((ask): Listed => {
    const here = held.filter((one) => waitOf(one.ask) === waitOf(ask));
    const mine = here.find((one) => !one.gone && sameWait(one.ask, ask));
    if (mine !== undefined) matched.add(mine);
    const nth =
      mine === undefined
        ? Math.max(nthOf(ask), ...here.map((one) => (one.ask.nth ?? 0) + 1))
        : (mine.ask.nth ?? 0);
    return nth === 0 ? ask : { ...ask, nth };
  });
  const kept = held
    .filter((one) => !matched.has(one))
    .filter((one) => one.gone || !aside.some((ask) => sameWait(one.ask, ask)))
    .map((one): Listed => ({ ...one.ask, gone: true }));
  // The list as read where no row differs from it, so nothing that watches it runs again.
  const same = live.every((ask, at) => ask === asks[at]);
  return { live: same ? asks : live, kept };
}

export const DraftsContext = createContext<Drafts>(createDrafts());

/** The words in the box of `ask` and how to change them, and where its send stands. */
export function useDraft(ask: Listed) {
  const drafts = useContext(DraftsContext);
  const text = useSyncExternalStore(drafts.subscribe, () => drafts.textOf(ask));
  const busy = useSyncExternalStore(drafts.subscribe, () => drafts.busy(ask));
  const refusal = useSyncExternalStore(drafts.subscribe, () => drafts.refusalOf(ask));
  const setText = useCallback((to: string) => drafts.write(ask, to), [drafts, ask]);
  return { drafts, text, setText, busy, refusal };
}
