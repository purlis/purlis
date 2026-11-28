// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { commands } from "./bindings";
import { changesAskedBefore } from "./commandOrder";

/**
 * **An identical read asked at once is asked once, and every caller gets its answer** (felt
 * speed round 2, H6).
 *
 * Every command the window sends enters the core through one queue on its main thread, so each
 * ask waits behind every ask before it, typing included. The window asked the same reads many
 * times in the same moment: `signingWaiting` seventeen times at once, each answered after about
 * 17 s of queueing, `chatSkills` four times, and one of each per pane for the rest of
 * {@link SHARED_READS}. An ask of one of those, with the same arguments as one it may share, is
 * handed that one's answer, an error included, instead of being sent again.
 *
 * Each read names how long an ask of it may be shared, its {@link Sharing}:
 *
 * - **`whileInFlight`**: with every identical ask until its answer lands. A later ask may be
 *   handed a read that started before it.
 * - **`withinOneTick`**: only with the identical asks made in the same tick, the run of the
 *   window's code before it next waits (one commit's effects, say). The entry is dropped as the
 *   tick ends, not as the answer lands, so an ask a tick later is sent to the core, which
 *   answers no ask with a read that started before it (`state_once`, `sandboxing.rs`, H15).
 *   It is the mode of a read that something outside its lane can change: a `settings` change on
 *   disk, a level confirmed, a policy accepted, a chat started, another window.
 *
 * Nothing is kept past the answer in either mode. In both, a read in a lane (`commandOrder.ts`)
 * asked after a change in that lane is never handed the answer of one asked before the change.
 * So after a `plane-changed` `settings` or a focus, each sandbox notice's ask of `sandboxState`
 * shares the one read asked in that same commit, and that read is sent after the change landed
 * on disk or the window came back: it shows it.
 */
export type Sharing = "whileInFlight" | "withinOneTick";

/**
 * The reads that are shared, each with its {@link Sharing}: each changes nothing the window
 * could see, so one answer serves every caller asking at once. Never a change, typing, a resize
 * or anything else with an effect of its own (the test holds none is a lane's change, writes a
 * lane's file or waits by design).
 */
export const SHARED_READS: ReadonlyMap<keyof typeof commands, Sharing> = new Map<
  keyof typeof commands,
  Sharing
>([
  // It forgets a branch folder that is gone as it reads: a tidy-up that one ask does as well as
  // seventeen.
  ["signingWaiting", "whileInFlight"],
  ["chatSkills", "whileInFlight"],
  ["chatSkillsMissing", "whileInFlight"],
  ["tasksSharingAFolder", "whileInFlight"],
  // Moved outside its lane by a chat started or another window's Allow, as the sandbox's state
  // is. Its asks at once are each pane's, a session apart, so sharing it longer
  // saved no ask (FS-G1b: one for a pane mounted, two panes' for a chat started).
  ["personaGrantsHeld", "withinOneTick"],
  // Asked by each sandbox notice at a focus and at a settings change, each notice at once
  // (FS-W0).
  ["sandboxState", "withinOneTick"],
  ["skillDrafts", "whileInFlight"],
]);

type Ask = (...args: unknown[]) => Promise<unknown>;

/** `ask`, its answer shared by every identical ask made while `sharing` allows. */
export function shared(command: string, ask: Ask, sharing: Sharing = "whileInFlight"): Ask {
  const shareable = new Map<string, Promise<unknown>>();
  return (...args: unknown[]) => {
    const key = `${changesAskedBefore(command, args)}\u0000${JSON.stringify(args)}`;
    const asked = shareable.get(key);
    if (asked !== undefined) return asked;
    const answer = ask(...args);
    shareable.set(key, answer);
    const done = () => {
      if (shareable.get(key) === answer) shareable.delete(key);
    };
    if (sharing === "withinOneTick") queueMicrotask(done);
    else answer.then(done, done);
    return answer;
  };
}

let sharing = false;

/**
 * Shares each of {@link SHARED_READS}, once, for the life of the window. After the answers are
 * timed (`answerWatch.ts`), so one shared answer is timed once, as the one ask the core was sent.
 */
export function shareTheReads(): void {
  if (sharing) return;
  sharing = true;
  const asks = commands as unknown as Record<string, Ask>;
  for (const [name, mode] of SHARED_READS)
    asks[name] = shared(name, asks[name].bind(commands), mode);
}
