// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The turn's finish row in Updates › Mine** (T1-31, R-241, R-178 to R-182; Q131, Q164): one
 * row for each turn of a chat's that ended ("Finished its turn"), and one for each of its own
 * runs that ended failed ("Failed"). **The core decides what a turn's end says**
 * (`purlis_core::eventlog::finishes`, B2): a turn whose block was still unresolved when it ended
 * (no later success on the same target, and no Allow) gains "· 1 blocked this turn"; this window
 * only draws what it counted.
 *
 * - **One row per turn** (R-179): keyed by the event that ended it, whatever its count.
 * - **Never a failure** (R-180): a blocked turn's row is a finished turn's, in its style and
 *   its list, and no failure notification is sent of it (`notificationPrefs.SOURCES`).
 * - **Grouped across chats** (R-181): identical finish rows of several chats are one row that
 *   names them all ({@link groupedFinishes}); its Read and Dismiss settle each.
 * - **Quiet's "stopped after a block"** (R-182): {@link stoppedAfterBlock} is the bucket's test.
 * - **A window-only ask no chat waits on sits here** (T1-42, R-329, Q181): the core lists it
 *   apart from Asks (`Asking.on_finish_rows`) once its chat's turn has ended, and it is drawn on
 *   that chat's newest finish row, its words under the line and its control beside them
 *   ({@link finishRowsOf}). A chat with no finish counted yet gets one, so the ask is never
 *   drawn nowhere. Such a row stands alone, never grouped with another chat's.
 */
import { useEffect, useRef, useState } from "react";
import {
  commands,
  type FinishedBlock,
  type FinishedTurn,
  type FinishedTurns,
  type InboxUpdate,
  type LocksStamp,
  type PlaneId,
  type Shown,
  type UpdateNoted,
} from "./bindings";
import { answerThrough } from "./asks";
import type { ChatStates, Chats } from "./chatState";
import { OPEN_THE_CHAT_LOG, openTheChatLogOf } from "./chatLog";
import type { UpdateAnswer } from "./InboxUpdatesList";
import { allowsNextTime, waysOut } from "./blockWays";

/** What a finish row adds where its turn ended with blocks still unresolved (Q164). */
export const BLOCKED_THIS_TURN = (blocked: number) => `· ${blocked} blocked this turn`;

/** What a finished turn's row says. */
export const FINISHED_ITS_TURN = "Finished its turn";

/** What a failed chat's row says. */
export const FAILED = "Failed";

/** The end of a finish row's key whose turn ended after a block. */
const BLOCKED_KEY = ":blocked";

/**
 * **The key of `turn`'s row**: its chat's number, the event that ended it, and whether a block
 * stopped it. The event is the chat's own (the core finds it through the chat's logged id), so
 * a kept row whose key no finish answered now has is of a chat not open here under that number.
 */
export const finishKey = (turn: FinishedTurn) =>
  `finish:${turn.session}:${turn.key}${!turn.failed && turn.blocked > 0 ? BLOCKED_KEY : ""}`;

/**
 * **Which chats a finish row's ways out act on** (Q272, Q273): Tell the chat… types only into
 * the chats whose own turn holds a block that offers it, never into every chat of a grouped
 * row, and Go to chat goes to the chat that holds the Can't-tell block. Allow next time (T1-34)
 * allows a target only for the chats whose own turn holds a sandbox block of it that offers it.
 * Each chat once, in the order the turns come.
 */
export function finishWaysTo(
  turns: readonly FinishedTurn[],
  keys: readonly string[],
): { tell: number[]; go: number | undefined; allow: { session: number; target: string }[] } {
  const these = new Set(keys);
  const tell: number[] = [];
  const allow: { session: number; target: string }[] = [];
  let go: number | undefined;
  for (const turn of turns) {
    if (turn.failed || !these.has(finishKey(turn))) continue;
    const ways = waysOut(turn.blocks);
    if (ways.includes("tell") && !tell.includes(turn.session)) tell.push(turn.session);
    if (ways.includes("go") && go === undefined) go = turn.session;
    for (const block of turn.blocks)
      if (
        allowsNextTime(block) &&
        block.target !== null &&
        !allow.some((one) => one.session === turn.session && one.target === block.target)
      )
        allow.push({ session: turn.session, target: block.target });
  }
  return { tell, go, allow };
}

/**
 * **`turns`, with a finish for each chat of `asks` that has none counted** (R-329): its turn
 * ended, or the core would not have listed its ask apart, so the ask has a row to sit on.
 */
