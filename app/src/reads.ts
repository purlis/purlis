// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef } from "react";
import {
  QueryClient,
  hashKey,
  isCancelledError,
  queryOptions,
  useQuery,
  type DataTag,
  type FetchQueryOptions,
  type Query,
  type QueryKey,
  type UseQueryOptions,
} from "@tanstack/react-query";
import { commands, type PlaneId } from "./bindings";
import { LANES } from "./commandOrder";
import { listen, untilStopped } from "./here";
import { followPlaneChanged, SETTINGS, type Interest } from "./planeChanged";
import { afterPaint, useShownAndPainted } from "./projectShown";

/**
 * **The window's one store of the core's reads** (FS-W4a, #7912, epic #7889): TanStack Query
 * (ruling of 2026-11-27), one client for the window's life, each read under a typed key.
 *
 * Every command the window sends enters the core through one queue on its main thread, so each
 * ask waits behind every ask before it, typing included. The window asked the same reads many
 * times in the same moment: `signingWaiting` seventeen times at once (H6), `sandboxState` once
 * for each of eight sandbox notices (FS-W0). A read here is asked once per key per moment, and
 * every reader of its key is handed the one answer.
 *
 * **What the store holds to** (the contract of #7912):
 *
 * - **One ask per key while one is in flight**, as each read's {@link Sharing} allows.
 * - **Asked again by the core's events, by key**: each read names what it follows
 *   ({@link Heard}), and the store follows it once for the key, not once for each reader. An
 *   event is only ever a reason to ask: what is drawn is the core's answer to the ask after it,
 *   never anything the event carried (the epic's rule).
 * - **Newest wins per key**: a read asked again cancels the one in flight, whose answer is then
 *   dropped, and a change's returned state is written over what was read before it
 *   ({@link wroteThrough}).
 * - **An equal answer draws nothing**: an answer equal to the one held is the one held (TanStack's
 *   structural sharing), so a reader of it is not drawn.
 * - **Errors are not kept**: a refused read is not asked again by itself, and is not an answer
 *   any reader is handed in place of the one it held; the next ask is sent to the core.
 * - **Nothing outlives its readers**: once no reader holds a key its answer goes, so a reader
 *   that comes later asks the core as it would have.
 * - **The `commandOrder` lanes stay under it**: a read is asked through `commands`, which
 *   `keepTheirOrder` wraps, so a read asked after a change in its lane waits for the change.
 * - **Asked only while drawn**: a reader asks only while its project is in front and painted
 *   ({@link useRead}), and the core's `plane-changed` is heard only while the window is drawn
 *   (`whenDrawing.ts`, through `followPlaneChanged`).
 */
export const reads = new QueryClient({
  defaultOptions: {
    queries: {
      // Never fresh past the moment it landed: a reader that asks again is sent to the core.
      staleTime: 0,
      // Nothing is kept once no reader holds it.
      gcTime: 0,
      // A refused read is said, and the next ask is the core's; nothing asks again by itself.
      retry: false,
      // What moves a read is what each one follows (`Heard`), never the browser's own sense of
      // focus or of the network: a command is not a request over the Internet.
      refetchOnWindowFocus: false,
      refetchOnReconnect: false,
      networkMode: "always",
    },
  },
});

/**
 * **How long an ask of a read may be handed one already in flight** (`sharedReads.ts` before
 * FS-W4a):
 *
 * - **`whileInFlight`**: any ask while the read runs. A later ask may be handed a read that
 *   started before it.
 * - **`withinOneTick`**: only the asks made in the same tick as it, the run of the window's code
 *   before it next waits (one commit's effects, say). An ask a tick later is sent to the core,
 *   which answers no ask with a read that started before it (`state_once`, `sandboxing.rs`,
 *   H15). It is the mode of a read that something outside its lane can change: a `settings`
 *   change on disk, a level confirmed, a policy accepted, a chat started, another window.
 */
export type Sharing = "whileInFlight" | "withinOneTick";

/**
 * **What a read is asked again for**, by the store, once for its key:
 *
 * - `{ planeChanged }`: the core's `plane-changed` for the key's project, where it concerns the
 *   answer named (`planeChanged.ts`).
 * - `"focus"`: the window coming back into focus, the cover for what no watcher reports: a file
 *   another window or a hand wrote (#1407). A reader behind another project asks once it is
 *   shown again, as {@link useRead} has it.
 * - `{ event }`: the core's word, to every project.
 * - `{ answered }`: each answer of another read of the same project, the one it is asked after.
 */
