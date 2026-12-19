// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the phone layout is drawn from, and all it may ask for** (#9763, ADR 0135): the home's
 * snapshot, whether the computer is reached, the acts of the client protocol, and three reads.
 * The stories and the demo stand sample data in (`sample.ts`); the link to a home does later.
 *
 * - **The protocol's shapes are written as the wire writes them** (`crates/client-protocol`,
 *   protocol 1.0), so a snapshot is drawn as it arrives. `home.test.ts` reads the crate's own
 *   recorded frames.
 * - **What protocol 1.0 does not send yet is apart, in {@link NotYetSent}** (#9913): names,
 *   finished work and the person's marks. The layout draws each only where the home reports it.
 * - **A read is masked by the home, or not shown** ({@link Read}): no screen here can be handed
 *   text the home could not mask, so none has to judge it.
 */
import type { ChangeMark, FileDiff } from "../bindings";

/** One answer an ask takes from this phone. */
export interface Choice {
  id: string;
  /** Its words, as the window draws them. */
  label: string;
  /** Whether it allows something, so it needs this phone's own unlock. */
  allows: boolean;
}

/** One ask that waits, as a phone is shown it. Times are in seconds. */
export interface Ask {
  project: string;
  ask: string;
  /** The number of the chat that asks. */
  chat: number;
  /** What an answer names, so it is bound to the ask as it was shown. */
  digest: string;
  /** The chat's name, under whoever started it. */
  chain?: string[];
  says: string;
  choices?: Choice[];
  /** Some answer to it is given on the computer alone. */
  answer_on_your_computer?: boolean;
  /** Why it is high risk, where it is. */
  risk?: string;
  since?: number;
  expires?: number;
  timed_out?: number;
}

/** One chat of the home. */
export interface Chat {
  chat: string;
  project: string;
  number?: number;
  run?: string;
  state: "running" | "ended";
  /** The last turn it began, as the home names it: a message names it (protocol 1.1). */
  turn?: string;
}

/** What the home holds, at one revision. */
export interface Snapshot {
  home: string;
  store: string;
  epoch: string;
  revision: number;
  /** The home's clock, which every age here is read against: a phone's own may differ. */
  now: number;
  chats: Chat[];
  asks: Ask[];
}

/** **What the home will report and protocol 1.0 does not** (ADR 0135 §2). */
export interface NotYetSent {
  /** A chat's name, by its id. */
  chatNames?: Readonly<Record<string, string>>;
  /** A project's name, by its id. */
  projectNames?: Readonly<Record<string, string>>;
  /** Finished work not looked at yet. */
  finished?: readonly Finished[];
  /** The person's marks. `quiet` may end by itself, at `until`. */
  marks?: { quiet?: { until?: number }; away?: { since: number } };
}

/** A chat that finished something. */
export interface Finished {
  chat: string;
  says: string;
  at: number;
}

/** Everything the layout draws. */
export interface Shown extends NotYetSent {
  snapshot: Snapshot;
  /** Whether the computer is reached now. Where it is not, the snapshot is the last one read. */
  reached: boolean;
}

/** The acts this layout makes. A stop and a message name the run they were made in, and a
 *  message the last turn read, so neither lands on a later one. */
export type Doing =
  | { answer: { project: string; chat: number; ask: string; digest: string; answer: string } }
  | { send: { chat: string; run: string; last_turn: string; words: string } }
  | { stop: { chat: string; run: string } };

/** What became of an act. */
export type Outcome =
  | { done: object }
  | { kept_for_the_retry: object }
  | { answered_elsewhere: { by: string } }
  | { changed: { ask?: Ask } }
  | { gone: object }
  | { too_old: object }
  | { refused: { why: string } }
  | { not_known: object };

export interface Acted {
  class: "done" | "nothing_done" | "not_known";
  outcome: Outcome;
}

/** The phone's proof that the person unlocked it for one act: the link's to make and read. */
export type Proof = string;

/** What came of asking the phone for its own unlock. */
export type Unlocked =
  { is: "unlocked"; proof: Proof } | { is: "declined" } | { is: "failed"; why: string };

/** **The phone's unlock for one act**: Face ID, a fingerprint or a passcode. Injected, so the
 *  layout holds no key and a story can say what it answers. */
export type Unlock = (doing: Doing) => Promise<Unlocked>;

/** **What a read gives**: the thing, every value the home handed out masked in it, or that it
 *  could not be masked, with nothing of it. */
export type Read<T> = { masked: true; shown: T } | { masked: false };

/** A chat's report, in its own words. */
export interface Report {
  /** Markdown, or nothing where the chat has reported nothing. */
  text?: string;
  at?: number;
}

/** One file a chat's branch changed. */
export interface ChangedFile {
  path: string;
  mark: ChangeMark;
  /** Where a renamed file came from. */
  from?: string;
  diff: FileDiff;
}

/** What a chat's branch changed. */
export interface Changes {
  /** The branch it is compared with. */
  base: string;
  files: readonly ChangedFile[];
}

/** A chat's terminal screen, as it stood. */
export interface Screen {
  /** Its bytes, escapes and all. */
  text: string;
  cols: number;
  rows: number;
}

/** **The home, as the layout reaches it.** A promise that rejects is a home that did not answer. */
export interface Home {
  /** Makes one act. `proof` is the phone's unlock, and is there for every act that needs one. */
  act: (doing: Doing, proof?: Proof) => Promise<Acted>;
  report: (chat: string) => Promise<Read<Report>>;
  changes: (chat: string) => Promise<Read<Changes>>;
  screen: (chat: string) => Promise<Read<Screen>>;
}

/** Whether this phone may allow the ask: the home sends an allowing choice only for a command
 *  it could show whole. */
export const mayAllow = (ask: Ask): boolean => (ask.choices ?? []).some((choice) => choice.allows);

/** **The asks in the order they are read**: what runs out soonest, then what has waited longest. */
export function inOrder(asks: readonly Ask[]): Ask[] {
  const ends = (ask: Ask) => (ask.timed_out === undefined ? (ask.expires ?? Infinity) : Infinity);
  const since = (ask: Ask) => ask.since ?? Infinity;
  const by = (a: number, b: number) => (a === b ? 0 : a < b ? -1 : 1);
  return [...asks].sort((a, b) => by(ends(a), ends(b)) || by(since(a), since(b)));
}

/** The chat `ask` is from, where the snapshot holds it. */
export const chatOf = (ask: Ask, chats: readonly Chat[]): Chat | undefined =>
  chats.find((chat) => chat.project === ask.project && chat.number === ask.chat);
