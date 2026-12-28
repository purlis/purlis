// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * What every chat is doing, kept current by being told rather than by asking.
 *
 * The core pushes a `chat-moved` event whenever a reader would see a difference (a hook
 * fired, or a program exited). Nothing here polls: at fifty live sessions a poll is fifty
 * questions a second to learn nothing, and the spec's whole point is that the answer arrives
 * from a hook.
 */
import { createContext, useContext, useEffect, useMemo, useRef, useState } from "react";
import { useSyncExternalStoreWithSelector } from "use-sync-external-store/with-selector";
import { heldStore } from "./heldStore";
import { countsHotChats } from "./slowLog";
import { listenForChats } from "./chatEvents";
import { listen } from "./here";
import { HIBERNATION_CHANGED } from "./paneEvents";

import {
  commands,
  type ChildAgent,
  type ChatNoticed,
  type DiskFullShown,
  type ModeDiffers,
  type RepoLockUnread,
  type RepoUnlocked,
  type SignInNeeded,
  type MemoryEndedShown,
  type UndeclaredProgram,
  type HowFailed,
  type Moved,
  type Need,
  type OpenChat,
  type OwnWork,
  type PlaneId,
} from "./bindings";

/** The five states the spec names. `unknown` is a harness that carries no state hook. */
export type State = "unknown" | "running" | "waiting" | "done" | "failed";

export type ChatStates = {
  /** By session. A session that is not here has never been heard from. */
  readonly bySession: Readonly<Record<number, State>>;
  /** Every chat asking for you, oldest first. This is the needs-you queue. */
  readonly needsYou: readonly number[];
  /**
   * When each chat last moved, as the core's own count — bigger is more recent.
   *
   * **The core's number, never one this window made up.** Charter ADR 0039 sorts the chat
   * strip's overflow menu by last activity and nothing in the window knows that fact: the
   * strip is an opening order and the queue is oldest-first. A count taken here would
   * restart at every launch and two windows on one plane would disagree about it, so it
   * comes down on `chat-moved` and in the first snapshot (`Moved.moved_at`).
   *
   * A session that is not here has never been heard from, and reads `0`.
   */
  readonly movedAt: Readonly<Record<number, number>>;
  /**
   * Which snapshot the queue came from (`Moved.sequence`), and which one each chat's state
   * came from (charter-app#248).
   *
   * **Snapshots reach the window in any order.** The core numbers each one under its board's
   * lock and sends it after letting go, on whichever thread built it, so a hook's report
   * taken just before a close can land just after it. Kept apart because they are different
   * facts: the queue is the whole board's, so only a newer snapshot replaces it; a chat's
   * state is only that chat's, so a snapshot that lost the race for the queue is still the
   * newest word about the chat it was about. `0` is "nothing yet"; the core numbers from 1.
   */
  readonly queueFrom: number;
  readonly heardAt: Readonly<Record<number, number>>;
  /**
   * The chats that have reported back to each chat and not been read, by name (charter-app#259).
   * No needs-you item of its own (#1448): a chat that is in the queue for another reason says
   * `<child> reported back` there. Only the chat's own
   * snapshots change it, under `heardAt`'s rule, and its next prompt empties it.
   */
  readonly reports: Readonly<Record<number, readonly string[]>>;
  /**
   * What each chat's refused commits were refused for, one masked line each (SQ-16). A chat
   * with any is a needs-you item that says so. Under `heardAt`'s rule, like `reports`, and its
   * next prompt empties it.
   */
  readonly refusals: Readonly<Record<number, readonly string[]>>;
  /**
   * The chats each chat started that the operator stopped, by name (#1448): purlis's own word,
   * kept apart from `reports`, which are what chats said. Its row says `<child> was stopped`.
   * Under `heardAt`'s rule, like `reports`, and its next prompt empties it.
   */
  readonly stoppedBelow: Readonly<Record<number, readonly string[]>>;
  /**
   * Why each chat needs you when nothing it said itself says so, each as the sentence its
   * needs-you item says (#1448, `needSays`). Under `heardAt`'s rule, like `reports`, and its
   * next prompt empties it.
   */
  readonly needs: Readonly<Record<number, readonly string[]>>;
  /**
   * The tasks each chat asked for that came to nothing and you have not looked at, oldest
   * first (#1491): each is a needs-you item on that chat, whose sentence is among `needs`.
   * Kept apart so the item can lead to the task's row and be cleared by itself. Under
   * `heardAt`'s rule; **not emptied by the chat's next prompt**, only by your look, your
   * Ignore or the row's Clear. In the core's memory only: a restart of the app keeps the
   * task's finished row and not this.
   */
  readonly failedTasks: Readonly<Record<number, readonly FailedBelow[]>>;
  /**
   * Each chat's child agents: the sub-agents and children its harness spawned, drawn under the
   * chat (FD-18, W8). Under `heardAt`'s rule, like `reports`: only the chat's own snapshots
   * change it.
   */
  readonly children: Readonly<Record<number, readonly ChildAgent[]>>;
  /**
   * The chats stopped, now, on a prompt their harness put to the person mid-turn: a
   * permission or a question (#1601, `Moved.asking`). Never an idle chat or a failed task,
   * which `needsYou` also holds. Under `heardAt`'s rule: only the chat's own snapshots change
   * it, and the one that says it got past its prompt, its turn ended or it ended takes it out.
   */
  readonly asking: Readonly<Record<number, true>>;
  /**
   * **What each chat waiting on its own work waits on** (#3878, `Moved.own_work`): its turn
   * ended while helpers, monitors, a background command or a wake-up of its own were in flight.
   * Such a chat is waiting, and not on the person. Under `heardAt`'s rule.
   */
  readonly ownWork: Readonly<Record<number, OwnWork>>;
  /**
   * **The chats a background turn runs in, over a wait on the person** (#4562,
   * `Moved.background_turn`): each reads `waiting`, and is at work.
   */
  readonly backgroundTurns: Readonly<Record<number, true>>;
  /**
   * **The chats in the queue only for tasks of theirs that came to nothing** (#5340,
   * `Moved.only_failures`): the core's word, since nothing here knows whether a chat's own turn
   * also ended on the person. Such a chat asks nothing, and its mark says a task failed. Under
   * `heardAt`'s rule.
   */
  readonly onlyFailures: Readonly<Record<number, true>>;
  /**
   * **What the core noticed of each chat** (#6014, `stuck.rs`): why it reads Stuck?, and whether
   * its folder held uncommitted work when it last stopped working. Told on a `noticed` telling
   * of its own, each time either changes, and never by a move. A chat not here has been told
   * nothing yet.
   */
  readonly noticed?: Readonly<Record<number, Noticed>>;
  /**
   * **The chats the person hibernated** (SC-4a, #7630): a per-chat flag the core keeps beside
   * the board, as `hostlost::Lost` is, and tells on `chat-hibernation-changed`. The five-word
   * board state gains no value: a hibernated chat's board still says how its turn ended, and
   * its row reads Hibernated over it. A chat not here, or `false`, is not hibernated: `false`
   * is kept, so a first answer older than a wake never puts it back.
   */
  readonly hibernated?: Readonly<Record<number, boolean>>;
};

