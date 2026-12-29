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
 * - the last whole tab to leave the screen, however many panes it had. The window was parsing
 *   and painting those a moment before, so keeping them costs less than showing them did;
 * - what left the screen last while its tab stayed: the other panes as one is zoomed, or the
 *   chat a pane showed before. It takes no place from the tab above;
 * - and the ones that left before those, the latest first, while they and all the chats on
 *   screen come to at most {@link KEPT_CHATS}. The first that do not fit are let go of, with
 *   everything older. With one chat to a tab, showing a fourth lets go of the least recently
 *   shown.
 *
 * It is a bound in tabs, whatever the number of chats and tabs the window has, and not a number
 * of terminals: a tab may have any number of panes. **Nor is it all the window parses.** A chat
 * whose pane is still drawn, in a project kept off the window, is not held here: its pane holds
 * it. Up to three projects behind the one in front stay drawn (`KEPT_DRAWN`,
 * `projectShown.tsx`), each with every pane of its front tab. So at the most the window parses
 * the front tabs of four projects, and what is kept here beside them.
 *
 * **A chat whose pane is closed is let go of there and then** (`PlaneView`): going back to
 * its tab does not show it again. A terminal let go of is disposed and its view closed, and
 * showing its chat again starts a new one.
 */
export const KEPT_CHATS = 3;

/** A terminal held here, and how to let go of it: dispose it and close its view. */
export interface KeptTerminal {
  release(): void;
}

/** The chats on screen now. */
const onScreen = new Set<string>();
/** The chats that were on screen as the last switch was settled. */
let wasOnScreen: ReadonlySet<string> = new Set();
/** Chats that left the screen together, and whether they were all there was on it: a whole tab,
 *  and not some panes of one that stayed. */
interface Group {
  chats: Set<string>;
  whole: boolean;
}
/** The chats that left the screen and may be kept, the latest group first. */
let left: Group[] = [];
/** The group of the switch going on now, until it is settled. */
let leaving: Group | undefined;
/** Whether what is kept is to be settled once this switch is over. */
let settling = false;
/** The kept terminals no pane is drawing, by chat. */
const held = new Map<string, KeptTerminal>();

/** The name of chat `session` of `plane` across the window: a session number is only half. */
export const keptKey = (plane: string, session: number) => `${plane}\n${session}`;

/** Chat `key` is on screen, until {@link chatLeft}. */
export function chatShown(key: string): void {
  for (const { chats } of left) chats.delete(key);
  onScreen.add(key);
  settleSoon();
}

/** Chat `key` is on screen no more. It is kept with the others that leave in the same switch. */
export function chatLeft(key: string): void {
  if (!onScreen.delete(key)) return;
  if (leaving === undefined) left.unshift((leaving = { chats: new Set(), whole: true }));
  leaving.chats.add(key);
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
  if (leaving !== undefined) leaving.whole = ![...onScreen].some((key) => wasOnScreen.has(key));
  leaving = undefined;
  wasOnScreen = new Set(onScreen);
  left = left.filter(({ chats }) => chats.size > 0);
  const lastWhole = left.find(({ whole }) => whole);
  let room = KEPT_CHATS - onScreen.size;
  left = left.filter((group, at) => {
    room -= group.chats.size;
    if (at === 0 || group === lastWhole || room >= 0) return true;
    for (const key of group.chats) release(key);
    return false;
  });
}

/**
 * Offers chat `key`'s terminal as its pane leaves it. Answers whether it is kept; one that is
 * not, the pane lets go of itself: a chat not among the last shown, or one already held.
 */
export function keepTerminal(key: string, terminal: KeptTerminal): boolean {
  if (held.has(key)) return false;
  if (!onScreen.has(key) && !left.some(({ chats }) => chats.has(key))) return false;
  held.set(key, terminal);
  return true;
}

/** Takes chat `key`'s kept terminal back for a pane to draw, or none if it is not held. */
export function takeKeptTerminal<T extends KeptTerminal>(key: string): T | undefined {
  const terminal = held.get(key);
  held.delete(key);
  return terminal as T | undefined;
}

/** Disposes chat `key`'s terminal and closes its view, if it is held here. */
function release(key: string): void {
  held.get(key)?.release();
  held.delete(key);
}

/** Lets go of chat `key`'s kept terminal, if it is held here: it starts again when next shown,
 *  and takes no place among the kept until then. */
export function letGoOfKeptTerminal(key: string): void {
  release(key);
  for (const { chats } of left) chats.delete(key);
}

/** Lets go of every kept terminal and forgets what was shown: between tests. */
export function letGoOfKeptTerminals(): void {
  for (const terminal of held.values()) terminal.release();
  held.clear();
  onScreen.clear();
  wasOnScreen = new Set();
  left = [];
  leaving = undefined;
}