export type Heard =
  { planeChanged: Interest } | "focus" | { event: string } | { answered: keyof Commands };

declare module "@tanstack/react-query" {
  interface Register {
    queryMeta: { sharing: Sharing; heard: readonly Heard[] };
  }
}

/** A read the core refused, by the core's words: an error, and so not kept. */
export class Refused extends Error {}

type Commands = typeof commands;
type Ask = (...args: unknown[]) => Promise<{ status: "ok"; data: unknown } | { status: "error" }>;
/** What command `K` answers when it answers. */
type Answer<K extends keyof Commands> = Commands[K] extends (...args: never[]) => Promise<infer R>
  ? R extends { status: "ok"; data: infer D }
    ? D
    : never
  : never;
type Args<K extends keyof Commands> = Commands[K] extends (...args: infer A) => unknown ? A : never;

/** The hashes of the keys whose read was sent in this tick, which an ask in it may share. */
const sentThisTick = new Set<string>();

function sent(key: QueryKey): void {
  if (sentThisTick.size === 0) queueMicrotask(() => sentThisTick.clear());
  sentThisTick.add(hashKey(key));
}

/** The read of command `name`, under the key `[name, ...its arguments]`. */
function readOf<K extends keyof Commands>(name: K, sharing: Sharing, heard: readonly Heard[]) {
  const read = (...args: Args<K>) =>
    queryOptions({
      queryKey: [name, ...args] as const,
      queryFn: async ({ queryKey }): Promise<Answer<K>> => {
        sent(queryKey);
        // Looked up as it is asked: `keepTheirOrder` and the answers' timing wrap `commands`.
        const said = await (commands[name] as unknown as Ask)(...args);
        if (said.status === "ok") return said.data as Answer<K>;
        throw new Refused(String((said as { error?: unknown }).error));
      },
      meta: { sharing, heard },
    });
  return Object.assign(read, { heard });
}

/** What the sandbox notices follow: the project's settings, and the window come back. */
const SANDBOX: readonly Heard[] = [{ planeChanged: SETTINGS }, "focus"];

/**
 * **The reads the store holds**, each by its command, with its {@link Sharing} and what it is
 * asked again for. Each changes nothing the window could see, so one answer serves every reader
 * asking at once. Never a change, typing, a resize or anything else with an effect of its own
 * (`reads.test.tsx` holds none is a lane's change, writes a lane's file or waits by design).
 */
export const READS = {
  /**
   * The project's sandbox: what the eight sandbox notices and Settings draw (FS-W0, FS-W4a). In
   * the sandbox's lane, and moved outside it too: a level confirmed, a policy accepted, a chat
   * started, another window.
   */
  sandboxState: readOf("sandboxState", "withinOneTick", SANDBOX),
  /**
   * The chats left on an older sandbox (#1428). Moved by what the project's chats do, and by
   * this machine's policy and pools, which the core says as it reads them (`SandboxChanged.tsx`'s
   * `POLICY_CHANGED`, `CLUSTER_POOL_ADDED` and `TLS_POOL_ADDED`).
   */
  chatsOnOlderSandbox: readOf("chatsOnOlderSandbox", "withinOneTick", [
    "focus",
    { event: "sandbox-policy-changed" },
    { event: "cluster-pool-added" },
    { event: "tls-pool-added" },
  ]),
  /** Why each chat runs at its level (#5207), asked after each answer of the chats behind. */
  chatsLevelWhy: readOf("chatsLevelWhy", "withinOneTick", [{ answered: "chatsOnOlderSandbox" }]),
  // In the sandbox's lane and moved outside it by a chat started or another window's Allow, as
  // the sandbox's state is. Its asks at once are each pane's, a session apart, so sharing it
  // longer saved no ask (FS-G1b: one for a pane mounted, two panes' for a chat started).
  personaGrantsHeld: readOf("personaGrantsHeld", "withinOneTick", []),
  // It forgets a branch folder that is gone as it reads: a tidy-up that one ask does as well as
  // seventeen.
  signingWaiting: readOf("signingWaiting", "whileInFlight", []),
  // Asked again as a chat's skills move (#4094): an ask after a move is never handed the read
  // from before it. Its asks at once, a pane's chip and the Skills view's, share one.
  chatSkills: readOf("chatSkills", "withinOneTick", []),
  chatSkillsMissing: readOf("chatSkillsMissing", "whileInFlight", []),
  tasksSharingAFolder: readOf("tasksSharingAFolder", "whileInFlight", []),
  skillDrafts: readOf("skillDrafts", "whileInFlight", []),
} as const;