/** What the core noticed of one chat (#6014): `null` is "no", for Stuck?, and "not known", for
 *  work left. `mode` is the mode purlis didn't set that it reported (R-243), or `null`.
 *  `signIn` is the forge sign-ins its route found missing or ended (ADR 0128), one per host.
 *  `unlocked` is the repos its route was given whose lock has a gap the person has not
 *  accepted (G12b), one per repo. */
export type Noticed = {
  readonly stuck: string | null;
  readonly leftWork: boolean | null;
  readonly mode: ModeDiffers | null;
  readonly signIn: readonly SignInNeeded[];
  readonly unlocked: readonly RepoUnlocked[];
  /** The repos its route was given whose lock was not read, each with why (#9507). */
  readonly lockUnread: readonly RepoLockUnread[];
  /** The newest run its runner refused of a program its persona declares no tool for, with the
   *  line that would declare it (#9736), or `null`. */
  readonly undeclared: UndeclaredProgram | null;
  /** The last process of its its runner ended for want of memory (#10429), or `null`. */
  readonly memoryEnded: MemoryEndedShown | null;
  /** The disk this task works on, where it is almost full (#9010), or `null`. */
  readonly diskFull: DiskFullShown | null;
};

/** One task that came to nothing, as its asking chat's item is told it (`Need`'s
 *  `task_failed`). */
export type FailedBelow = {
  /** What names this failure and no other: its dispatch record's id, which its finished row
   *  carries, so two tasks of one name are two failures. */
  id: string;
  /** The task, by the name its row has. */
  task: string;
  /** Its chat, while that is still open: a task that reported blocked stays one. */
  chat: number | null;
};

export const nothingKnown: ChatStates = {
  bySession: {},
  needsYou: [],
  movedAt: {},
  queueFrom: 0,
  heardAt: {},
  reports: {},
  refusals: {},
  stoppedBelow: {},
  needs: {},
  failedTasks: {},
  children: {},
  asking: {},
  ownWork: {},
  backgroundTurns: {},
  onlyFailures: {},
  noticed: {},
};

/** What the core says as a chat is hibernated or woken. */
type HibernationChanged = { plane: PlaneId; session: number; hibernated: boolean };

/** Whether chat `session` is hibernated (#7630): what its row reads Hibernated by. */
export function isHibernated(states: ChatStates, session: number): boolean {
  return states.hibernated?.[session] === true;
}

/** `states` with chat `session` hibernated or not, and the same object where nothing changed. */
export function hibernatedNow(states: ChatStates, session: number, now: boolean): ChatStates {
  if (states.hibernated?.[session] === now) return states;
  return { ...states, hibernated: { ...states.hibernated, [session]: now } };
}

/** `states` with `sessions` the chats hibernated, under what has been told since: a chat told
 *  of already keeps what it was told. */
function hibernatedUnder(states: ChatStates, sessions: readonly number[]): ChatStates {
  return sessions.reduce(
    (now, session) =>
      now.hibernated?.[session] === undefined ? hibernatedNow(now, session, true) : now,
    states,
  );
}

/** The state of one chat, which is `unknown` until something says otherwise. */
export function stateOf(states: ChatStates, session: number): State {
  return states.bySession[session] ?? "unknown";
}

/**
 * Whether a chat is a **shell tab** (SI-5): the operator's own shell, on no profile, running no
 * harness. The one answer the strip's mark, the explorer and the record all ask.
 */
export function isShell(chat: Pick<OpenChat, "harness" | "profile">): boolean {
  return chat.harness === null && chat.profile === null;
}

/**
 * The state mark a chat draws, or none.
 *
 * **A shell tab draws none until something reports a state for it.** Its terminal mark
 * already says what it is, and `unknown` beside it — a broken ring — read as a spinner on a
 * tab that is not waiting for anything. A harness started by hand in it whose hook report the
 * board adopts has said something, and the mark shows it as on any chat. A harness chat keeps
 * `unknown`: there it is the honest word for a harness that has not reported yet.
 */
