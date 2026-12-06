// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import {
  commands,
  REPOS_MODEL_CHANGED,
  type FolderRow,
  type PlaneId,
  type ReposModel,
  type ReposModelChanged,
} from "./bindings";
import { listen, untilStopped } from "./here";

/**
 * **How the Repos view follows the core's model** (V3, #8135; R-304's window side, design §7.2):
 * it asks `repos_model` once, then patches what it holds with each `repos-model-changed`, in
 * `generation` order. The core numbers its events one counter per plane, stepping by one
 * (D28.18), so the view always knows whether it missed one.
 *
 * - **Held while the ask is out.** An event that arrives before `repos_model` answers is held,
 *   and applied after the answer; one at or below the answer's `generation` is already in it,
 *   and is dropped.
 * - **A gap asks again, once.** An event whose `generation` is not the last one plus one means
 *   one was missed: the view drops what it held and asks for the whole model again. Events that
 *   arrive while that ask is out are held as before, so it never asks twice for one gap.
 * - **An old event is dropped.** One at or below the last generation is already applied.
 *
 * Unlike the window's other reads (`reads.ts`), the event's rows are drawn as sent: design
 * §7.2's event carries the rows that moved, so 168 folders cost one row's draw, not one ask.
 */
export type Following = {
  /** The model as last applied, its rows in place; none before the first answer. */
  model: ReposModel | undefined;
  /** Whether the view waits for a whole model: from mount, after a gap, or after an ask
   *  failed, until an answer comes. */
  asking: boolean;
  /** Whether a `repos_model` ask is out now. After one fails, none is, until an event comes. */
  out: boolean;
  /** Events heard while it is, in the order they came. */
  held: ReposModelChanged[];
};

/** What the view does next: what it now holds, and whether to ask the whole model again. */
export type Step = { following: Following; ask: boolean };

/** **How long a follower waits to ask again after a failed ask** (the project still opening,
 *  when no event will come), doubling each time up to {@link LAST_RETRY_MS}. */
export const FIRST_RETRY_MS = 1_000;

/** The longest wait between two asks that failed. */
export const LAST_RETRY_MS = 30_000;

/** **At mount**: nothing held, and the first ask out. */
export const ASKING: Following = { model: undefined, asking: true, out: true, held: [] };

/** **The model answered**: it, with each held event after its `generation` applied in turn. */
export function answered(following: Following, answer: ReposModel): Step {
  let model = answer;
  for (const event of following.held) {
    if (event.generation <= model.generation) continue;
    if (event.generation !== model.generation + 1)
      return { following: { model, asking: true, out: true, held: [] }, ask: true };
    model = applied(model, event);
  }
  return { following: { model, asking: false, out: false, held: [] }, ask: false };
}

/**
 * **The ask failed** (the project still opening, say): nothing held is kept, since none of it
 * can be placed without a model. The view asks again on its retry's time ({@link retried}), or
 * sooner, at the next event, as a gap would. It stays as it was, busy before its first answer.
 */
export function failed(following: Following): Following {
  return { ...following, out: false, held: [] };
}

/** **The retry's time came** after a failed ask: ask again, unless an event has already. */
export function retried(following: Following): Step {
  if (!following.asking || following.out) return { following, ask: false };
  return { following: { ...following, out: true }, ask: true };
}

/** **An event was heard** for this view's plane. */
export function heard(following: Following, event: ReposModelChanged): Step {
  const { model } = following;
  if (following.asking || model === undefined) {
    // With no ask out (the last one failed), this event is the reason to ask again.
    const ask = !following.out;
    return { following: { ...following, out: true, held: [...following.held, event] }, ask };
  }
  if (event.generation <= model.generation) return { following, ask: false };
  if (event.generation !== model.generation + 1)
    return { following: { model, asking: true, out: true, held: [] }, ask: true };
  return { following: { ...following, model: applied(model, event) }, ask: false };
}

const keyOf = (workspace: string, id: string) => `${workspace}\u0000${id}`;

/**
 * **`model` with `event` applied**: its head in place of everything that is not a row, each
 * repo keeping its rows, then the rows gone taken out and the rows upserted put in: in their
 * place where the row was there, else at the end of its repo. A row the event does not name is
 * the same object as before, so the view draws only the rows that moved. A new row goes at its
 * repo's end, not where a fresh ask would place it: V3's list has no order of its own, and U1's
 * groups sort the rows they draw.
 *
 * The generation never starts again while the window lives: it is one counter per plane, kept
 * outside the emitter, so a project held again continues it (D28.18).
 */
