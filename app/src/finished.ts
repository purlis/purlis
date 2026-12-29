// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { dequal } from "dequal/lite";
import { commands, type FinishedTask, type PlaneId } from "./bindings";
import { shownState, type Shown, type TaskFacts } from "./shownState";

/**
 * **A session's finished tasks** (#1485): the tasks a chat asked for that have ended. A task
 * ends at its report: purlis ends its program, and what stays is a row under the chat that
 * asked, with how it ended and its report.
 *
 * The rows are the core's (`finished_tasks`), read from the dispatch records and so the same
 * after the app is started again. This file reads them and says which fold:
 *
 * - **done and cancelled fold into one line**, "Finished (n)", with Clear finished;
 * - **every other end stays a row of its own** until it is cleared: failed, blocked, ended
 *   without a report, stopped by you, closed by you. A failure is never hidden behind a count.
 *
 * Clearing takes rows away and nothing else: the records stay, and the Dispatches tab still
 * lists them.
 */

/** A chat's finished tasks, as its rows are drawn: the ones that stand alone, oldest first,
 *  then the ones folded into the one line. */
export type Folded = { alone: FinishedTask[]; folded: FinishedTask[] };

/** Which of `tasks` fold, by the core's own word for each (`FinishedTask.folds`). */
export function foldedOf(tasks: readonly FinishedTask[]): Folded {
  return {
    alone: tasks.filter((task) => !task.folds),
    folded: tasks.filter((task) => task.folds),
  };
}

/** The finished tasks of each asking chat, by its number, in the order the core lists them. */
export function byAsker(tasks: readonly FinishedTask[]): ReadonlyMap<number, FinishedTask[]> {
  const by = new Map<number, FinishedTask[]>();
  for (const task of tasks) by.set(task.asker, [...(by.get(task.asker) ?? []), task]);
  return by;
}

/** A report's first line, which a finished row's tooltip says. */
export function firstLine(report: string): string {
  return report.split("\n").find((line) => line.trim() !== "") ?? "";
}

/**
 * What the record of a task that ended `how` says of it, as a chat's row is told it
 * (`TaskFacts`). A task whose program ended owing its report sent none, and nor did one the
 * person closed; one the person stopped sent the one short report it was given a turn for.
 * **Which of the person's two ways it was is the core's value, handed on as it is** (#1488):
 * the one function gives each its own word. A value a later core sends that this window does
 * not know is handed on too, and is not guessed at.
 */
function recordOf(how: FinishedTask["how"]): TaskFacts {
  if (how === "unreported") return { report: "failed", outcome: null, asking: null, request: null };
  if (how === "closed_by_person")
    return { report: "failed", outcome: how, asking: null, request: null };
  return { report: "sent", outcome: how, asking: null, request: null };
}

/**
 * **A finished task's state, as every row says a state** (#1484): the word and the shape the
 * one function gives a task with this record, so a task reads the same on its finished row as
 * it did on its chat's row in the moment before its program was ended. Nothing is asked of a
 * board: its program has ended.
 */
export function shownOf(task: Pick<FinishedTask, "how">): Shown | undefined {
  return shownState({
    board: undefined,
    needsYou: false,
    task: recordOf(task.how),
    harness: null,
  });
}

/** Why a finished task has no Reopen, where its record names no conversation. */
export const NO_CONVERSATION =
  "It cannot be reopened: its harness named no conversation to resume.";

/**
 * **Why Reopen does nothing for `task`**, or nothing where it reopens: the core's word on its
 * last Reopen, else that it names no conversation. What a finished row and a closed chat's card
 * (#6214) both say, on the button and beside it.
 */
export function whyNoReopen(
  task: Pick<FinishedTask, "reopens" | "not_reopened">,
): string | undefined {
  return task.reopens ? undefined : (task.not_reopened ?? NO_CONVERSATION);
}

/**
 * The core's own words for how a task ended (`FinishedTask.outcome`), where they say more
 * than its state's word does (a blocked task): what a row draws beside the state. Nothing
 * where the state's word is the core's, as it is for the two ends the person caused.
 */
export function qualifierOf(task: Pick<FinishedTask, "how" | "outcome">): string | undefined {
  return task.outcome === shownOf(task)?.word ? undefined : task.outcome;
}

/**
 * **The finished row of the task whose chat was `session`, which chat `asker` asked for**
 * (#1486's ended view reads it), or nothing. **By the number its chat had when it ended, and
 * never by its name**: a chat dispatches again under one name as a matter of course, and a
 * pane must not draw another task's report. A row with no number (a task that finished before
 * this app was started, or an entry that is not an ended task at all) is no pane's.
 */
export function finishedOf(
  finished: ReadonlyMap<number, readonly FinishedTask[]>,
  asker: number,
  session: number,
): FinishedTask | undefined {
  return (finished.get(asker) ?? []).find((task) => task.chat === session);
}