export function markOf(states: ChatStates, session: number, shell: boolean): State | undefined {
  return states.bySession[session] ?? (shell ? undefined : "unknown");
}

/**
 * When a chat last moved, as the core counts moves across every plane. Bigger is more recent.
 *
 * `0` for a chat nothing has been heard about — which sorts last, and is honest: a window
 * that has been told nothing about a chat knows nothing about when it last did something.
 */
export function movedAt(states: ChatStates, session: number): number {
  return states.movedAt[session] ?? 0;
}

/** Whether chat `session` is stopped, now, on its harness's prompt (#1601, `ChatStates.asking`). */
export function waitsOnItsPrompt(states: ChatStates, session: number): boolean {
  return states.asking[session] === true;
}

/** Whether `session` is in the needs-you queue. */
export function isAsking(states: ChatStates, session: number): boolean {
  return states.needsYou.includes(session);
}

/** The chats that reported back to `session` and have not been read yet, oldest first. */
export function reportsTo(states: ChatStates, session: number): readonly string[] {
  return states.reports[session] ?? [];
}

/** `session`'s child agents, oldest first: none for a chat that has spawned none. */
export function childrenOf(states: ChatStates, session: number): readonly ChildAgent[] {
  return states.children[session] ?? [];
}

/**
 * **What the chats a chat started have done since it last read**, as its item says it after
 * the chat's name: who reported back, and who was stopped (#1448). None when neither.
 */
export function backSaid(
  reported: readonly string[],
  stopped: readonly string[] = [],
): string | undefined {
  const said = [
    reported.length > 0 ? `${reported.join(", ")} reported back` : undefined,
    stopped.length === 1
      ? `${stopped[0]} was stopped`
      : stopped.length > 1
        ? `${stopped.join(", ")} were stopped`
        : undefined,
  ].filter((one) => one !== undefined);
  return said.length > 0 ? said.join("; ") : undefined;
}

/** Why `session` needs you beyond what it said itself, oldest first, as its item says each. */
export function needsOf(states: ChatStates, session: number): readonly string[] {
  return states.needs[session] ?? [];
}

/**
 * **What a needs-you item says of a chat refused an update of the project's root** (qw348,
 * #3877). A chat updates the root itself with `purlis worktree update`, which the app runs for
 * it; this item is raised only where that update was left for a reason no chat can settle (a
 * file its sandbox denies, a conflict, a project not put back). It names what the person
 * presses. The Inbox tells it from the other needs by this sentence.
 */
export const ROOT_UPDATE_REFUSED_SAID =
  "it asks you to update the project: purlis could not update it for the chat, for a reason " +
  "only you can settle, such as a file its sandbox denies or a conflict. Update, in Saving, " +
  "brings the remote's commits in and says what stands in the way";

/**
 * **What a needs-you item says of a need the app found** (#1448), after the chat's name and a
 * colon. One sentence per kind, written here once. A dispatch grant that is needed is the next
 * kind (#1437), and its sentence goes here.
 */
export function needSays(need: Need): string {
  switch (need.kind) {
    case "root_update_refused":
      return ROOT_UPDATE_REFUSED_SAID;
    case "report_undelivered":
      // Closed, or still open with its program gone: either way nothing will read it.
      return `its report has nowhere to go because ${need.asker} has closed or its program has ended`;
    case "task_failed":
      return taskFailedSaid(need);
  }
}

/**
 * **What a needs-you item says of a task that came to nothing** (#1491, V100-15): which task,
 * and why in a few words. `how` is the core's own word, one of four: it reported failed or
 * blocked, its program ended owing its report, it did not start, or its turns ended without a
 * report and purlis sent its last message as one (#1981).
 */
export function taskFailedSaid({
  task,
  how,
  why,
}: {
  task: string;
  how: HowFailed;
  why: string;
}): string {
  switch (how) {
    case "unreported":
      return `${task} ended without a report`;
    case "last_message":
      return `${task} ended its turns without a report: purlis sent its last message as one`;
    case "did_not_start":
      return why === "" ? `${task} did not start` : `${task} did not start: ${why}`;
    case "failed":
      return why === "" ? `${task} failed` : `${task} failed: ${why}`;
  }
}

/** The tasks `session` asked for that came to nothing and have not been looked at, oldest
 *  first. */
export function failedTasksOf(states: ChatStates, session: number): readonly FailedBelow[] {
  return states.failedTasks[session] ?? NO_FAILED;
}

const NO_FAILED: readonly FailedBelow[] = [];

/** **Whether chat `session` itself asks for the person** (#5340): in the queue, and not only for
 *  tasks of its that came to nothing. What its mark's first state reads. */
export function asksThePerson(states: ChatStates, session: number): boolean {
  return states.needsYou.includes(session) && states.onlyFailures[session] !== true;
}

/** **How many of the tasks chat `session` asked for failed, unseen** (#5340). The core's own
 *  record of what has not been looked at (`failedTasks`) answers "until seen": nothing more is
 *  stored for it. */
export function failuresUnseenOf(states: ChatStates, session: number): number {
  return failedTasksOf(states, session).length;
}

/** **Whether chat `session` is itself a task that failed and has not been seen** (#5340): its
 *  asker's record of it names its chat, while that is open. */