export function applied(model: ReposModel, event: ReposModelChanged): ReposModel {
  const gone = new Set(event.rows_gone.map((row) => keyOf(row.workspace, row.id)));
  const upserted = new Map<string, FolderRow>(
    event.rows_upserted.map(({ workspace, row }) => [keyOf(workspace, row.id), row]),
  );
  const before = new Map(
    model.workspaces.map((ws) => [ws.workspace, new Map(ws.repos.map((r) => [r.repo, r.folders]))]),
  );
  const workspaces = event.head.workspaces.map((ws) => {
    const kept = before.get(ws.workspace);
    const placed = new Set<string>();
    const repos = ws.repos.map((repo) => {
      const was = kept?.get(repo.repo) ?? [];
      const folders = was
        .filter((row) => !gone.has(keyOf(ws.workspace, row.id)))
        .flatMap((row) => {
          const key = keyOf(ws.workspace, row.id);
          const now = upserted.get(key);
          if (now === undefined) return [row];
          placed.add(key);
          // A row upserted under another repo moves there (below).
          return now.repo === repo.repo ? [now] : [];
        });
      return { ...repo, folders };
    });
    // Once each, by its last state: the map holds one row per key.
    for (const [key, row] of upserted) {
      if (!key.startsWith(keyOf(ws.workspace, ""))) continue;
      if (placed.has(key) && repos.some((r) => r.folders.includes(row))) continue;
      const home = repos.find((r) => r.repo === row.repo);
      if (home !== undefined) home.folders = [...home.folders, row];
    }
    return { ...ws, repos };
  });
  return { ...event.head, generation: event.generation, workspaces };
}

/** Whether `answer` is a model with its list. A real core never answers otherwise; a stand-in
 *  core in a test may answer `null`, which says nothing is held. */
function isAModel(answer: unknown): answer is ReposModel {
  return (
    typeof answer === "object" &&
    answer !== null &&
    Array.isArray((answer as Partial<ReposModel>).set_aside_notices)
  );
}

/**
 * **The loop that follows `plane`'s model**, one copy for every part of the window that does
 * (the Repos view, the Explorer's set-aside lines; #9134): asked once the window listens for
 * the event, so none falls between the answer and the listener, then kept by each event in
 * order. `onStep` is told what the follower now holds, each time it changes. An ask that fails
 * leaves it as it was and is asked again after a wait that doubles each time, or at the next
 * event, whichever comes first.
 *
 * @returns Its stop: nothing is told after it. The app is told the view is closed once the last
 *   ask has settled (`repos_model` answers off the window's thread and this on it, so sent at
 *   once it could land first and leave the window holding the plane, R-305). A window gone first
 *   has let go already, so a close that cannot be sent is no loss.
 */
export function followModel(plane: PlaneId, onStep: (following: Following) => void): () => void {
  let held: Following = ASKING;
  let gone = false;
  /** The last ask sent, settled or not: the close waits for it. */
  let last: Promise<unknown> = Promise.resolve();
  let retry: ReturnType<typeof setTimeout> | undefined;
  let failures = 0;
  const step = ({ following, ask: again }: Step) => {
    held = following;
    onStep(held);
    if (again) ask();
  };
  const fails = () => {
    if (gone) return;
    held = failed(held);
    onStep(held);
    const wait = Math.min(FIRST_RETRY_MS * 2 ** failures, LAST_RETRY_MS);
    failures += 1;
    retry = setTimeout(() => {
      retry = undefined;
      if (!gone) step(retried(held));
    }, wait);
  };
  const ask = () => {
    clearTimeout(retry);
    retry = undefined;
    last = commands.reposModel(plane).then((answer) => {
      if (gone) return;
      if (answer.status !== "ok") return fails();
      failures = 0;
      // An answer that is no model (a stand-in core's) holds nothing, and nothing more is asked.
      if (!isAModel(answer.data)) return;
      step(answered(held, answer.data));
    }, fails);
  };
  const listening = listen<ReposModelChanged>(REPOS_MODEL_CHANGED, ({ payload }) => {
    if (gone || payload.plane !== plane) return;
    step(heard(held, payload));
  });
  const unlisten = untilStopped(listening);
  listening.then(
    () => !gone && ask(),
    () => !gone && ask(),
  );
  return () => {
    gone = true;
    clearTimeout(retry);
    unlisten();
    void last.finally(() => commands.reposViewClosed(plane).catch(() => {}));
  };
}