/** The options of one of {@link READS}, as its factory makes them: its key carries its type. */
type ReadOptions<T, K extends QueryKey> = UseQueryOptions<T, Error, T, K> & {
  queryKey: DataTag<K, T, Error>;
};

/** The keys asked again for a reason since the last paint, each asked once after the next. */
const owed = new Map<string, Query>();
let owing: (() => void) | undefined;

/**
 * **Asks `query` of the core again, once the window is next painted**: every reason to ask it
 * before then (the settings changed on disk, a chat started, the window come back) is the one
 * ask, which starts after all of them, so no reader is handed a read from before a reason it
 * asked for. Asked again as a project's view is caught up after a paint (`projectShown.tsx`),
 * so a reason heard as the window comes back shares the ask of the others heard with it.
 * `atOnce` asks now, for a change asked in the read's lane (`followTheLanes`).
 */
function askAgain(query: Query, atOnce = false): void {
  if (atOnce) return askNow(query, true);
  owed.set(query.queryHash, query);
  owing ??= afterPaint(() => {
    owing = undefined;
    const now = [...owed.values()];
    owed.clear();
    for (const one of now) askNow(one);
  });
}

/**
 * Asks `query` now: the read in flight, if any, is dropped and a new one is sent for whoever
 * reads it. Not where its read was sent in this tick already, which started after whatever moved
 * in it, unless `atOnce`.
 */
function askNow(query: Query, atOnce = false): void {
  if (!atOnce && sentThisTick.has(query.queryHash)) return;
  // A read in flight is waited for, by a reader or by `askRead`: the one after it answers them.
  const waited = query.state.fetchStatus !== "idle";
  if (waited) void query.cancel({ silent: true });
  if (waited || query.isActive()) void query.fetch().catch(() => undefined);
}

/** Every query of the store whose key is a read of `name`, of `plane` when one is named. */
function queriesOf(name: string, plane?: unknown): Query[] {
  return reads.getQueryCache().findAll({
    predicate: (query) =>
      query.queryKey[0] === name && (plane === undefined || query.queryKey[1] === plane),
  });
}

/** What the store follows for the key of `query`, as its {@link Heard} names. */
function follow(query: Query): () => void {
  const plane = query.queryKey[1] as PlaneId;
  const again = () => askAgain(query);
  const stops = (query.meta?.heard ?? []).map((heard): (() => void) => {
    if (heard === "focus") {
      window.addEventListener("focus", again);
      return () => window.removeEventListener("focus", again);
    }
    if ("planeChanged" in heard)
      return followPlaneChanged([plane], () => heard.planeChanged, again);
    if ("event" in heard) return untilStopped(listen(heard.event, again));
    return () => undefined;
  });
  return () => {
    for (const stop of stops) stop();
  };
}

/** The reads asked after each answer of `name`, by what they say they follow. */
const askedAfter = (name: string): string[] =>
  Object.entries(READS)
    .filter(([, read]) =>
      read.heard.some(
        (heard) => typeof heard === "object" && "answered" in heard && heard.answered === name,
      ),
    )
    .map(([after]) => after);

const following = new WeakMap<Query, () => void>();

reads.getQueryCache().subscribe((event) => {
  const query = event.query as Query;
  if (event.type === "added") following.set(query, follow(query));
  else if (event.type === "removed") {
    following.get(query)?.();
    following.delete(query);
  } else if (event.type === "observerAdded") {
    // A reader that asks, come while a read it may not share is in flight, asks again for
    // everyone, now, as its own mount asks. One that only holds what is read (`useHeld`) asks
    // nothing.
    if (
      event.observer.options.enabled !== false &&
      query.meta?.sharing === "withinOneTick" &&
      query.state.fetchStatus !== "idle" &&
      !sentThisTick.has(query.queryHash)
    )
      askNow(query);
  } else if (
    event.type === "updated" &&
    ((event.action.type === "success" && event.action.manual !== true) ||
      event.action.type === "error")
  ) {
    const [name, plane] = query.queryKey as readonly [string, PlaneId];
    for (const after of askedAfter(name)) for (const one of queriesOf(after, plane)) ask(one);
  }
});

/** Asks `query` whether or not a reader of it is drawn, sharing what its mode allows. */
function ask(query: Query): void {
  if (
    query.state.fetchStatus !== "idle" &&
    (query.meta?.sharing === "whileInFlight" || sentThisTick.has(query.queryHash))
  )
    return;
  if (query.state.fetchStatus !== "idle") void query.cancel({ silent: true });
  void query.fetch().catch(() => undefined);
}