export function failedUnseen(states: ChatStates, session: number): boolean {
  return Object.values(states.failedTasks).some((failed) =>
    failed.some((one) => one.chat === session),
  );
}

/**
 * **What looking at chat `session` sees** (#5340): the failures of its own tasks and its own
 * failure on its asker's record, each by the asker and the id the core is told them by.
 */
export function failuresSeenBy(
  states: Pick<ChatStates, "failedTasks">,
  session: number,
): readonly { asker: number; id: string }[] {
  return Object.entries(states.failedTasks).flatMap(([asker, failed]) =>
    failed
      .filter((one) => Number(asker) === session || one.chat === session)
      .map((one) => ({ asker: Number(asker), id: one.id })),
  );
}

/** `failed` as `session`'s entry, and the same map when it says what the map already held. */
function withFailed(
  by: Readonly<Record<number, readonly FailedBelow[]>>,
  session: number,
  failed: readonly FailedBelow[],
): Readonly<Record<number, readonly FailedBelow[]>> {
  const was = by[session] ?? NO_FAILED;
  const same =
    was.length === failed.length &&
    was.every(
      (one, at) =>
        one.id === failed[at].id && one.task === failed[at].task && one.chat === failed[at].chat,
    );
  return same ? by : { ...by, [session]: failed };
}

/** What `session`'s refused commits were refused for, oldest first. */
export function refusalsOf(states: ChatStates, session: number): readonly string[] {
  return states.refusals[session] ?? [];
}

/**
 * The chats that can be waiting on the operator without saying so, by name.
 *
 * A chat whose harness cannot report everything — a Codex chat asking for approval mid-turn
 * says nothing — is named beside the queue, so an empty queue is never the app claiming
 * something it cannot see. Not one already in the queue, which is named there, and not one
 * whose program has ended, which cannot be waiting on anybody.
 */
export function quietOnes(
  chats: readonly OpenChat[],
  states: ChatStates,
  /** What the window calls a chat, when it has a name for it — a tab's (#270). */
  nameOf: (chat: OpenChat) => string = (chat) => chat.name,
): string[] {
  return quietChats(chats, states, nameOf).map((chat) => chat.name);
}

/** {@link quietOnes} with each chat's session, so a list of them can go to each (#1695). */
export function quietChats(
  chats: readonly OpenChat[],
  states: ChatStates,
  nameOf: (chat: OpenChat) => string = (chat) => chat.name,
): QuietChat[] {
  return chats
    .filter((chat) => Boolean(chat.unreported))
    .filter((chat) => !states.needsYou.includes(chat.session))
    .filter((chat) => !["done", "failed"].includes(stateOf(states, chat.session)))
    .map((chat) => ({ session: chat.session, name: nameOf(chat) }));
}

/** A chat that can be waiting without saying so, as its project names it. */
export type QuietChat = { session: number; name: string };

/** Whether two lists of {@link QuietChat} say the same. */
export function sameQuiet(one: readonly QuietChat[], other: readonly QuietChat[]): boolean {
  return (
    one === other ||
    (one.length === other.length &&
      one.every((it, at) => it.session === other[at].session && it.name === other[at].name))
  );
}

/**
 * Applies one move, unless what it says is older than what is already known. Exported so a
 * test can drive the reducer without a window.
 *
 * **Older is strictly older.** A snapshot numbered the same as the one held is taken: the core
 * stops counting at the top of a `u32` rather than wrapping, and from there the window goes
 * back to taking snapshots in the order they land instead of refusing every one.
 */
export function moved(states: ChatStates, move: Moved): ChatStates {
  const newerQueue = move.sequence >= states.queueFrom;
  const newerChat = move.sequence >= (states.heardAt[move.session] ?? 0);
  if (!newerQueue && !newerChat) return states;
  return {
    bySession: newerChat
      ? { ...states.bySession, [move.session]: move.state as State }
      : states.bySession,
    // The whole queue travels on every move rather than being assembled here from a series
    // of edges: a window that missed one event would otherwise keep a chat in the queue, or
    // out of it, for as long as the app ran.
    //
    // **Kept as the same array when it says the same thing** (SC-3): every reader of the queue
    // compares by identity, and a fresh copy of an unchanged queue on every move would redraw
    // all of them for a chat that only went from waiting to running.
    needsYou: newerQueue ? sameOr(states.needsYou, move.queue) : states.needsYou,
    // **Only the chat this event is about.** The count is per-chat and the event carries
    // one chat's, so folding it over the whole map would be writing this chat's number onto
    // every other chat — every tab would then read as having moved at once.
    movedAt: newerChat ? { ...states.movedAt, [move.session]: move.moved_at } : states.movedAt,
    queueFrom: newerQueue ? move.sequence : states.queueFrom,
    heardAt: newerChat ? { ...states.heardAt, [move.session]: move.sequence } : states.heardAt,
    reports: newerChat ? withLines(states.reports, move.session, move.reports) : states.reports,
    refusals: newerChat ? withLines(states.refusals, move.session, move.refusals) : states.refusals,
    stoppedBelow: newerChat
      ? withLines(states.stoppedBelow, move.session, move.stopped ?? undefined)
      : states.stoppedBelow,
    needs: newerChat
      ? withLines(states.needs, move.session, move.needs?.map(needSays))
      : states.needs,
    failedTasks: newerChat
      ? withFailed(
          states.failedTasks,
          move.session,
          (move.needs ?? []).flatMap((need) =>
            need.kind === "task_failed"
              ? [{ id: need.id, task: need.task, chat: need.chat ?? null }]
              : [],
          ),
        )
      : states.failedTasks,
    children: newerChat
      ? withChildren(states.children, move.session, move.children)
      : states.children,
    asking: newerChat
      ? withAsking(states.asking, move.session, move.asking === true)
      : states.asking,
    ownWork: newerChat
      ? withOwnWork(states.ownWork, move.session, move.own_work ?? undefined)
      : states.ownWork,
    backgroundTurns: newerChat
      ? withAsking(states.backgroundTurns, move.session, move.background_turn === true)
      : states.backgroundTurns,
    onlyFailures: newerChat
      ? withAsking(states.onlyFailures, move.session, move.only_failures === true)
      : states.onlyFailures,
    // A telling of its own (#6014): no move changes it.
    noticed: states.noticed,
  };
}

