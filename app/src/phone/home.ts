// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the phone layout is drawn from, and all it may ask for** (#9763, ADR 0135): the home's
 * snapshot, whether the computer is reached, the acts of the client protocol, four reads, and the
 * two things it follows, a chat's screen and its conversation.
 * The stories and the demo stand sample data in (`sample.ts`); the link to a home does later.
 *
 * - **The protocol's shapes are written as the wire writes them** (`crates/client-protocol`,
 *   protocol 1.2), so a snapshot is drawn as it arrives. `home.test.ts` reads the crate's own
 *   recorded frames.
 * - **Names, finished work and the person's marks come in the snapshot** (protocol 1.2, #9913).
 *   The layout draws each only where the home reports it.
 * - **What the Chats tab needs comes on each chat and ask, and the projects and the computer's
 *   name in the snapshot** (protocol 1.4, #10098), each optional. The Chats tab groups and
 *   searches by them, and a row draws a chat's mark, time and last line only where they come
 *   (#9916).
 * - **A read is masked by the home, or not shown** ({@link Read}): no screen here can be handed
 *   text the home could not mask, so none has to judge it.
 * - **A change comes as its hunks with a few lines around each**, never a file whole
 *   ({@link DiffSent}), and is drawn with the window's diff ({@link drawn}).
 * - **A chat's terminal screen is watched, never typed into** (protocol 1.6, #9918): the home
 *   sends it whole, as masked text, each time it moves while it is open here ({@link ScreenSaid}).
 *   A screen the home could not mask takes the place of the one before it.
 * - **A chat's conversation is followed** where the home does that (protocol 1.8, #10351;
 *   `docs/phone-follow.md`): each entry is sent as it is said or changes ({@link FollowSaid}).
 */
import type { ChangeMark, FileDiff, GitHunk } from "../bindings";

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
  /** The chat that asks, by its id (protocol 1.4). */
  ask_chat?: string;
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
  /** Its name, as the window shows it (protocol 1.2). */
  name?: string;
  /** Its project's name (protocol 1.2). */
  project_name?: string;
  /** The workspace it works in, by the name it is filed under (protocol 1.4, #10098): none at
   *  the project's root. The Chats tab groups by it and never draws it: it is not masked. */
  workspace?: string;
  /** That workspace's name, masked (protocol 1.4). */
  workspace_name?: string;
  /** The chat that started it, by its id (protocol 1.4). */
  parent?: string;
  /** Whether it is a task, which owes the chat that started it a report (protocol 1.4). */
  kind?: "chat" | "task";
  /** Its Chat state, as the window's mark has it (protocol 1.4, ADR 0121). A word the phone
   *  does not know is drawn as `state` says. */
  chat_state?: string;
  /** When it last did something, in the home's time (protocol 1.4). */
  last?: number;
  /** The first line of what it said last, masked (protocol 1.4). */
  line?: string;
  /** Its persona and its harness, by name (protocol 1.4). */
  persona?: string;
  harness?: string;
  /** The branch of its own it works on, masked (protocol 1.4). */
  branch?: string;
  /** How much that branch changed (protocol 1.4). */
  changed?: { files: number; added: number; removed: number };
  /** The act of a phone that started it, by its id (#9914): none for any other chat. */
  action?: string;
}

/** A project a window of the home shows (protocol 1.4). */
export interface Project {
  project: string;
  /** Its name, masked. */
  name?: string;
  /** Whether a phone may start a chat in it now (#9914): none from a home that takes no start. */
  starts?: boolean;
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
  /** Finished work not looked at yet, newest first (protocol 1.2). */
  finished?: Finished[];
  /** The person's marks: `quiet` may end by itself, at `until` (protocol 1.2). */
  marks?: Marks;
  /** Each project a window of the home shows, with or without a chat (protocol 1.4). */
  projects?: Project[];
  /** The computer's name, as the person named it there (protocol 1.4). */
  home_name?: string;
  /** What the home takes this phone's signature by (protocol 1.10). */
  approves?: Approves;
}

