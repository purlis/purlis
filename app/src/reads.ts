// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef } from "react";
import {
  CancelledError,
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
import { commands, POOL_DISK, type PlaneId } from "./bindings";
import { LANES } from "./commandOrder";
import { listen, untilStopped } from "./here";
import { followPlaneChanged, SETTINGS, SIDEBAR, type Interest } from "./planeChanged";
import { afterPaint, useShownAndPainted } from "./projectShown";
import { HIBERNATION_CHANGED, LOST, MCP_FAILED, TASK_QUIET } from "./paneEvents";
import { CLUSTER_POOL_ADDED, POLICY_CHANGED, TLS_POOL_ADDED } from "./sandboxEvents";

/**
 * **Stale the moment it lands, whatever the wall clock does** (#8255). TanStack judges an answer
 * stale once `dataUpdatedAt + staleTime <= Date.now()`. With `0`, an answer dated ahead of a wall
 * clock stepped back (NTP, a time zone or DST change, a person setting it) looks fresh, so a
 * reader that mounts or comes to the front is not asked for, and an {@link askRead} is handed
 * what is held: a `withinOneTick` reader then draws nothing until the next reason (H15 forbids it
 * the held answer), and a caller is handed a read from before its ask. With no finite age, no
 * date is ever ahead of `Date.now()` by enough to be fresh, and no stale timer is set
 * (`isValidTimeout` takes only a finite age of 0 or more). `reads.test.tsx` holds it, with a
 * stepped clock, for any bump of `@tanstack/react-query`.
 */
const STALE_AT_ONCE = -Infinity;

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
 *
 * **How it holds to them, on TanStack's parts**: a read asked again is `query.fetch()` after a
 * silent `query.cancel({ silent: true })`, never `refetchQueries` or `invalidateQueries`, whose
 * `cancelRefetch` cancels the read in flight only where the key already holds an answer
 * (query-core's `query.js`, `fetch`): the first read of a key would be joined, not dropped. Whether
 * a read is in flight is the query's `fetchStatus`, and a reader come while one is in flight is
 * heard as the cache's `observerAdded`. Each of these is query-core's own behaviour, not its
 * documented promise, so `reads.test.tsx` is the gate for any bump of `@tanstack/react-query`: its
 * contract tests must pass on the new version before it lands.
 */
export const reads = new QueryClient({
  defaultOptions: {
    queries: {
      // Never fresh past the moment it landed: a reader that asks again is sent to the core.
      staleTime: STALE_AT_ONCE,
      // Nothing is kept once no reader holds it.
      gcTime: 0,
      // A refused read is said, and the next ask is the core's; nothing asks again by itself.
      retry: false,
      // What moves a read is what each one follows (`Heard`), never the browser's own sense of
      // focus or of the network: a command is not a request over the Internet. Inert here, as
      // the window has no `QueryClientProvider` mounting the client and never wires TanStack's
      // `focusManager`: said so that wiring one later does not start asking on focus.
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
 * - `{ event, about }`: the core's word about one project (`"project"`) or one chat (`"chat"`),
 *   asked again only for the key of the one its `plane`, and `session`, name. Only which key is
 *   asked: nothing else the event carries is read, and what is drawn is the answer.
 * - `{ answered }`: each answer of another read of the same project, the one it is asked after.
 */
export type Heard =
  | { planeChanged: Interest }
  | "focus"
  | { event: string; about?: "project" | "chat" }
  | { answered: keyof Commands };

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

/**
 * The read of command `name`, under the key `[name, ...its arguments]`. A read that is `followed`
 * is asked again only for a reason (what it is {@link Heard} to follow, a reader's `again`) and as
 * a reader mounts: never for a reader whose project comes back to the front with nothing heard
 * meanwhile. Its answer holds until a reason (`staleTime: Infinity`), a reason heard while no
 * reader is drawn marks it to be asked once one is ({@link askAgain}), and a refused read is asked
 * again as its reader is next drawn (TanStack marks a refused query invalidated). A pane's notices
 * are such reads: a switch between projects asks none of them, as before the store (FS-W4b).
 */
function readOf<K extends keyof Commands>(
  name: K,
  sharing: Sharing,
  heard: readonly Heard[],
  { followed = false }: { followed?: boolean } = {},
) {
  const read = (...args: Args<K>) =>
    queryOptions({
      ...(followed ? { staleTime: Infinity, refetchOnMount: "always" as const } : {}),
      queryKey: [name, ...args] as const,
      queryFn: async ({ queryKey }): Promise<Answer<K>> => {
        // Asked again for a reason since the last paint: sent once the window is painted, unless
        // it was dropped meanwhile (`askNow`), whose read after it is the one sent. Never by its
        // `signal`: reading it changes what the last reader's unmount does to a read in flight.
        const hash = hashKey(queryKey);
        if (untilPainted.has(hash)) {
          const waiting = { dropped: false };
          waitingForPaint.set(hash, waiting);
          await painted;
          if (waitingForPaint.get(hash) === waiting) waitingForPaint.delete(hash);
          if (waiting.dropped) throw new CancelledError({ silent: true });
        }
        sent(queryKey);
        // Looked up as it is asked: `keepTheirOrder` and the answers' timing wrap `commands`.
        const said = await (commands[name] as unknown as Ask)(...args);
        // An answer of nothing is `null`: TanStack holds `undefined` as no answer, and an error.
        if (said.status === "ok") return (said.data ?? null) as Answer<K>;
        throw new Refused(String((said as { error?: unknown }).error));
      },
      meta: { sharing, heard },
    });
  return Object.assign(read, { heard });
}

/** What the sandbox notices follow: the project's settings, and the window come back. */
const SANDBOX: readonly Heard[] = [{ planeChanged: SETTINGS }, "focus"];

/**
 * What a chat's pane notices follow (FS-W4b): the core's word about the chat, and only its.
 * Each read is the chat's and is moved by the core outside any lane, so an ask a tick later is
 * never handed one from before it.
 */
const ofTheChat = <K extends keyof Commands>(name: K, event: string) =>
  readOf(name, "withinOneTick", [{ event, about: "chat" }], { followed: true });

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
   * this machine's policy and pools, which the core says as it reads them (`sandboxEvents.ts`).
   */
  chatsOnOlderSandbox: readOf("chatsOnOlderSandbox", "withinOneTick", [
    "focus",
    { event: POLICY_CHANGED },
    { event: CLUSTER_POOL_ADDED },
    { event: TLS_POOL_ADDED },
  ]),
  /** Why each chat runs at its level (#5207), asked after each answer of the chats behind. */
  chatsLevelWhy: readOf("chatsLevelWhy", "withinOneTick", [{ answered: "chatsOnOlderSandbox" }]),
  /** What each chat the person runs without the sandbox passes on to its own persona's tasks
   *  (#7612 part 2): read again as the chats' rows move, which a task joining its question, an
   *  answer and a lapse all move, and as the project's settings do, which hold its policy. Never
   *  at a focus: nothing it says moves without one of the two. */
  chatsPassOn: readOf("chatsPassOn", "withinOneTick", [
    { planeChanged: SIDEBAR },
    { planeChanged: SETTINGS },
  ]),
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
  // A pane's notices, read as the pane is given the chat, and the second again as a chat starts or
  // ends (its reader's `again`): not as the project comes back.
  chatSkillsMissing: readOf("chatSkillsMissing", "whileInFlight", [], { followed: true }),
  tasksSharingAFolder: readOf("tasksSharingAFolder", "whileInFlight", [], { followed: true }),
  skillDrafts: readOf("skillDrafts", "whileInFlight", []),
  /**
   * A chat's pane notices (FS-W4b, #7913): each read once as its pane is given the chat, and
   * again as the core says it moved. Before, each notice listened and read for itself, and the
   * hibernated band and the hibernated screen each read the same chat's.
   */
  mcpFailures: ofTheChat("mcpFailures", MCP_FAILED),
  /**
   * And as the window comes back into focus (#8581): the core judges a left-behind mark against
   * the runners left behind as it answers, and `purlis pool left-behind --remove`, run from a
   * terminal, tells the app nothing, so a removed home stops being named when the person is back.
   */
  chatLostWithTheHost: readOf(
    "chatLostWithTheHost",
    "withinOneTick",
    [{ event: LOST, about: "chat" }, "focus"],
    { followed: true },
  ),
  taskQuiet: ofTheChat("taskQuiet", TASK_QUIET),
  // The core says it of the project, for any of its chats (`chatState.ts` reads it so too).
  chatHibernated: readOf(
    "chatHibernated",
    "withinOneTick",
    [{ event: HIBERNATION_CHANGED, about: "project" }],
    { followed: true },
  ),
  /**
   * Where a pool's link stands (#7865): Pool setup's strip asks it every few seconds while it is
   * drawn, since a link's tries move with nothing the core says. It reaches no machine.
   */
  poolSetupStanding: readOf("poolSetupStanding", "whileInFlight", []),
  /**
   * The machine's build slots, as a project's line shows them (#9561): the status bar's Builds
   * item asks it again on a beat while the window is shown and drawn and its project in front
   * (`BuildSlots.tsx`, `whileShown.ts`), since the session host's pool moves with nothing the
   * core says. Kept by project: each answer names that project's own builds alone. Nothing else
   * (a focus, a switch between projects) asks it.
   */
  buildSlots: readOf("buildSlots", "whileInFlight", [], { followed: true }),
  /**
   * Each pool's disk as the core looked at it last (#10756): the Notice of a low one, its page and
   * its line in the list draw one answer, asked again as the core says it looked. It reaches no
   * runner.
   */
  poolsDisk: readOf("poolsDisk", "whileInFlight", [{ event: POOL_DISK }], { followed: true }),
} as const;

/** The options of one of {@link READS}, as its factory makes them: its key carries its type. */
type ReadOptions<T, K extends QueryKey> = UseQueryOptions<T, Error, T, K> & {
  queryKey: DataTag<K, T, Error>;
};

/** The keys asked again for a reason since the last paint, each sent once the window is painted. */
const untilPainted = new Set<string>();
/**
 * The read of each key that waits for the paint, until it is sent: `dropped` once it is cancelled
 * meanwhile, so it is never sent. Its own, not {@link untilPainted}'s, which the paint clears before
 * the reads waiting for it go on.
 */
const waitingForPaint = new Map<string, { dropped: boolean }>();
/** Settled once the window is next painted, when one of {@link untilPainted} is owed. */
let painted: Promise<void> = Promise.resolve();
let owing: (() => void) | undefined;

/**
 * **Asks `query` of the core again, once the window is next painted**: every reason to ask it
 * before then (the settings changed on disk, a chat started, the window come back) is the one
 * ask, which is sent after all of them, so no reader is handed a read from before a reason it
 * asked for. The read in flight at the reason is dropped at once, so its answer is never drawn,
 * and whoever waited for it is handed the one after the paint: it is that read, already begun,
 * that waits for the paint before it is sent. Sent as a project's view is caught up after a paint
 * (`projectShown.tsx`), so a reason heard as the window comes back shares the ask of the others
 * heard with it. `atOnce` asks now, for a change asked in the read's lane (`followTheLanes`).
 */
function askAgain(query: Query, atOnce = false): void {
  if (atOnce) {
    untilPainted.delete(query.queryHash);
    return askNow(query, { atOnce });
  }
  if (untilPainted.has(query.queryHash)) return;
  // No reader drawn to ask for: the key is marked, so the next reader drawn asks it, where a
  // `followed` read would otherwise hand it the answer from before the reason.
  if (query.state.fetchStatus === "idle" && !query.isActive()) return void query.invalidate();
  if (owing === undefined) {
    painted = new Promise((open) => {
      owing = afterPaint(() => {
        owing = undefined;
        untilPainted.clear();
        open();
      });
    });
  }
  untilPainted.add(query.queryHash);
  askNow(query, { atOnce: true });
}

/**
 * **Asks `query` now**: the read in flight, if any, is dropped and a new one is sent, whose answer
 * is handed to whoever waited for the one dropped. Not where the read in flight may be shared:
 * one sent in this tick, which started after whatever moved in it, or one yet to be sent after
 * the paint, unless `atOnce`. Asked only for a reader drawn, or one waiting, unless `held` (asked
 * after another read's answer, which a reader only holds). A read dropped while it waits for the
 * paint is never sent.
 */
function askNow(query: Query, { atOnce = false, held = false } = {}): void {
  const inFlight = query.state.fetchStatus !== "idle";
  if (
    inFlight &&
    !atOnce &&
    (sentThisTick.has(query.queryHash) || untilPainted.has(query.queryHash))
  )
    return;
  if (!inFlight && !held && !query.isActive()) return;
  if (inFlight) {
    const waiting = waitingForPaint.get(query.queryHash);
    if (waiting !== undefined) {
      waiting.dropped = true;
      waitingForPaint.delete(query.queryHash);
    }
    void query.cancel({ silent: true });
  }
  void query.fetch().catch(() => undefined);
}

/**
 * **An ask that may not be handed a read begun before it** (`withinOneTick`, H15): where one is in
 * flight from an earlier tick, it is asked again now, for everyone who reads the key. A reader
 * that mounts, a reader whose project comes to the front, a caller of {@link askRead}.
 */
function askedAnew(query: Query): void {
  if (query.meta?.sharing === "withinOneTick" && query.state.fetchStatus !== "idle") askNow(query);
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
    if ("event" in heard) {
      const about = heard.about;
      return untilStopped(
        listen<unknown>(heard.event, ({ payload }) => {
          if (about === undefined || namesTheKey(payload, query.queryKey, about)) again();
        }),
      );
    }
    return () => undefined;
  });
  return () => {
    for (const stop of stops) stop();
  };
}

/**
 * Whether an event's `payload` names the project of `key` (`[name, plane, ...]`), and its chat
 * (`[name, plane, session]`) where it is about one: only which key to ask again. A payload that
 * names no project names every key, and one that names no chat every chat of its project.
 */
function namesTheKey(payload: unknown, key: QueryKey, about: "project" | "chat"): boolean {
  // A word that names no project is taken to name every key: asking is the safe way to be wrong.
  if (typeof payload !== "object" || payload === null) return true;
  const named = payload as { plane?: unknown; session?: unknown };
  if (named.plane === undefined) return true;
  if (named.plane !== key[1]) return false;
  return about === "project" || named.session === undefined || named.session === key[2];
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
    // everyone, now, as its own mount asks. One that only holds what is read (`useHeld`), or is
    // not drawn yet, asks nothing here: `useRead` asks as it is drawn.
    if (event.observer.options.enabled !== false) askedAnew(query);
  } else if (
    event.type === "updated" &&
    ((event.action.type === "success" && event.action.manual !== true) ||
      event.action.type === "error")
  ) {
    // Each answer of the core's, and not a change's returned state written through (`manual`).
    const [name, plane] = query.queryKey as readonly [string, PlaneId];
    for (const after of askedAfter(name))
      for (const one of queriesOf(after, plane)) askNow(one, { held: true });
  }
});

/**
 * **The core's answer to `read`, as the command answers it**, shared with every ask of its key
 * its {@link Sharing} allows: for a caller outside a component, or one that reads once. Asked
 * after a reason to ask the key again and before the window is next painted, it is handed the
 * read sent after that paint, so it waits for the paint too.
 */
export function askRead<T, K extends QueryKey>(
  read: ReadOptions<T, K>,
): Promise<{ status: "ok"; data: T } | { status: "error"; error: string }> {
  const query = reads.getQueryCache().find({ queryKey: read.queryKey, exact: true });
  if (query !== undefined) askedAnew(query);
  // Asked always, even of a followed read (`staleTime: Infinity`), which would hand back what it
  // holds without asking: the caller asks for the core's answer now.
  return reads
    .fetchQuery({ ...(read as FetchQueryOptions<T, Error, T, K>), staleTime: STALE_AT_ONCE })
    .then(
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
 * **`read`'s answer, for a component that draws it**: `undefined` until the first answer to an
 * ask made since it mounted, then the newest. A reader that mounts onto a key another reader
 * holds draws what is held at once where its {@link Sharing} is `whileInFlight`; where it is
 * `withinOneTick`, nothing until an answer since it mounted, as no ask is handed a read from
 * before it (H15). Asked as the reader mounts, and only while its project is in front and painted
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
  const { data, isFetchedAfterMount } = useQuery({ ...read, enabled: drawn }, reads);
  const hash = hashKey(read.queryKey);
  // Drawn after it mounted, as its project comes to the front: TanStack's own ask, as `enabled`
  // turns, joins a read in flight and is heard as no `observerAdded`. After `useQuery`'s effect,
  // so a read that effect began is in this tick, and not asked twice. A `withinOneTick` reader
  // that mounted behind, onto an answer another reader holds that TanStack does not ask again (a
  // `followed` read), would draw nothing: it may not draw that answer (H15), so it asks.
  const wasDrawn = useRef(drawn);
  useEffect(() => {
    const before = wasDrawn.current;
    wasDrawn.current = drawn;
    if (!drawn || before) return;
    const query = reads.getQueryCache().get(hash);
    if (query === undefined) return;
    if (
      query.meta?.sharing === "withinOneTick" &&
      query.state.fetchStatus === "idle" &&
      !isFetchedAfterMount
    )
      askNow(query);
    else askedAnew(query);
  }, [drawn, hash, isFetchedAfterMount]);
  const was = useRef(again);
  useEffect(() => {
    if (Object.is(was.current, again)) return;
    was.current = again;
    const query = reads.getQueryCache().get(hash);
    if (query !== undefined) askAgain(query);
  }, [again, hash]);
  return read.meta?.sharing === "withinOneTick" && !isFetchedAfterMount ? undefined : data;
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
 * asked before the change, which the change dropped (`followTheLanes`). Only over a key a reader
 * holds: one written where none is would be held with nothing it follows, and outlive its
 * readers. An answer of nothing is `null`, as a read's is.
 */
export function wroteThrough<T, K extends QueryKey>(read: ReadOptions<T, K>, answer: T): void {
  if (reads.getQueryCache().find({ queryKey: read.queryKey, exact: true }) === undefined) return;
  reads.setQueryData<T>(read.queryKey, (answer ?? null) as T);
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
  untilPainted.clear();
  waitingForPaint.clear();
  reads.clear();
  sentThisTick.clear();
}