const NONE: readonly FinishedTask[] = [];

/**
 * The finished tasks of `plane`'s open chats, by asking chat, read when the view mounts, each
 * time `changed` changes (the window's own sign that a chat started, ended or closed), and
 * again on `read`. A list that cannot be read is no list: nothing is drawn as finished that the
 * core did not say is.
 *
 * `settled` says the rows are the ones read for this `changed`, or that the read for it has
 * failed: what `useRowsUntilRead` waits for.
 *
 * **`readQuietly` reads them again without drawing anything for it** (#4729): rows equal to the
 * ones held are not drawn again. It is for an answer of the sidebar's equal to the one held,
 * which moves no `changed`, though a finished row can have changed under it (Clear finished).
 * Only the newest read, of either kind, is drawn.
 */
export function useFinishedTasks(
  plane: PlaneId,
  changed: unknown,
): {
  finished: ReadonlyMap<number, FinishedTask[]>;
  read: () => void;
  readQuietly: () => void;
  settled: boolean;
} {
  const [known, setKnown] = useState<{
    plane?: PlaneId;
    tasks: readonly FinishedTask[];
    /** The `changed` these were read for, or the last one a read was answered for. */
    readFor?: unknown;
  }>({ tasks: NONE });
  const [asked, setAsked] = useState(0);
  const newest = useRef(0);
  const now = useRef(plane);
  useEffect(() => {
    now.current = plane;
  }, [plane]);
  useEffect(() => {
    const mine = ++newest.current;
    let gone = false;
    // A read that gave no list leaves the rows as they were, and is still an answer.
    const unread = () => {
      if (!gone && mine === newest.current) setKnown((was) => ({ ...was, readFor: changed }));
    };
    void commands
      .finishedTasks(plane)
      .then((answer) => {
        if (gone || mine !== newest.current) return;
        if (answer.status !== "ok" || !Array.isArray(answer.data)) return unread();
        setKnown({ plane, tasks: answer.data, readFor: changed });
      })
      // A list that cannot be read shows none.
      .catch(unread);
    return () => {
      gone = true;
    };
  }, [plane, changed, asked]);
  const tasks = known.plane === plane ? known.tasks : NONE;
  const finished = useMemo(() => byAsker(tasks), [tasks]);
  const read = useCallback(() => setAsked((count) => count + 1), []);
  const readQuietly = useCallback(() => {
    const mine = ++newest.current;
    const at = now.current;
    void commands
      .finishedTasks(at)
      .then((answer) => {
        if (mine !== newest.current || answer.status !== "ok" || !Array.isArray(answer.data))
          return;
        const tasks = answer.data;
        setKnown((was) =>
          was.plane === at && dequal(was.tasks, tasks) ? was : { ...was, plane: at, tasks },
        );
      })
      // A read that cannot be read leaves the rows as they were.
      .catch(() => undefined);
  }, []);
  return { finished, read, readQuietly, settled: known.readFor === changed };
}

/**
 * **A task's row stays until the finished row that replaces it is read.** A task that ends
 * leaves the list of chats one command before its finished row arrives, so the rows below it
 * would move up and then down again within a moment. `rows` is handed on as it is, but for
 * that moment: while a task that was listed is gone from it and the finished rows are not
 * `settled` for it yet, that task's row is kept where it stood. Only its row: a chat that
 * arrives, a rename and a chat that is not a task going are drawn at once.
 */
export function useRowsUntilRead<Row extends { session: number; mode: string | null }>(
  rows: readonly Row[],
  settled: boolean,
): readonly Row[] {
  // The list as it stood before the task left, kept for as long as a row of it is held.
  const [before, setBefore] = useState(rows);
  const drawn = useMemo(() => rowsUntilRead(rows, before, settled), [rows, before, settled]);
  if (drawn === rows && before !== rows) setBefore(rows);
  return drawn;
}

/**
 * `rows`, with each task row of `before` that is gone from them put back after the row it
 * followed there, while the finished rows are not `settled`. `rows` itself, the same array,
 * where nothing is kept.
 */
export function rowsUntilRead<Row extends { session: number; mode: string | null }>(
  rows: readonly Row[],
  before: readonly Row[],
  settled: boolean,
): readonly Row[] {
  if (settled || before === rows) return rows;
  const listed = new Set(rows.map((row) => row.session));
  const kept = before.filter((row) => row.mode === "task" && !listed.has(row.session));
  if (kept.length === 0) return rows;
  const drawn = [...rows];
  const there = new Set(listed);
  for (const row of kept) {
    // After the nearest row above it in `before` that is drawn, or first where none is.
    let above = before.indexOf(row) - 1;
    while (above >= 0 && !there.has(before[above].session)) above -= 1;
    const at = above < 0 ? 0 : drawn.findIndex((one) => one.session === before[above].session) + 1;
    drawn.splice(at, 0, row);
    there.add(row.session);
  }
  return drawn;
}