/** What the home holds of this phone's keys for approvals, each named by its hash. */
export interface Approves {
  with: { approval_key: { key: string } } | { old_key: { until: number } } | { nothing: object };
  /** The new key that waits for the person's press at the computer. */
  waiting?: string;
}

/** A chat that finished a turn and waits for the person. */
export interface Finished {
  chat: string;
  /** The first line of what it said last, masked: none where the home could not mask it. */
  says?: string;
  at: number;
}

/** The person's marks, as the computer has them. */
export interface Marks {
  quiet?: { until?: number };
  away?: { since: number };
  /** Each ask that waits snoozed, on any client (protocol 1.3, #9757), and until when at
   *  the latest, where it has a time. */
  snoozed?: { project: string; ask: string; until?: number }[];
  /** Each ask that waits and was seen, on any client (protocol 1.3, #9757). */
  seen?: { project: string; ask: string }[];
}

/** **An answer this phone keeps for a day** (#9765): a Deny or a reply, made with or without
 *  signal, waiting to be sent, or with what it came to. Bound to the ask by its digest. */
export interface KeptAnswer {
  action: string;
  project: string;
  chat: number;
  ask: string;
  digest: string;
  /** The answer's words, and the ask's, on one line each. */
  label: string;
  says: string;
  /** What it came to, once the computer said, or once its day passed. */
  acted?: Acted;
}

/** Everything the layout draws. */
export interface Shown {
  snapshot: Snapshot;
  /** Whether the computer is reached now. Where it is not, the snapshot is the last one read. */
  reached: boolean;
  /** The answers this phone keeps for a day, oldest first, where it keeps any. */
  answers?: KeptAnswer[];
  /** Goes up each time the home says that every conversation kept here, but the one followed, is
   *  let go of: it learned a value to mask, or this phone was away too long to know. */
  forgotten?: number;
  /** What this phone approves with, or why it is reading only: none before the app has said. */
  approval?: Approval;
}

/** **What this phone approves with on its computer** (ADR 0136 as amended 2026-12-26), as the app
 *  decides it from its keys, the phone's own Face ID or Touch ID, and what the computer holds. */
export interface Approval {
  /** Which unlock the phone has: for the words alone. */
  unlock: "face" | "touch";
  /** Why it allows, replies, starts and sends nothing now. None while it does. */
  reads_only?:
    | "locked"
    | "not_set_up"
    | "off_for_purlis"
    | "none_here"
    /** The phone says that it can't be used now, for no reason above. */
    | "unavailable"
    /** The enrolled face or fingerprints changed, which ended the key. */
    | "key_gone"
    /** The computer holds no key of this phone's. */
    | "no_key"
    /** The new key waits for its press, and the old one is over. */
    | "waiting";
  /** Whether the phone pairs again once its Face ID or Touch ID is set up, as it has no key to
   *  approve with then. */
  pairs_again?: boolean;
  /** The change of an old key for a new one: to be taken, or waiting for the press. */
  step?: "offered" | "waiting";
  /** The last day of the old key it approves with, in seconds. */
  until?: number;
}

/** What came of making the new key: the computer holds it, the person did not give the unlock, or
 *  why not. */
export type KeyGiven = { is: "given" } | { is: "declined" } | { is: "failed"; why: string };

/** **The ways out of reading only**, and the step to a new key. */
export interface ApprovalWays {
  /** Makes the new key and gives it to the computer, once the person unlocks for it. */
  changeKey: () => Promise<KeyGiven>;
  /** Opens purlis's page in the phone's Settings. */
  openSettings: () => void;
  /** Goes to pair this phone with its computer again. */
  pairAgain: () => void;
}

/** The answer kept for `ask` as it is shown now, where there is one: the one still waiting, or
 *  else the latest that has what it came to. */
export function keptFor(ask: Ask, answers: readonly KeptAnswer[] = []): KeptAnswer | undefined {
  const same = answers.filter(
    (kept) => kept.project === ask.project && kept.ask === ask.ask && kept.digest === ask.digest,
  );
  return same.find((kept) => kept.acted === undefined) ?? same[same.length - 1];
}