/** What `session` waits on of its own (#3878), or nothing for a chat that waits on none. */
export function ownWorkOf(states: ChatStates, session: number): OwnWork | undefined {
  return states.ownWork[session];
}

/**
 * **Whether `session` is in its turn, as a restart or a move owed it counts it** (#3887): running,
 * or waiting on work of its own (#3878), whose monitors and background shells a restart or a move
 * would cut off, or in a background turn over its wait on the person (#4562). Each waits for the
 * turn to end with nothing in flight.
 */
export function inItsTurn(states: ChatStates, session: number): boolean {
  const state = stateOf(states, session);
  return (
    state === "running" ||
    (state === "waiting" &&
      (ownWorkOf(states, session) !== undefined || states.backgroundTurns[session] === true))
  );
}

/**
 * **Whether `session` is at a pause between turns** (#1986, #3887): its turn ended with nothing
 * of its own in flight, so a restart or a move owed it is made now.
 */
export function atAPause(states: ChatStates, session: number): boolean {
  return stateOf(states, session) === "waiting" && !inItsTurn(states, session);
}

/**
 * `session`'s state as what waits for its turn reads it: `running` while it is in its turn
 * ({@link inItsTurn}), so a chat waiting on its own work reads as mid-turn (#3887).
 */
export function turnStateOf(states: ChatStates, session: number): State {
  return inItsTurn(states, session) ? "running" : stateOf(states, session);
}

/** `work` as `session`'s entry, or none, and the same map where that is so already. */
function withOwnWork(
  by: Readonly<Record<number, OwnWork>>,
  session: number,
  work: OwnWork | undefined,
): Readonly<Record<number, OwnWork>> {
  const was = by[session];
  if (work === undefined) {
    if (was === undefined) return by;
    return Object.fromEntries(
      Object.entries(by).filter(([one]) => Number(one) !== session),
    ) as Record<number, OwnWork>;
  }
  return was !== undefined && sameOwnWork(was, work) ? by : { ...by, [session]: work };
}

/** Whether two waits on a chat's own work say the same. */
export function sameOwnWork(one: OwnWork | undefined, other: OwnWork | undefined): boolean {
  return (
    one === other ||
    (one !== undefined &&
      other !== undefined &&
      one.helpers === other.helpers &&
      one.workflows === other.workflows &&
      one.monitors === other.monitors &&
      one.shells === other.shells &&
      (one.wakes_at ?? null) === (other.wakes_at ?? null))
  );
}

/** `asking` with `session` in it or out of it, and the same map where that is so already. */
function withAsking(
  by: Readonly<Record<number, true>>,
  session: number,
  asking: boolean,
): Readonly<Record<number, true>> {
  if ((by[session] === true) === asking) return by;
  if (asking) return { ...by, [session]: true };
  return Object.fromEntries(
    Object.entries(by).filter(([one]) => Number(one) !== session),
  ) as Record<number, true>;
}

/**
 * `children` as `session`'s entry, and the same map when it says what the map already held, so
 * a chat whose children did not change keeps the list its rows were drawn from. A move with no
 * list — a core older than the field — says the chat has none.
 */
function withChildren(
  by: Readonly<Record<number, readonly ChildAgent[]>>,
  session: number,
  children: readonly ChildAgent[] | undefined,
): Readonly<Record<number, readonly ChildAgent[]>> {
  const now = Array.isArray(children) ? children : [];
  return sameChildren(by[session] ?? [], now) ? by : { ...by, [session]: now };
}

/** Whether two lists of child agents say the same thing: the same agents, in the same order and
 *  the same states. */
export function sameChildren(one: readonly ChildAgent[], other: readonly ChildAgent[]): boolean {
  return (
    one === other ||
    (one.length === other.length &&
      one.every((child, at) => child.agent === other[at].agent && child.state === other[at].state))
  );
}

/** Whether two lists hold the same things in the same order. */
export function sameList<T>(one: readonly T[], other: readonly T[]): boolean {
  return one === other || (one.length === other.length && one.every((it, at) => it === other[at]));
}

/** `was` when `now` says the same thing, so what did not change keeps its identity. A move
 *  that carries no list says it is empty, as `withLines` reads one. */
function sameOr<T>(was: readonly T[], now: readonly T[] | undefined): readonly T[] {
  const list = Array.isArray(now) ? now : [];
  return sameList(was, list) ? was : list;
}

/**
 * `lines` as `session`'s entry, and the same map when that is what it already held. A chat
 * nothing was said about has none, and an empty list says nothing new about it.
 *
 * A move that carries no list at all — a core older than the field — says the chat has none,
 * as it always has here: the move is still taken rather than dropped over it.
 */
