// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The last tabs shown keep their chats' terminals** (#4735, part of #4724; #8820).
 *
 * A tab switch draws the pane again for another chat (`SessionPane`). It used to dispose the
 * terminal of the chat it left and close that chat's view, so switching back started a new
 * terminal, opened a new view and was sent the screen again: a person felt that as a pane that
 * took its time to come back, and as keys that lagged until it had.
 *
 * So the chats shown last across the window, in every project, keep their terminal and their
 * view when the pane leaves them. A kept terminal is held here, its element in no document, the
 * way a kept project's view is (`projectShown.tsx`): nothing lays it out or paints it, and it
 * goes on taking what its program writes. Switching back puts that element in the pane again,
 * with its screen as it is now and nothing to start or replay.
 *
 * **Chats that leave the screen together are kept, and let go of, together**: a tab's panes
 * come back as one, so keeping some of them would still start the rest. And what is let go of
 * is decided once every pane of a switch has said what it shows, never between two of them:
 * showing a tab's first pane used to let go of its second's terminal, a moment before the
 * second asked for it (#8820).
 *
 * **The bound.** A kept terminal goes on parsing its chat's output, so what is kept is:
 *
 * - the chats that left the screen last, however many panes they were in. It is one tab's
 *   panes, which the window was parsing and painting a moment before, so keeping them costs
 *   less than showing them did;
 * - and the ones that left before those, the latest first, while they and all the chats on
 *   screen come to at most {@link KEPT_CHATS}. The first that do not fit are let go of, with
 *   everything older.
 *
 * So the window holds the tab in front and the one before it, or {@link KEPT_CHATS} chats where
 * those are fewer, and never more for how many chats or tabs it has. With one chat to a tab,
 * showing a fourth lets go of the least recently shown. A terminal let go of is disposed and
 * its view closed, and showing its chat again starts a new one.
 *
 * A chat whose pane is still drawn, in a project kept off the window, is not held here: its
 * pane holds it. Only one whose pane let go of it is.
 */
export const KEPT_CHATS = 3;

/** A terminal held here, and how to let go of it: dispose it and close its view. */
export interface KeptTerminal {
  release(): void;
}

/** The chats on screen now. */
const onScreen = new Set<string>();
/** The chats that left the screen and may be kept: the ones that left together in one group,
 *  the latest group first. */
let left: Set<string>[] = [];
/** The group of the switch going on now, until it is settled. */
let leaving: Set<string> | undefined;
/** Whether what is kept is to be settled once this switch is over. */
let settling = false;
/** The kept terminals no pane is drawing, by chat. */
const held = new Map<string, KeptTerminal>();

/** The name of chat `session` of `plane` across the window: a session number is only half. */
export const keptKey = (plane: string, session: number) => `${plane}\n${session}`;

/** Chat `key` is on screen, until {@link chatLeft}. */
export function chatShown(key: string): void {
  for (const group of left) group.delete(key);
  onScreen.add(key);
  settleSoon();
}

/** Chat `key` is on screen no more. It is kept with the others that leave in the same switch. */
export function chatLeft(key: string): void {
  if (!onScreen.delete(key)) return;
  if (leaving === undefined) left.unshift((leaving = new Set()));
  leaving.add(key);
  settleSoon();
}

/**
 * Settles what is kept once the switch going on is over. React runs the effects of every pane
 * one commit takes down and puts up in one go, so a microtask is after the last of them.
 */
function settleSoon(): void {
  if (settling) return;
  settling = true;
  queueMicrotask(settle);
}

/** Lets go of every chat past the bound (see the module). */
function settle(): void {
  settling = false;
  leaving = undefined;
  left = left.filter((group) => group.size > 0);
  let chats = onScreen.size;
  const past = left.findIndex((group, at) => {
    chats += group.size;
    return at > 0 && chats > KEPT_CHATS;
  });
  if (past < 0) return;
  for (const group of left.splice(past)) for (const key of group) letGoOfKeptTerminal(key);
}

/**
 * Offers chat `key`'s terminal as its pane leaves it. Answers whether it is kept; one that is
 * not, the pane lets go of itself: a chat not among the last shown, or one already held.
 */
export function keepTerminal(key: string, terminal: KeptTerminal): boolean {
  if (held.has(key)) return false;
  if (!onScreen.has(key) && !left.some((group) => group.has(key))) return false;
  held.set(key, terminal);
  return true;
}

/** Takes chat `key`'s kept terminal back for a pane to draw, or none if it is not held. */
export function takeKeptTerminal<T extends KeptTerminal>(key: string): T | undefined {
  const terminal = held.get(key);
  held.delete(key);
  return terminal as T | undefined;
}

/** Lets go of chat `key`'s kept terminal, if it is held here: it starts again when next shown. */
export function letGoOfKeptTerminal(key: string): void {
  held.get(key)?.release();
  held.delete(key);
}

/** Lets go of every kept terminal and forgets what was shown: between tests. */
export function letGoOfKeptTerminals(): void {
  for (const terminal of held.values()) terminal.release();
  held.clear();
  onScreen.clear();
  left = [];
  leaving = undefined;
}