/** The acts this layout makes. A stop and a message name the run they were made in, and a
 *  message the last turn read, so neither lands on a later one. */
export type Doing =
  | { answer: { project: string; chat: number; ask: string; digest: string; answer: string } }
  | { send: { chat: string; run: string; last_turn: string; words: string } }
  | { stop: { chat: string; run: string } }
  | { mark: { project: string; item: string; digest: string; mark: Mark } }
  /** Starts a chat in a project the home lists as one that takes it, on its first message. The
   *  home picks everything else (#9914). */
  | { start_chat: { project: string; words: string } };

/** **How an ask is marked** (protocol 1.3, #9757): seen, or put away until a time of the home's
 *  clock, or until its chat asks something new if that comes first. It answers nothing. */
export type Mark = { seen: object } | { snoozed: { until: number } };

/** What became of an act. */
export type Outcome =
  | { done: object }
  | { kept_for_the_retry: object }
  | { answered_elsewhere: { by: string } }
  | { changed: { ask?: Ask } }
  | { gone: object }
  | { too_old: object }
  | { refused: { why: string } }
  | { not_known: object }
  /** The home has no key it may take this phone's signature by, and why (protocol 1.10). */
  | { no_approval_key: { is: "missing" | "retired" | "past_its_day"; why: string } };

export interface Acted {
  class: "done" | "nothing_done" | "not_known";
  outcome: Outcome;
}

/** The phone's proof that the person unlocked it for one act: the link's to make and read. It is
 *  the act's own id, which the home puts on the chat the act started ({@link Chat.action}). */
export type Proof = string;

/** What came of asking the phone for its own unlock. */
export type Unlocked =
  { is: "unlocked"; proof: Proof } | { is: "declined" } | { is: "failed"; why: string };

/** **The phone's unlock for one act**: Face ID or Touch ID, and never the passcode. Injected, so the
 *  layout holds no key and a story can say what it answers. */
export type Unlock = (doing: Doing) => Promise<Unlocked>;

/** **What a read gives**: the thing, every value the home handed out masked in it, or that it
 *  could not be masked, or was too large to send, with nothing of it. `fromBefore` where the chat
 *  began before what the home knows of its secrets (protocol 1.11) and the person can let phones be
 *  shown it, at the computer: the same read gives the same until they have. `waits` where it may be
 *  shown by itself soon (#10619). */
export type Read<T> =
  { masked: true; shown: T } | { masked: false; tooLarge?: true; fromBefore?: true; waits?: true };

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
  diff: DiffSent;
}

/** **One hunk, as a unified diff writes it**: each line led by `" "`, `"-"` or `"+"`. */
export interface HunkSent {
  old_start: number;
  old_lines: number;
  new_start: number;
  new_lines: number;
  lines: string[];
}

/** **One file's change, as the home sends it**: for text, how many lines each side has and its
 *  hunks with a few lines around each. */
export type DiffSent =
  | { kind: "text"; base_lines: number; head_lines: number; hunks: HunkSent[] }
  | { kind: "binary" }
  | { kind: "too-large"; bytes: number };

/** **A change as the window's diff draws it**: each side its own length, the lines the home sent
 *  where they stand and blank lines where it sent none, which the diff folds away as unchanged,
 *  and each run of lines taken away or added as one of `git diff -U0`'s hunks. */