function withLines(
  by: Readonly<Record<number, readonly string[]>>,
  session: number,
  lines: readonly string[] | undefined,
): Readonly<Record<number, readonly string[]>> {
  const now = Array.isArray(lines) ? lines : [];
  return sameList(by[session] ?? [], now) ? by : { ...by, [session]: now };
}

/**
 * What is known, and WHICH project it is known about.
 *
 * **The pair, because a state without its project is a guess.** Every project numbers its
 * chats from one, so a `waiting` left behind by the last project's chat 1 must not be drawn on
 * this one's — and `underneath` deliberately never writes over what it finds, which is right
 * for a snapshot racing an event inside one project and exactly wrong across two. Carried
 * rather than cleared on the way in: a window that answered "what is chat 1 doing" by
 * forgetting, in an effect, would be answering it one render late.
 *
 * The opener is what made this reachable. Until a window could be given a second project,
 * there was no switch to be wrong about.
 */
type Known = { readonly plane?: PlaneId; readonly states: ChatStates };

/**
 * **What every chat in a project is doing, held outside React** (SC-3, research 02 §5.6).
 *
 * It used to be a hook's state at the top of `PlaneView`, so every `chat-moved` re-rendered the
 * whole project view — every tab, every pane, and the catalogue — to change one dot. Held here,
 * each reader subscribes to its own share with `useSyncExternalStore` and is redrawn only when
 * that share changes: a tab to its own chat's state, the strips to the queue.
 */
export type ChatStore = {
  subscribe: (listener: () => void) => () => void;
  /** What is known about `plane`, and nothing at all about any other. */
  statesFor: (plane: PlaneId | undefined) => ChatStates;
};

/** A store and the project its readers are asking about: what `useChatsSelect` reads. */
export type Chats = { readonly store: ChatStore; readonly plane: PlaneId | undefined };

/** A store that is told things, which is the one `useChats` keeps. */
type HeldStore = ChatStore & { change: (how: (was: Known) => Known) => void };

/** Told to its readers once a frame, so a burst of moves is one commit (`heldStore.ts`). */
function chatStore(): HeldStore {
  const held = heldStore<Known>({ states: nothingKnown });
  return {
    subscribe: held.subscribe,
    statesFor: (plane) => {
      const known = held.held();
      return known.plane === plane ? known.states : nothingKnown;
    },
    change: held.change,
  };
}

/**
 * Chats whose states are `states` and never move: what a component drawn on its own, in a test
 * or a preview, reads when nothing above it holds a project.
 */
export function fixedChats(states: ChatStates = nothingKnown): Chats {
  return { store: { subscribe: () => () => {}, statesFor: () => states }, plane: undefined };
}

/** What a component reads with no `ChatsHere` above it: nothing known, never moving. */
const OUTSIDE: Chats = fixedChats();

/** The project's chats a row reads its own chat from. `PlaneView` provides it. */
export const ChatsHere = createContext<Chats>(OUTSIDE);

/** How many reads found no `ChatsHere` above them, since {@link forgetReadsOutsideChatsHere}. */
let readsOutside = 0;

/**
 * The chats of the project this component is drawn in.
 *
 * **With no project above it, every chat reads "unknown"** (#1037) — what a component drawn on
 * its own, in a test or a preview, should read, so the default stays and nothing throws. In the
 * window the same read would hide what every chat is doing without a word, so it is counted
 * ({@link readsOutsideChatsHere}) and `ChatsHere.window.test.tsx` holds the window to none.
 */
export function useChatsHere(): Chats {
  const chats = useContext(ChatsHere);
  const outside = chats === OUTSIDE;
  useEffect(() => {
    if (outside) readOutside();
  }, [outside]);
  return chats;
}

function readOutside() {
  readsOutside += 1;
}

/** How many components read the chats with no `ChatsHere` above them, as each was drawn: for
 *  tests. */
export function readsOutsideChatsHere(): number {
  return readsOutside;
}

/** For tests: start counting {@link readsOutsideChatsHere} again. */
export function forgetReadsOutsideChatsHere() {
  readsOutside = 0;
}

/**
 * **One reader's share of what the chats are doing**, and a re-render only when it changes.
 *
 * `select` picks the share and `same` says whether two of them are the same answer, so a share
 * the reducer rebuilt with the same contents — a list of names, an order — does not redraw.
 * React's own selector hook (`use-sync-external-store/with-selector`) does the remembering, so
 * the rule `useSyncExternalStore` has — the same snapshot answers the same value — is kept by
 * the standard implementation rather than by one written here.
 */
export function useChatsSelect<T>(
  chats: Chats,
  select: (states: ChatStates) => T,
  same: (one: T, other: T) => boolean = Object.is,
): T {
  const { store, plane } = chats;
  const states = () => store.statesFor(plane);
  return useSyncExternalStoreWithSelector(store.subscribe, states, states, select, same);
}

/**
 * Keeps what the chats are doing in ONE plane, starting from what the core knows.
 *
 * The first answer matters: chats are put back before this plane's view subscribes (M1.7,
 * and charter-app#250's answer comes first), so some of them may have fired hooks already.
 *
 * **Every move is checked against the plane it came from.** `chat-moved` is emitted on the
 * app, not on a window, and every plane numbers its chats from one — so a process holding two
 * projects would otherwise have one project's "session 3 is waiting" land on the other's chat
 * 3. The event carries its plane precisely so this can be a comparison rather than a hope.
 *
 * **It answers the store, not the states**, so the component holding it is not redrawn by a
 * move: only what reads a share through `useChatsSelect` is.
 */