function withAnEndFor(
  turns: readonly FinishedTurn[],
  asks: readonly Shown[],
): readonly FinishedTurn[] {
  const counted = new Set(turns.filter((turn) => !turn.failed).map((turn) => turn.session));
  const added = new Map<number, FinishedTurn>();
  for (const ask of asks)
    if (!counted.has(ask.session) && !added.has(ask.session))
      added.set(ask.session, {
        session: ask.session,
        key: `ask-${ask.ask}`,
        at: ask.since ?? Math.floor(Date.now() / 1000),
        failed: false,
        blocked: 0,
        blocks: [],
      });
  return added.size === 0 ? turns : [...turns, ...added.values()];
}

/** **The finish rows of `turns`**, each named by its chat, and one for each chat of `asks`
 *  that has none counted (R-329). */
export function finishUpdates(
  turns: readonly FinishedTurn[],
  nameOf: (session: number) => string,
  asks: readonly Shown[] = [],
): UpdateNoted[] {
  return withAnEndFor(turns, asks).map((turn) => ({
    key: finishKey(turn),
    kind: turn.failed ? "chat-failed" : "turn-finished",
    at: turn.at,
    session: turn.session,
    chain: [nameOf(turn.session)],
    says: turn.failed
      ? FAILED
      : turn.blocked > 0
        ? `${FINISHED_ITS_TURN} ${BLOCKED_THIS_TURN(turn.blocked)}`
        : FINISHED_ITS_TURN,
  }));
}

/** What a window-only ask adds to the finish row it sits on: its words, and its answers. */
export type OnAFinishRow = { more: string; answers: readonly UpdateAnswer[] };

/**
 * **The window-only asks on each finish row, by the row's key** (T1-42, R-329): each ask on its
 * chat's newest finish ({@link withAnEndFor} gives one to a chat with none), its words under the
 * line and each of its options an answer, sent through the path the ask names
 * ({@link answerThrough}), the same press its row in Asks makes. An answer that allows waits for
 * the row to settle, as every update's does (`InboxUpdatesList`). `reread` reads the asks again
 * once it is answered.
 */
export function finishAsksOf({
  plane,
  turns,
  asks,
  reread,
}: {
  plane: PlaneId;
  turns: readonly FinishedTurn[];
  asks: readonly Shown[];
  reread: () => void;
}): ReadonlyMap<string, OnAFinishRow> {
  const newest = new Map<number, FinishedTurn>();
  for (const turn of withAnEndFor(turns, asks)) {
    if (turn.failed) continue;
    const was = newest.get(turn.session);
    if (was === undefined || turn.at >= was.at) newest.set(turn.session, turn);
  }
  const on = new Map<string, { more: string[]; answers: UpdateAnswer[] }>();
  for (const ask of asks) {
    const turn = newest.get(ask.session);
    if (turn === undefined) continue;
    const key = finishKey(turn);
    const row = on.get(key) ?? { more: [], answers: [] };
    const what = ask.answer.via === "trust-clone" ? ask.answer.folder : ask.says;
    row.more.push(ask.says);
    for (const option of ask.options)
      row.answers.push({
        label: option.label,
        name: `${option.label}: ${what}`,
        title: TRUSTS_IT,
        allows: option.allows,
        // A refusal is said on the row (Q274), as an ask's row says it.
        press: () =>
          answerThrough(plane, ask, option.id)
            .catch((err: unknown) => String(err))
            .finally(reread),
      });
    on.set(key, row);
  }
  // Two asks on one row would draw two buttons alike (Q274): each then shows its whole name.
  return new Map(
    [...on].map(([key, row]) => {
      const labels = row.answers.map((answer) => answer.label);
      const answers = row.answers.map((answer) =>
        labels.indexOf(answer.label) === labels.lastIndexOf(answer.label)
          ? answer
          : { ...answer, label: answer.name },
      );
      return [key, { more: row.more.join(" "), answers }];
    }),
  );
}

/** What Trust this clone does, as its tooltip on a finish row. */
const TRUSTS_IT =
  "Record this clone as yours, so chats in its workspace can use your GitHub access with it.";

/**
 * **The finish rows of `turns`, with the window-only asks no chat waits on** (T1-42, R-329):
 * each row as {@link finishUpdates} makes it, and where an ask of `asks` sits on it, its words
 * and its control ({@link finishAsksOf}).
 */