export function drawn(diff: DiffSent): FileDiff {
  if (diff.kind !== "text") return diff;
  const base = Array<string>(diff.base_lines).fill("");
  const head = Array<string>(diff.head_lines).fill("");
  const runs: GitHunk[] = [];
  for (const hunk of diff.hunks) {
    let old = hunk.old_lines === 0 ? hunk.old_start : hunk.old_start - 1;
    let now = hunk.new_lines === 0 ? hunk.new_start : hunk.new_start - 1;
    let run: GitHunk | undefined;
    for (const line of hunk.lines) {
      const text = line.slice(1);
      if (line.startsWith("-") || line.startsWith("+")) {
        if (run === undefined) {
          run = { oldStart: old, oldLines: 0, newStart: now, newLines: 0 };
          runs.push(run);
        }
        if (line.startsWith("-")) {
          base[old++] = text;
          run.oldLines++;
        } else {
          head[now++] = text;
          run.newLines++;
        }
      } else {
        base[old++] = text;
        head[now++] = text;
        run = undefined;
      }
    }
  }
  // `git diff -U0` counts from 1, and names a side with no lines by the line it comes after.
  const hunks = runs.map((run) => ({
    oldStart: run.oldLines === 0 ? run.oldStart : run.oldStart + 1,
    oldLines: run.oldLines,
    newStart: run.newLines === 0 ? run.newStart : run.newStart + 1,
    newLines: run.newLines,
  }));
  const side = (lines: string[]) => (lines.length === 0 ? "" : `${lines.join("\n")}\n`);
  return { kind: "text", base: side(base), head: side(head), hunks };
}

/** What a chat's branch changed. */
export interface Changes {
  /** The branch it is compared with. */
  base: string;
  files: readonly ChangedFile[];
}

/** **Which page of a conversation** (protocol 1.5): the newest entries older than one, or the
 *  oldest newer than one, by its id. */
export type PageOf = { before: number } | { after: number };

/** **What one entry of a conversation is** (protocol 1.5), each text masked. The home says what
 *  it heard and nothing of how a harness draws it. An entry of a kind this phone does not know
 *  is left out before it comes here. */
export type EntryKind =
  | {
      sent: {
        text: string;
        /** `other` is someone a later home names: the message is still drawn. */
        by: "phone" | "purlis" | "other";
        /** The id of the act of a phone that sent it (protocol 1.8). */
        action?: string;
        /** Whether a turn has begun since it was sent. */
        state: "waiting" | "delivered";
      };
    }
  | { asked: { text: string } }
  | { ran: { line: string; exit?: number; failed: boolean } }
  /** The message a turn ended on, Markdown. */
  | { answered: { text: string } }
  | { ask: { ask: string; title: string; outcome?: string } }
  /** A task the chat started, by its number in the project. */
  | { task: { chat: number; name: string; ended?: { outcome: string; says?: string } } }
  /** It could not be masked: it is on the computer. */
  | { withheld: object };

/** One entry of a conversation. */
export interface Entry {
  /** Goes up through a run. An entry that changes keeps it. */
  id: number;
  at: number;
  /** The turn it was heard in, from 1. Not the turn a message names. */
  turn?: number;
  kind: EntryKind;
  /** `at`, in milliseconds (protocol 1.8). */
  at_ms?: number;
}

/** **How far a phone has a conversation** (protocol 1.8): a life of what the home holds, and how
 *  many changes of it. Counts of two epochs say nothing of each other. */
export interface ChatCursor {
  epoch: string;
  count: number;
}

/** **A page of a chat's conversation** (protocol 1.5, #10104), as `talk.ts` reads it. */
export interface Conversation {
  /** Oldest first, at most 50. */
  entries: Entry[];
  /** Where the home holds older entries: the id to read `before`. */
  earlier?: number;
  /** Whether the home still holds the run's first entry. */
  from_start: boolean;
  /** What it was taken at (protocol 1.8). */
  cursor?: ChatCursor;
}

/** **What a followed conversation says** (protocol 1.8): the newest page, in place of everything
 *  held; each entry that is new or changed, whole; that it is on the computer alone, where nothing
 *  held may stay; that it can't be followed and is read by page; that the chat's run is over; or
 *  that this phone lost its pairing. Nothing follows the last three. */
export type FollowSaid =
  | ({ is: "start"; cursor: ChatCursor } & Omit<Conversation, "cursor">)
  | { is: "moved"; cursor: ChatCursor; entries: Entry[] }
  | { is: "withheld"; waits?: true }
  | { is: "refused" }
  | { is: "gone" }
  | { is: "ended" };

/** **A chat's terminal screen, as it is now** (protocol 1.6, #9918): whole, in place of the one
 *  before it. */