export function useChats(plane: PlaneId | undefined): Chats {
  const [store] = useState(chatStore);
  /** Which plane's moves count, read at the moment one arrives. */
  const showing = useRef(plane);
  // Kept current in an effect rather than during the render, which is where a ref may be
  // written. Effects run in the order they are declared, so this lands before the listener
  // below is (re)registered and before any event this commit could deliver.
  useEffect(() => {
    showing.current = plane;
  }, [plane]);

  // **Listening starts at the mount and not when the plane is known**, and the two are
  // separate effects for that reason. The window learns its plane from a command, which
  // answers after the first paint — a listener that waited for it would be registered in the
  // window's second render and could be torn down mid-registration, and an event fired in
  // between would be lost with nothing to re-sync from.
  useEffect(() => {
    let gone = false;
    const stops: (() => void)[] = [];
    /** Takes `told` about `plane` into the store with `take`: another project's is dropped. */
    const taking =
      <T extends { plane: PlaneId }>(take: (states: ChatStates, told: T) => ChatStates) =>
      (told: T) => {
        if (gone || told.plane !== showing.current) return;
        store.change((was) => {
          const states = take(was.plane === told.plane ? was.states : nothingKnown, told);
          return states === was.states && was.plane === told.plane
            ? was
            : { plane: told.plane, states };
        });
      };

    void (async () => {
      try {
        const unlistens = await Promise.all([
          listenForChats("moved", taking(moved)),
          // Stuck? and work left behind (#6014): a telling of its own, never a move.
          listenForChats("noticed", taking(noticed)),
          // A chat hibernated or woken (#7630): a flag beside the board, read where it is.
          listen<HibernationChanged>(HIBERNATION_CHANGED, (event) =>
            taking<HibernationChanged>((states, told) =>
              hibernatedNow(states, told.session, told.hibernated),
            )(event.payload),
          ),
        ]);
        if (gone) for (const unlisten of unlistens) unlisten();
        else stops.push(...unlistens);
      } catch {
        // No window to listen in — a unit test, or a webview being torn down. The first
        // answer below is still worth having.
      }
    })();

    return () => {
      gone = true;
      for (const stop of stops) stop();
    };
  }, [store]);

  // How many of this project's chats are hot, for what the slow-answer log writes with each slow
  // moment (`slowLog.ts`): counted when one is written, never on a move.
  useEffect(() => countsHotChats(() => hotIn(store.statesFor(showing.current))), [store]);

  // And the first answer, once there is a plane to ask about. Asked AFTER the listener is
  // registered above, which is what makes the fold below safe.
  useEffect(() => {
    if (plane === undefined) return;
    let gone = false;

    void (async () => {
      let known: Moved[];
      try {
        const answer = await commands.chatStates(plane);
        if (answer.status !== "ok") return;
        known = answer.data;
      } catch {
        return;
      }
      // **Underneath whatever has already arrived, never over it.** This used to fold the
      // snapshot on top, so an event that landed while the question was in flight was
      // overwritten by the older answer — a chat that had just gone to `waiting` dropped back
      // to `running` and out of the needs-you queue, and a chat waiting for you has no next
      // event to correct it. A review reproduced it.
      if (!gone && Array.isArray(known))
        store.change((was) => ({
          plane,
          states: underneath(was.plane === plane ? was.states : nothingKnown, known),
        }));
      // What the core noticed of each (#6014), under what it has told since, by the same rule.
      try {
        const answer = await commands.chatsNoticed(plane);
        if (gone || answer.status !== "ok" || !Array.isArray(answer.data)) return;
        const first = answer.data;
        store.change((was) => ({
          plane,
          states: noticedUnder(was.plane === plane ? was.states : nothingKnown, first),
        }));
      } catch {
        // A core older than the command, or a test's catch-all: nothing noticed.
      }
      // And the chats hibernated (#7630), under what has been told since.
      try {
        const answer = await commands.hibernatedChats(plane);
        if (gone || answer.status !== "ok" || !Array.isArray(answer.data)) return;
        const first = answer.data;
        store.change((was) => ({
          plane,
          states: hibernatedUnder(was.plane === plane ? was.states : nothingKnown, first),
        }));
      } catch {
        // A core older than the command, or a test's catch-all: none hibernated.
      }
    })();

    return () => {
      gone = true;
    };
  }, [plane, store]);

  // What is known about THIS project, and nothing at all about any other: `statesFor` derives
  // it rather than clearing it, so the answer is right in the render the project changes in.
  return useMemo(() => ({ store, plane }), [store, plane]);
}

/**
 * How many chats are hot (CONTEXT.md): their program still runs, whether starting, in its turn,
 * waiting on the person or paused. A chat not yet heard from is starting; only `done` and
 * `failed` say its program has ended. The count Copy diagnostics gives too (#4774).
 */
export function hotIn(states: ChatStates): number {
  let count = 0;
  for (const state of Object.values(states.bySession))
    if (state !== "done" && state !== "failed") count += 1;
  return count;
}

/**
 * Folds a first snapshot under what has already arrived.
 *
 * **Under, because it is older**, and the numbers are what say so: the answer to
 * `chat_states` was read before any event that landed while it was in flight, so every part of
 * it that an event has since said something newer about is dropped by `moved` itself. This
 * used to be a guess from whether anything had been heard at all, which let a first answer's
 * queue stand over an event about a different chat.
 */
export function underneath(states: ChatStates, known: readonly Moved[]): ChatStates {
  return known.reduce(moved, states);
}