export function finishRowsOf({
  plane,
  turns,
  asks,
  nameOf,
  reread,
}: {
  plane: PlaneId;
  turns: readonly FinishedTurn[];
  asks: readonly Shown[];
  nameOf: (session: number) => string;
  reread: () => void;
}): ({ update: UpdateNoted } & Partial<OnAFinishRow>)[] {
  const on = finishAsksOf({ plane, turns, asks, reread });
  return finishUpdates(turns, nameOf, asks).map((update) => ({
    update,
    ...on.get(update.key),
  }));
}

/** **Whether `update` is a finish row whose turn ended after a block** (R-182). */
export const stoppedAfterBlock = (update: Pick<InboxUpdate, "kind" | "key">): boolean =>
  update.kind === "turn-finished" && update.key.endsWith(BLOCKED_KEY);

/** What every block result's way to its Chat log says, whatever chat it names (R-226). */
export const CHAT_LOG_ANSWER = {
  label: OPEN_THE_CHAT_LOG,
  title: "See what was blocked, in its chat log.",
} as const;

/**
 * **A block result's way to its chat's Chat log** (R-226, T1-37): the answer of a finish row
 * whose turn ended after a block ({@link stoppedAfterBlock}), naming the chat called `name`.
 * `open` opens that chat's Chat log at its blocks.
 */
export function chatLogAnswer(name: string, open: () => void): UpdateAnswer {
  return {
    ...CHAT_LOG_ANSWER,
    name: openTheChatLogOf(name),
    press: () => {
      open();
      return undefined;
    },
  };
}

/** A row as Updates lists it, and every update it stands for. */
export type Grouped = { update: InboxUpdate; keys: readonly string[] };

/**
 * **`updates` with identical finish rows grouped across chats** (R-181), in their order: the
 * finished turns of several chats that say the same and are read alike are one row, where the
 * newest of them stands, naming each chat once. Any other update stands alone.
 */
export function groupedFinishes(
  updates: readonly InboxUpdate[],
  /** The rows that stand alone: each finish row a window-only ask sits on (R-329). */
  apart: ReadonlySet<string> = new Set(),
): Grouped[] {
  const out: { update: InboxUpdate; keys: string[]; names: string[] }[] = [];
  const groups = new Map<string, (typeof out)[number]>();
  for (const update of updates) {
    if (update.kind !== "turn-finished" || apart.has(update.key)) {
      out.push({ update, keys: [update.key], names: [] });
      continue;
    }
    const same = `${update.says}\n${update.read}`;
    const name = update.chain.at(-1) ?? "";
    const group = groups.get(same);
    if (group === undefined) {
      const one = { update, keys: [update.key], names: [name] };
      groups.set(same, one);
      out.push(one);
      continue;
    }
    group.keys.push(update.key);
    if (!group.names.includes(name)) group.names.push(name);
  }
  return out.map(({ update, keys, names }) =>
    names.length > 1
      ? { update: { ...update, session: null, chain: [names.join(", ")] }, keys }
      : { update, keys },
  );
}

/** The states a chat's turn has ended in: `waiting` on the person, `done` and `failed`. */
const ENDED = new Set(["waiting", "done", "failed"]);

/** **Each chat's last end**: when it last moved to an end, or `undefined` while its turn runs. */
const endsOf = (states: ChatStates): Map<number, number | undefined> =>
  new Map(
    Object.entries(states.bySession).map(([session, state]) => [
      Number(session),
      ENDED.has(state) ? (states.movedAt[Number(session)] ?? 0) : undefined,
    ]),
  );

/**
 * **Whether a chat's move from `was` to the end `now` logs a finish** (C3 review 2, B1): a turn
 * that ends does, and so does a run that fails, but a chat that leaves an end for `done` (a
 * clean exit, `RunEnded(None)` in `eventlog::finishes`) began no turn, and neither did one the
 * window first learns the state of (a move from `unknown`, as a chat starts; #8092), unless it
 * moves straight to `failed`: a harness with no state hook stays `unknown`, and a non-zero exit
 * or a signal takes it to `failed`, which logs a failed finish (`RunEnded(Some)`). A move from
 * `unknown` to `waiting` can still be a real turn's end, for a harness with a stop hook alone:
 * it is read once at the move, and only the read again is lost. A move from `done` to `done`,
 * or from `waiting` to `waiting`, at a new time is a turn whose run the window was told of in
 * the same frame as its end (`heldStore.ts`), and logs one.
 */