export interface Screen {
  /** Its rows, top to bottom, masked: text alone, with no control character. */
  rows: readonly string[];
  columns: number;
  /** None where the program hid it, and on a row with a mask. */
  cursor?: { row: number; column: number };
  /** How many values the home learned since the watch began, none where it is left out. Where it
   *  moved, the earlier lines read before were masked without the newest of them. */
  learned?: number;
}

/** **What a watched screen says**: the screen, that it is on the computer alone (`fromBefore` as in
 *  {@link Read}, and the screen comes by itself once it may), that it is too large to send, that the
 *  chat's run is over, or that this phone watches it no more (its link went, or the app left the
 *  front). Nothing follows the last two. */
export type ScreenSaid =
  | ({ is: "shown" } & Screen)
  | { is: "withheld"; fromBefore?: true; waits?: true }
  | { is: "too_large" }
  | { is: "gone" }
  | { is: "ended" };

/** **A page of what scrolled off a chat's screen** (protocol 1.6), masked with the screen. */
export interface ScreenHistory {
  /** Oldest first, at most 50. */
  rows: readonly string[];
  /** Where there are older rows: how many are newer than them, to read `before`. */
  earlier?: number;
}

/** **The home, as the layout reaches it.** A promise that rejects is a home that did not answer. */
export interface Home {
  /** Makes one act. `proof` is the phone's unlock, and is there for every act that needs one. */
  act: (doing: Doing, proof?: Proof) => Promise<Acted>;
  report: (chat: string) => Promise<Read<Report>>;
  changes: (chat: string) => Promise<Read<Changes>>;
  /** A page of a chat's conversation, the newest where none is named (protocol 1.5). */
  conversation: (chat: string, page?: PageOf) => Promise<Read<Conversation>>;
  /** Follows a chat's conversation, from `since` where some of it is held, until what it answers is
   *  called, over every link this phone makes. It says nothing before it has answered. None where
   *  a conversation is only read by page. */
  follow?: (
    chat: string,
    since: ChatCursor | undefined,
    told: (said: FollowSaid) => void,
  ) => () => void;
  /** Watches a chat's terminal screen until what it answers is called. It only shows: nothing
   *  here types into a terminal. */
  screen: (chat: string, told: (said: ScreenSaid) => void) => () => void;
  /** The rows above a chat's screen: the newest, or those `before` which so many are newer. */
  history: (chat: string, before?: number) => Promise<Read<ScreenHistory>>;
  /** What gets this phone approving again. None where nothing here can. */
  approvals?: ApprovalWays;
  /** Told that the person opened what a chat changed: this phone's own Usage data counts it, where
   *  they said yes (#10713). `what` tells one branch from another, and is kept nowhere. */
  lookedAtChanges?: (what: string) => void;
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

/** An ask put away, and when it comes back by itself, where it has a time. */
export interface Snoozed {
  ask: Ask;
  until?: number;
}

/** The asks of a snapshot, told apart by their marks ({@link byMark}). */
export interface ByMark {
  waiting: Ask[];
  snoozed: Snoozed[];
}

/** **The asks that wait, and those snoozed on any client**, each in the order they are read. A
 *  snooze whose time has come by `now`, the home's clock, is over, whatever the snapshot still
 *  holds. */
export function byMark({ asks, marks }: Snapshot, now: number): ByMark {
  const waiting: Ask[] = [];
  const snoozed: Snoozed[] = [];
  for (const ask of inOrder(asks)) {
    const mark = marks?.snoozed?.find((one) => one.ask === ask.ask && one.project === ask.project);
    if (mark === undefined || (mark.until !== undefined && mark.until <= now)) waiting.push(ask);
    else snoozed.push({ ask, until: mark.until });
  }
  return { waiting, snoozed };
}

/** Whether `ask` was marked seen, on any client. */
export const isSeen = (ask: Ask, { marks }: Snapshot): boolean =>
  (marks?.seen ?? []).some((one) => one.ask === ask.ask && one.project === ask.project);

/** The chat `ask` is from, where the snapshot holds it. */
export const chatOf = (ask: Ask, chats: readonly Chat[]): Chat | undefined =>
  chats.find((chat) => chat.project === ask.project && chat.number === ask.chat);