/** **Why chat `session` reads Stuck?** (#6014), in the core's words, or nothing. */
export function stuckOf(states: ChatStates, session: number): string | undefined {
  return states.noticed?.[session]?.stuck ?? undefined;
}

/** **Whether chat `session`'s folder held work left behind** (#6014), or nothing where it is not
 *  known. */
export function leftWorkOf(states: ChatStates, session: number): boolean | undefined {
  return states.noticed?.[session]?.leftWork ?? undefined;
}

/** **The mode purlis didn't set that chat `session` reported** (R-243, T1-44), with the mode it
 *  set, or nothing: only a Claude Code chat's armed hook is read for one. */
export function modeDiffersOf(states: ChatStates, session: number): ModeDiffers | undefined {
  return states.noticed?.[session]?.mode ?? undefined;
}

const NO_SIGN_INS: readonly SignInNeeded[] = [];

/** **The forge sign-ins chat `session`'s route found missing or ended** (ADR 0128, #7290), one
 *  per host: the host, and whether it ended. Empty when none. */
export function signInNeededOf(states: ChatStates, session: number): readonly SignInNeeded[] {
  return states.noticed?.[session]?.signIn ?? NO_SIGN_INS;
}

const NO_UNLOCKED: readonly RepoUnlocked[] = [];

/** **The repos chat `session`'s route was given whose lock is open** (G12b, #7208), one per
 *  repo, each with its open gaps and whether it is the day's warning. Empty when none. */
export function unlockedOf(states: ChatStates, session: number): readonly RepoUnlocked[] {
  return states.noticed?.[session]?.unlocked ?? NO_UNLOCKED;
}

const NO_LOCK_UNREAD: readonly RepoLockUnread[] = [];

/** **The newest run chat `session`'s runner refused of a program its persona declares no tool
 *  for** (#9736), with the line the core built from the runner's report, or nothing. */
export function undeclaredOf(states: ChatStates, session: number): UndeclaredProgram | undefined {
  return states.noticed?.[session]?.undeclared ?? undefined;
}

/** **The last process of chat `session`'s its runner ended for want of memory** (#10429), or
 *  nothing. */
export function memoryEndedOf(states: ChatStates, session: number): MemoryEndedShown | undefined {
  return states.noticed?.[session]?.memoryEnded ?? undefined;
}

/** **The disk task `session` works on, where it is almost full** (#9010), or nothing. */
export function diskFullOf(states: ChatStates, session: number): DiskFullShown | undefined {
  return states.noticed?.[session]?.diskFull ?? undefined;
}

/** **The repos chat `session`'s route was given whose lock was not read** (#9507), each with
 *  why. Empty when none. */
export function lockUnreadOf(states: ChatStates, session: number): readonly RepoLockUnread[] {
  return states.noticed?.[session]?.lockUnread ?? NO_LOCK_UNREAD;
}

const sameUnlocked = <T>(a: readonly T[], b: readonly T[]) =>
  a === b || JSON.stringify(a) === JSON.stringify(b);

const sameSignIns = (a: readonly SignInNeeded[], b: readonly SignInNeeded[]) =>
  a === b ||
  (a.length === b.length &&
    a.every((one, i) => one.host === b[i].host && one.ended === b[i].ended));

const sameMode = (a: ModeDiffers | null, b: ModeDiffers | null) =>
  a === b ||
  (a !== null &&
    b !== null &&
    a.set === b.set &&
    a.reported === b.reported &&
    a.harness === b.harness);

/** `told` taken: what the core noticed of its chat now. The same states where nothing changed. */
export function noticed(states: ChatStates, told: ChatNoticed): ChatStates {
  const was = states.noticed?.[told.session];
  // A core older than T1-44 tells no mode.
  const now: Noticed = {
    stuck: told.stuck,
    leftWork: told.left_work,
    mode: told.mode ?? null,
    signIn: told.sign_in ?? NO_SIGN_INS,
    // A core older than G12b tells no locks.
    unlocked: told.unlocked ?? NO_UNLOCKED,
    // A core older than #9507 tells no lock not read.
    lockUnread: told.lock_unread ?? NO_LOCK_UNREAD,
    // A core older than #9736 tells no undeclared run.
    undeclared: told.undeclared ?? null,
    // A core older than #10429 tells none ended for want of memory.
    memoryEnded: told.memory_ended ?? null,
    // A core older than #9010 tells no full disk.
    diskFull: told.disk_full ?? null,
  };
  if (
    was !== undefined &&
    was.stuck === now.stuck &&
    was.leftWork === now.leftWork &&
    sameMode(was.mode, now.mode) &&
    sameSignIns(was.signIn, now.signIn) &&
    sameUnlocked(was.unlocked, now.unlocked) &&
    sameUnlocked(was.lockUnread, now.lockUnread) &&
    JSON.stringify(was.undeclared) === JSON.stringify(now.undeclared) &&
    JSON.stringify(was.memoryEnded) === JSON.stringify(now.memoryEnded) &&
    JSON.stringify(was.diskFull) === JSON.stringify(now.diskFull)
  )
    return states;
  return { ...states, noticed: { ...states.noticed, [told.session]: now } };
}

/** A first answer folded under what has been told since: a chat told of already keeps that. */
export function noticedUnder(states: ChatStates, first: readonly ChatNoticed[]): ChatStates {
  return first.reduce(
    (now, told) => (now.noticed?.[told.session] === undefined ? noticed(now, told) : now),
    states,
  );
}