const logsAFinish = (was: string | undefined, now: string) =>
  !(was === "unknown" && now !== "failed") &&
  !(now === "done" && was !== undefined && was !== now && ENDED.has(was));

const NONE: readonly FinishedTurn[] = [];

/** **`data` as the core's finishes**, or `undefined` where it is no such answer (a test's loose
 *  mock): then it counts as none. */
const finishesIn = (
  data: FinishedTurns,
): { turns: readonly FinishedTurn[]; locks: LocksStamp } | undefined => {
  const said = data as Partial<FinishedTurns> | null;
  return said !== null && Array.isArray(said.turns) && typeof said.locks === "string"
    ? { turns: said.turns, locks: said.locks }
    : undefined;
};

/** **What was last asked of a chat's finishes**: at which of its ends, by which read. */
type AskedOf = { end: number | undefined; read: number };

/**
 * **How far a chat waiting on a finish of its end has been asked again** (C3 review 2, B1):
 * `"soon"` once a read came back short and the timed read again is armed, `"next"` once a
 * second read, timed or not, came back short too and the chat is named at the next read. Past
 * that its end counts as read through (#8092). A chat whose second short read came before the
 * timed read again is `"held"`: not named until that timed read, which makes it `"next"`, so
 * its last naming never comes earlier than {@link READ_AGAIN_MS} after the first.
 */
type Owed = { step: "none" | "soon" | "held" | "next" };

/** How long after a read that did not reach a chat's end it is asked again (B1): the host
 *  writes the line that ended the turn as soon as the window is told of it. */
export const READ_AGAIN_MS = 1_000;

/**
 * **The finishes of every chat of `plane` the window knows of** (R-178), as the core counts
 * them (`finished_turns`): asked again only when a chat's turn ends (it moves to an end it was
 * not at), never on a poll and never on a move within a turn. **It listens to the chats outside
 * React**, so a move redraws nothing here (`MovedRenders`): only an answer that changes what is
 * shown does. **The read waits for the next task**, so a project that comes forward paints
 * before it is asked, and the ends of one burst are one read. An answer for another project, or
 * one that is no answer of finishes (a test's loose mock), is none.
 *
 * **A read names only the chats whose finishes may have changed** (C3, #7903): each chat whose
 * turn ended since it was last asked, by the end it is at, and each chat not asked yet. What is
 * held of each other chat stands, since a chat's finishes change only as its turn ends; what is
 * shown is every chat's, in the order the window knows them, as one read of them all answers.
 *
 * **Only the newest answer is kept, chat by chat** (Q263): each read is numbered, and its answer
 * for a chat is dropped once a later read has answered for that chat. **A read that failed is
 * asked again when a turn next ends**, whichever chat's, for every chat it named.
 *
 * **A chat whose move logs a finish is read through its end only once an answer shows a finish
 * of it not held before** (C3 review, B1). Where the session host writes the event log (#2003),
 * the window is told a chat moved before the host writes the line that ended its turn
 * (`hooks.rs`, `record`), so a read can come first and miss it. The core's own word settles it:
 * each finish is keyed by the id of the event that ended it, and a list holding none of a
 * chat's not held already did not read past its end. Nothing the window is told proves the line
 * written, since the move is told before it: only an answer does.
 *
 * **What a short read costs is bounded, end by end** (C3 review 2, B1; strict since #8092): a
 * short answer arms a read again {@link READ_AGAIN_MS} later, and the chat is named at the next
 * two reads, whichever comes first, that timed read or one sent for another chat's end; after
 * that its end counts as read through. So a move to an end that logs no finish costs at most two
 * more namings of that chat, however close together other chats end: a chat that asks mid-turn
 * (running to waiting logs no turn's end), or one whose end the window could not tell from a
 * turn's. **The last of the two is never sent before the timed read**: a chat whose second short
 * answer came for another chat's end is held until the timer fires, so however fast other chats
 * end, a line written within {@link READ_AGAIN_MS} of the first short answer is read. A clean
 * exit (waiting to done), or a chat whose state the window first learns, is expected to log none
 * ({@link logsAFinish}) and costs none. A chat's first answer is held to this too when it holds
 * no finish at all: a chat seen working before any read is asked first at its end, and may lose
 * the race as well. A chat seen working before any read that has older finishes from the last
 * day is not asked again: its first answer holds finishes not held before, so it counts as
 * reading through its end.
 *
 * **What the bound leaves out**: a line written after the timed read is sent is not shown
 * until the chat next ends. If it ends again at E2, E1's finish arriving then counts as reading
 * through E2, so E2's own finish, if that read was short too, waits for the end after.
 *
 * **A chat's levels follow the Locks** (#8066): what a block's Allow next time offers
 * (`allow_levels`) is read from the project's policy Locks, and each answer says the stamp of
 * the Locks it was read under. Each chat's answer is held with its stamp, and once the newest
 * answer says another, each chat holding a block read under an older one is asked again at
 * once; a chat with no block offers no level and is not, and a chat held for its timed read
 * again is left to it, since that read names it anyway. The stamp is the core's answer,
 * compared on read, never anything an event says. So the levels of a chat idle at a blocked
 * finish follow a Locks change at the next read, whichever chat's turn ends, and while the
 * Locks stay as they were a read names no more chats. A press is checked against the Locks
 * again in the core whatever the row offered.
 *
 * Only the last day's finishes are answered (`finishedturns.rs`): rows the window keeps age on
 * their own in its kept Inbox list, and only where this machine keeps no such list are they
 * drawn from what is answered here.
 */