/**
 * **The core's answer to `read`, as the command answers it**, shared with every ask of its key
 * its {@link Sharing} allows: for a caller outside a component, or one that reads once.
 */
export function askRead<T, K extends QueryKey>(
  read: ReadOptions<T, K>,
): Promise<{ status: "ok"; data: T } | { status: "error"; error: string }> {
  const query = reads.getQueryCache().find({ queryKey: read.queryKey, exact: true });
  if (
    query !== undefined &&
    query.state.fetchStatus !== "idle" &&
    query.meta?.sharing === "withinOneTick" &&
    !sentThisTick.has(query.queryHash)
  )
    void query.cancel({ silent: true });
  return reads.fetchQuery(read as FetchQueryOptions<T, Error, T, K>).then(
    (data) => ({ status: "ok", data }),
    (error: unknown) => {
      if (error instanceof Refused) return { status: "error", error: error.message };
      // Only where the store itself is let go of (a test's window, gone) with the read unanswered.
      if (isCancelledError(error))
        return { status: "error", error: "The read was let go of before it was answered." };
      throw error;
    },
  );
}

/**
 * **`read`'s answer, for a component that draws it**: `undefined` until the first answer, then
 * the newest. Asked as the reader mounts, and only while its project is in front and painted
 * (`projectShown.tsx`): a project behind asks nothing, and asks once as it is shown again. The
 * store asks again for what the read follows; `again` is a reason of this reader's own, such as
 * a chat started or a press that was refused: each time it moves, the key is asked again, for
 * every reader of it. `shown` is whether its project is in front, for a reader drawn above its
 * project's `ProjectShownProvider` (the project's view), which is handed it.
 */
export function useRead<T, K extends QueryKey>(
  read: ReadOptions<T, K>,
  again?: unknown,
  shown = true,
): T | undefined {
  const drawn = useShownAndPainted() && shown;
  const { data } = useQuery({ ...read, enabled: drawn }, reads);
  const hash = hashKey(read.queryKey);
  const was = useRef(again);
  useEffect(() => {
    if (Object.is(was.current, again)) return;
    was.current = again;
    const query = reads.getQueryCache().get(hash);
    if (query !== undefined) askAgain(query);
  }, [again, hash]);
  return data;
}

/**
 * **What `read` holds, for a component that draws it and asks nothing itself**: a read another
 * reader or the store asks, such as one asked after each answer of another (`{ answered }`).
 */
export function useHeld<T, K extends QueryKey>(read: ReadOptions<T, K>): T | undefined {
  return useQuery({ ...read, enabled: false }, reads).data;
}

/**
 * **A change's returned state, written over what `read` holds**: what a reader draws after an
 * answer of its own (an offer answered, a list acknowledged) is that answer, newer than any read
 * asked before the change, which the change dropped (`followTheLanes`).
 */
export function wroteThrough<T, K extends QueryKey>(read: ReadOptions<T, K>, answer: T): void {
  reads.setQueryData<T>(read.queryKey, answer);
}

/** Asks `read` again for every reader of it, as a reason of the caller's own. */
export function readAgain<T, K extends QueryKey>(read: ReadOptions<T, K>): void {
  const query = reads.getQueryCache().find({ queryKey: read.queryKey, exact: true });
  if (query !== undefined) askAgain(query);
}

let followed = false;

/**
 * **A change asked in a lane drops the reads of its lane in flight for the same project**, and
 * asks them again, behind the change (`keepTheirOrder`): a reader that comes after the change is
 * never handed a read that started before it, even in the same tick, and the read before it no
 * longer answers over the change's own returned state. Once, for the life of the window, after
 * `keepTheirOrder`, as `main.tsx` wires them.
 */
export function followTheLanes(): void {
  if (followed) return;
  followed = true;
  const asks = commands as unknown as Record<string, Ask>;
  for (const { reads: laneReads, changes } of Object.values(LANES)) {
    const held = laneReads.filter((name) => name in READS);
    if (held.length === 0) continue;
    for (const name of changes) {
      const change = asks[name].bind(commands);
      asks[name] = (...args: unknown[]) => {
        const answer = change(...args);
        for (const read of held)
          for (const query of queriesOf(read, args[0]))
            if (query.state.fetchStatus !== "idle") askAgain(query, true);
        return answer;
      };
    }
  }
}

/** Forgets every read: a test's window is a new one. */
export function forgetTheReads(): void {
  owing?.();
  owing = undefined;
  owed.clear();
  reads.clear();
  sentThisTick.clear();
}