export function useFinishedTurns(plane: PlaneId, chats: Chats): readonly FinishedTurn[] {
  const { store } = chats;
  const [held, setHeld] = useState<{ plane: PlaneId; turns: readonly FinishedTurn[] }>();
  /** The project whose finishes were last set. */
  const heldFor = useRef<PlaneId>(undefined);
  useEffect(() => {
    let live = true;
    /** Each chat's end as last seen; a chat first seen at an end is a turn that ended. */
    let seen = new Map<number, number | undefined>();
    /** Each chat's state as last seen. */
    let states: Readonly<Record<number, string>> = {};
    /** What was last asked of each chat; a chat not here is asked at the next read. */
    const asked = new Map<number, AskedOf>();
    /** Each chat's finishes as last answered, the number of the read that answered them, and
     *  the stamp of the Locks their levels were read under, where the answer said one. */
    const answered = new Map<
      number,
      { read: number; turns: readonly FinishedTurn[]; locks: LocksStamp | undefined }
    >();
    /** The stamp the newest read answered under, and that read's number. */
    let newest: { read: number; locks: LocksStamp } | undefined;
    /** The chats whose move to an end logs a finish no answer has shown yet. */
    const owed = new Map<number, Owed>();
    let said = "";
    /** The read waiting for the next task, if one is. */
    let pending: ReturnType<typeof setTimeout> | undefined;
    /** The timed read again of chats a read did not reach the end of, if one waits. */
    let again: ReturnType<typeof setTimeout> | undefined;
    /** The number of the last read sent. */
    let sent = 0;
    /** Whether `session`, at its end `end`, is to be asked again. */
    const due = (session: number, end: number | undefined) => {
      const last = asked.get(session);
      return last === undefined || (end !== undefined && last.end !== end);
    };
    /** Reads the chats due at the next task, unless that read is already waiting. */
    const soon = () => {
      if (pending === undefined) pending = setTimeout(() => read(), 0);
    };
    /**
     * Asks again each chat holding a block whose levels were read under Locks the newest answer
     * no longer says (#8066), unless a read sent since already asks it. A chat not asked is
     * left due for the next read as it is.
     */
    const restamp = () => {
      if (newest === undefined) return;
      let stale = false;
      for (const [session, held] of answered) {
        if (held.locks === undefined || held.locks === newest.locks) continue;
        if (!held.turns.some((turn) => turn.blocks.length > 0)) continue;
        // A held chat waits for the timed read, which names it: named sooner, its last naming
        // would come before READ_AGAIN_MS (#8092).
        if (owed.get(session)?.step === "held") continue;
        const last = asked.get(session);
        if (last === undefined || last.read > newest.read) continue;
        asked.delete(session);
        stale = true;
      }
      if (stale) soon();
    };
    /** Every chat's finishes as held, in the order the window knows the chats. */
    const show = () => {
      const turns = [...seen.keys()].flatMap((session) => answered.get(session)?.turns ?? []);
      const now = JSON.stringify(turns);
      if (now === said) return;
      said = now;
      // No finish, where none was held, is nothing new: a chat's first end drew the view for it.
      if (turns.length === 0 && heldFor.current !== plane) return;
      heldFor.current = plane;
      setHeld({ plane, turns });
    };
    /** Reads the chats due. The timed read again, if armed, stays armed. */
    const read = () => {
      if (pending !== undefined) clearTimeout(pending);
      pending = undefined;
      if (!live) return;
      const sessions = [...seen].filter(([session, end]) => due(session, end));
      if (sessions.length === 0) return;
      const which = ++sent;
      for (const [session, end] of sessions) asked.set(session, { end, read: which });
      /** The chats of this read not asked again since, asked again when a turn next ends. */
      const failed = () => {
        for (const [session] of sessions)
          if (asked.get(session)?.read === which) asked.delete(session);
      };
      void commands
        .finishedTurns(
          plane,
          sessions.map(([session]) => session),
        )
        .then((answer) => {
          if (!live) return;
          if (answer.status !== "ok") return failed();
          const finished = finishesIn(answer.data);
          const list = finished !== undefined;
          const data = finished?.turns ?? NONE;
          if (finished !== undefined && which > (newest?.read ?? 0))
            newest = { read: which, locks: finished.locks };
          let againSoon = false;
          for (const [session] of sessions) {
            if (!seen.has(session)) continue;
            const was = answered.get(session);
            if ((was?.read ?? 0) > which) continue;
            const turns = data.filter((turn) => turn.session === session);
            answered.set(session, { read: which, turns, locks: finished?.locks });
            const owes = owed.get(session);
            if (owes === undefined || asked.get(session)?.read !== which) continue;
            // A list with no finish of this chat's not held before did not read past its end.
            const held = new Set(was?.turns.map((turn) => turn.key));
            const short = list && !turns.some((one) => !held.has(one.key));
            // A held chat named again moved to a new end that logs none: its bound is spent too.
            if (!short || owes.step === "next" || owes.step === "held") {
              owed.delete(session);
              continue;
            }
            if (owes.step === "soon") {
              // Its last naming never comes before the timed read again, if one is armed.
              owes.step = again === undefined ? "next" : "held";
              if (owes.step === "held") continue;
            } else {
              owes.step = "soon";
              againSoon = true;
            }
            asked.delete(session);
          }
          if (againSoon) {
            if (again !== undefined) clearTimeout(again);
            again = setTimeout(() => {
              again = undefined;
              for (const [session, owes] of owed)
                if (owes.step === "held") {
                  owes.step = "next";
                  asked.delete(session);
                }
              read();
            }, READ_AGAIN_MS);
          }
          restamp();
          show();
        })
        .catch(() => {
          if (live) failed();
        });
    };
    const look = () => {
      const known = store.statesFor(chats.plane);
      const now = endsOf(known);
      let ended = false;
      for (const [session, at] of now) {
        if (at === undefined || seen.get(session) === at) continue;
        ended = true;
        // A chat first seen at an end is read as it is: there is nothing older to miss.
        if (!seen.has(session)) continue;
        // A move that logs none leaves what an earlier end still owes as it was.
        if (logsAFinish(states[session], known.bySession[session]))
          owed.set(session, { step: "none" });
      }
      seen = now;
      states = known.bySession;
      // A chat the window no longer knows of is let go of: known again, it is asked again. Its
      // rows stand until the next answer is shown, as they did before reads named chats.
      for (const session of [...asked.keys()]) if (!now.has(session)) asked.delete(session);
      for (const session of [...answered.keys()]) if (!now.has(session)) answered.delete(session);
      for (const session of [...owed.keys()]) if (!now.has(session)) owed.delete(session);
      if (ended) soon();
    };
    look();
    const stop = store.subscribe(look);
    return () => {
      live = false;
      if (pending !== undefined) clearTimeout(pending);
      if (again !== undefined) clearTimeout(again);
      stop();
    };
  }, [plane, store, chats.plane]);
  return held?.plane === plane ? held.turns : NONE;
}

/**
 * **What the finish rows `keys` offer ways out of** (T1-33, R-300): the unresolved blocks of
 * the turns they stand for, each once, a grouped row's every chat's. A failed run's row, or a
 * turn with no block left, offers none.
 */
export function finishWaysOf(
  turns: readonly FinishedTurn[],
  keys: readonly string[],
): FinishedBlock[] {
  const these = new Set(keys);
  const seen = new Set<string>();
  const out: FinishedBlock[] = [];
  for (const turn of turns) {
    if (turn.failed || !these.has(finishKey(turn))) continue;
    for (const block of turn.blocks) {
      const said = JSON.stringify([
        block.source,
        block.qualifier,
        block.target_kind,
        block.target,
        block.harness,
      ]);
      if (seen.has(said)) continue;
      seen.add(said);
      out.push(block);
    }
  }
  return out;
}
