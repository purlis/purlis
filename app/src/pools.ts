// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  commands,
  POOL_NETWORK_CHECKED,
  type ClusterContexts,
  type ClusterPoolAdding,
  type ClusterPoolKey,
  type HostForgeGiven,
  type HostForgeRow,
  type LimitRefused,
  type NativeHostAdding,
  type NativeHostKey,
  type NativeHostRow,
  type OldHome,
  type PlaneId,
  type RunnerStage,
  type RunsOnPick,
  type PoolAdding,
  type PoolChange,
  type PoolConnection,
  type PoolImageKind,
  type PoolLink,
  type PoolLimitRow,
  type PoolLimitsPage,
  type PoolNamedBy,
  type PoolPrice,
  type PoolProfiles as PoolProfilesAnswered,
  type PoolRemoval,
  type PoolRemoved,
  type PoolRow,
  type PoolSetupAdded,
  type PoolSetupLeft,
  type PoolSetupPrefill,
  type OlderRemoval,
  type PoolOlder,
  type PoolVersion,
  type PoolsShown,
  type RunnerImageOffered,
  type SignInProgram,
} from "./bindings";
import { listen, thisWindow, untilStopped } from "./here";
import { POOL_SETUP_STARTED, POOL_TRIED } from "./poolSetupAsked";
import { showSettingsLink } from "./settings/show";

/**
 * **This machine's Docker pools, as the window holds them** (#2679): one read, shared by the
 * Pools settings group, the palette and the Add a pool dialog, and read again after every add
 * and removal, so what is drawn is what the machine keeps. The Pools group is always offered (the
 * person's ruling of 2026-10-30), and says what a pool is until one is kept; Devices and the
 * other runner surfaces are offered only once one is ({@link anyPoolKept}). Add a pool…, in the
 * group and in the palette, is the way to the first.
 *
 * **A new pool's image is the one this version's release names**, or a newer one's where an
 * update is waiting ({@link readReleaseImage}, the person's ruling of 2026-10-30), asked as the
 * dialog opens.
 *
 * **Each pool's runner is asked once whether it answers with the key pinned for it**
 * ({@link askLink}), as the group comes on screen: a runner whose key changed gets a Notice with
 * Remove.
 *
 * **Each pool's runner is asked its version too** ({@link askVersion}, #2749): a row whose
 * runner runs another version than this machine says so.
 *
 * **Each pool's runner keeps this machine's profiles** ({@link askProfiles}, #2049): adding a
 * pool ends with them, each to sign in there, and the profile page says where each is signed in.
 *
 * **A cluster pool is added from the same dialog** (#3292): its kind chosen there, then its
 * kubeconfig's context and the cluster's Pool, then the cluster operator key that Pool names,
 * read ({@link checkClusterPoolKey}) and shown for the person to check before Add pool pins it
 * ({@link addClusterPool}). Its runner keeps none of this machine's profiles: it is a team's
 * cluster's, so adding one ends with nothing to sign in.
 *
 * **A runner removed outside purlis is made again on the person's word** ({@link
 * makeRunnerAgain}, #4149): its row, and the Notice of a refused start, offer Make the runner
 * again, which ends as adding a pool does, with its profiles kept there again.
 */
type Read =
  | { state: "reading" }
  | { state: "trouble"; trouble: string }
  | { state: "read"; shown: PoolsShown };

export type Held = {
  read: Read;
  /** Whether the Add a pool dialog is open. */
  adding: boolean;
  /** Which kind of pool it adds, as last chosen there (#3292). */
  kind: PoolKind;
  /** What Settings › Pools shows (#10265). */
  page: PoolsPage;
  /** What each pool's runner answered, or that it is being asked, by the pool's name. */
  links: Readonly<Record<string, PoolLink | "asking">>;
  /** Which version each pool's runner runs, by the pool's name, once it said (#2749). */
  versions: Readonly<Record<string, PoolVersion>>;
  /** This machine's profiles as each pool's runner keeps them, by the pool's name (#2049): the
   *  rows, that they are being asked, or why they could not be. */
  profiles: Readonly<Record<string, PoolProfiles>>;
  /** Each pool's limits, by the pool's name, once read, or why they could not be (#4285). */
  limits: Readonly<Record<string, PoolLimitsPage | { trouble: string }>>;
  /** The pool just added, whose profiles the dialog offers to sign in there, until Done. */
  added: string | undefined;
  /** The pool being removed, or forgotten here ({@link forgetPool}), while it is. */
  removing: string | undefined;
  /** The pool whose runner is being made again, while it is (#4149). */
  remaking: string | undefined;
  /** What each draft set up here is making, by the draft ({@link useSetupMake}). */
  setupMakes: SetupMakes;
  /** What Make the runner again did, by the pool's name, for its row to say (#4149). */
  remade: Readonly<Record<string, string>>;
  /** Why the last removal was refused, or what it left, in the core's words. */
  said: string | undefined;
  /** The pools whose Remove found their machine doesn't answer, by name: why, in Pool setup's
   *  words, and the machine, for the row's Forget it here to offer, until the pool is forgotten,
   *  removed or the Notice dismissed. */
  unreachable: Readonly<Record<string, Unreachable>>;
  /** The runner change of each pool whose end the person put away, by the pool's name (#10241). */
  putAway: Readonly<Record<string, number>>;
  /** Each pool's profiles as its runner last answered, kept while they are asked again, so what
   *  the list says of them holds still meanwhile. */
  answered: Readonly<Record<string, Exclude<PoolProfiles, "asking">>>;
  /** What the parts of a pool's detail hold for it, by the pool's name and then the part's
   *  ({@link useKept}). */
  kept: Readonly<Record<string, Readonly<Record<string, unknown>>>>;
};

/** A pool's tabs. Older runners is there only while it has some to say of. */
export type PoolTabId = "overview" | "settings" | "profiles" | "older";

/**
 * **What Settings › Pools shows** (#10265): a pool in one of its tabs, or a new pool's guided
 * setup, which runs there and nowhere else. Held here, so any part of the window opens the page
 * on what it is about, and the person comes back to what they left.
 */
export type PoolsPage = {
  /** A new pool is being set up: New pool stands in the list until its setup is closed. */
  settingUp: boolean;
  /** The setup is shown, rather than a pool. */
  onSetup: boolean;
  /** The pool shown; the first one listed until one is picked. */
  pool: string | undefined;
  tab: PoolTabId;
};

/** A pool's machine that doesn't answer, as its Remove found: `host`, and why in Pool setup's words. */
export type Unreachable = Omit<Extract<PoolRemoval, { state: "unreachable" }>, "state"> & {
  /** The machine answered, and refused (#7187, Refused): its removal says so as its own state. */
  answers: boolean;
};

/** A pool's kind: a runner on this machine's Docker, or one in a team's cluster (#3292). */
export type PoolKind = "docker" | "cluster";

const START: Held = {
  read: { state: "reading" },
  adding: false,
  kind: "docker",
  page: { settingUp: false, onSetup: false, pool: undefined, tab: "overview" },
  links: {},
  versions: {},
  profiles: {},
  limits: {},
  added: undefined,
  removing: undefined,
  remaking: undefined,
  setupMakes: {},
  remade: {},
  said: undefined,
  unreachable: {},
  putAway: {},
  answered: {},
  kept: {},
};
let held: Held = START;
const listeners = new Set<() => void>();
/** The newest read out: an answer to an older one is dropped. */
let reading = 0;

function set(change: (was: Held) => Held) {
  held = change(held);
  for (const one of listeners) one();
}

type Said<T> = { status: "ok"; data: T } | { status: "error"; error: string };

function caught<T>(sent: Promise<Said<T>>): Promise<Said<T>> {
  return sent.catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
}

/** Reads this machine's pools again. */
export async function rereadPools() {
  const mine = ++reading;
  const said = await caught(commands.dockerPools());
  if (mine !== reading) return;
  set((was) => ({
    ...was,
    read:
      said.status === "error"
        ? { state: "trouble", trouble: said.error }
        : // A core that answered nothing (an older one, or none) is said as trouble, never drawn.
          typeof said.data === "object" && said.data !== null && Array.isArray(said.data.pools)
          ? { state: "read", shown: said.data }
          : { state: "trouble", trouble: "purlis did not say which pools this machine keeps." },
  }));
}

/** Stops hearing the core's words about pools, once nothing draws them. */
let stopHearing: (() => void) | undefined;

/** Hears a pool gain its proof, from any chat's start, and Add a pool in another window (#9952).
 *  That Add is said only where a new pool's setup is open here ({@link usePoolSetupOpen}): it was
 *  that setup it replaced. */
function hear() {
  const stops = [
    untilStopped(listen(POOL_TRIED, () => void rereadPools())),
    untilStopped(listen(POOL_NETWORK_CHECKED, () => void rereadPools())),
    untilStopped(
      listen<{ window: string; left: PoolSetupLeft }>(POOL_SETUP_STARTED, ({ payload }) => {
        if (payload.window === thisWindow()) return;
        startedSetup(setupsOpen > 0 ? { ...payload.left, elsewhere: true } : undefined);
      }),
    ),
  ];
  stopHearing = () => stops.forEach((stop) => stop());
}

function subscribe(listener: () => void) {
  if (listeners.size === 0) {
    hear();
    held = {
      ...START,
      adding: held.adding,
      added: held.added,
      kind: held.kind,
      page: held.page,
      putAway: held.putAway,
      setupMakes: held.setupMakes,
    };
    void rereadPools();
  }
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) stopHearing?.();
  };
}

/** Back to nothing read and no dialog open, for a test: the store outlives a render, and a view
 *  mounted next draws what is held before it subscribes, so a read left by one test would be
 *  the next test's first picture (#6982). A read still on its way is dropped. */
export function forgetPools() {
  reading++;
  set(() => START);
}

export function usePools(): Held {
  return useSyncExternalStore(subscribe, () => held);
}

/**
 * **State of pool `pool` that outlives the part of its detail that draws it** (#10265), as
 * `useState` for the part named `part`. One tab of one pool is drawn at a time, so what a part
 * holds itself goes as the person looks at another: an answer still on its way would come to
 * nothing, and a choice not saved yet would be lost. It goes with the pool.
 */
export function useKept<T>(
  pool: string,
  part: string,
  start: T,
): [T, (to: T | ((was: T) => T)) => void] {
  const parts = usePools().kept[pool];
  const first = useRef(start);
  const value = parts !== undefined && part in parts ? (parts[part] as T) : start;
  const keep = useCallback(
    (to: T | ((was: T) => T)) =>
      set((was) => {
        const parts = was.kept[pool];
        const now = parts !== undefined && part in parts ? (parts[part] as T) : first.current;
        const next = typeof to === "function" ? (to as (was: T) => T)(now) : to;
        return { ...was, kept: { ...was.kept, [pool]: { ...parts, [part]: next } } };
      }),
    [pool, part],
  );
  return [value, keep];
}

/** The parts whose answers a pool's line in the list says too ({@link useKept}). */
export const KEPT = {
  updating: "update.runs",
  updateRefused: "update.refused",
  replacing: "replace.runs",
  replaceRefused: "replace.refused",
  imageRefused: "image.refused",
} as const;

/** What Update runner, Replace the runner and Change runner came to on pool `name`, as its line
 *  says it: that one runs, or that one was refused. */
export function runnerWorkOf(
  { kept }: Pick<Held, "kept">,
  name: string,
): { runs: boolean; failed: string | undefined } {
  const parts = kept[name] ?? {};
  return {
    runs: parts[KEPT.updating] === true || parts[KEPT.replacing] === true,
    failed:
      parts[KEPT.updateRefused] !== undefined
        ? "Update failed"
        : parts[KEPT.replaceRefused] !== undefined
          ? "Replace failed"
          : parts[KEPT.imageRefused] !== undefined
            ? "Change failed"
            : undefined,
  };
}

/** What a kept pool is: a runner on Docker, a claim in a cluster, or a machine that runs chats
 *  without Docker (#10266). */
export type KeptKind = "docker" | "cluster" | "native";

/** Which kind pool `name` is, as last read: `docker` where no other kind names it. */
export function kindOfPool({ read }: Pick<Held, "read">, name: string): KeptKind {
  if (read.state !== "read") return "docker";
  if ((read.shown.native ?? []).some((one) => one.name === name)) return "native";
  return (read.shown.clusters ?? []).some((one) => one.name === name) ? "cluster" : "docker";
}

/** Whether this machine keeps a pool of any kind, as last read: the palette offers Devices
 *  only then. */
export function anyPoolKept(): boolean {
  return (
    held.read.state === "read" &&
    held.read.shown.pools.length +
      (held.read.shown.clusters ?? []).length +
      (held.read.shown.native ?? []).length >
      0
  );
}

/** Opens the add pool dialog, on a Docker pool unless `kind` says otherwise. */
export function startAddingAPool(kind: PoolKind = "docker") {
  set((was) => ({ ...was, adding: true, kind }));
}

/** The Pools group's address in Settings. */
export const POOLS = "you.machine.pools";

const page = (to: Partial<PoolsPage>) => set((was) => ({ ...was, page: { ...was.page, ...to } }));

/** Shows pool `pool` on the Pools page, in the tab it was left in or in `tab`. A setup that runs
 *  goes on, in its line of the list. */
export function pickPool(pool: string, tab?: PoolTabId) {
  page({ onSetup: false, pool, ...(tab === undefined ? {} : { tab }) });
}

/** Shows the tab `tab` of the pool shown. */
export function pickPoolTab(tab: PoolTabId) {
  page({ tab });
}

/** Shows the new pool's setup that runs. */
export function pickPoolSetup() {
  page({ settingUp: true, onSetup: true });
}

/** **Opens Settings › Pools on pool `pool`**, in project `plane`'s window or the one in front. */
export function showPool(pool: string, tab: PoolTabId = "overview", plane?: string) {
  pickPool(pool, tab);
  showSettingsLink({ group: POOLS }, plane);
}

/**
 * **Closes a new pool's setup** (#10265). Nothing chosen is lost: what it made stands in the list,
 * and is shown now; an add not made yet is dropped as the next Add a pool… starts.
 */
export function closePoolSetup(made: string | undefined) {
  page({
    settingUp: false,
    onSetup: false,
    ...(made === undefined ? {} : { pool: made, tab: "overview" as const }),
  });
}

/** **Check pool `pool`** (#7134): Settings › Pools on its Overview, its runner asked again whether
 *  it answers, and which version it runs. An existing pool has no setup to go through (#10265). */
export async function checkPool(pool: string, plane?: string) {
  showPool(pool, "overview", plane);
  await Promise.all([askLink(pool), askVersion(pool)]);
}

/** Chooses which kind of pool the dialog adds (#3292). */
export function choosePoolKind(kind: PoolKind) {
  set((was) => ({ ...was, kind }));
}

/** Closes it. */
export function stopAddingAPool() {
  set((was) => ({ ...was, adding: false }));
}

/**
 * **Which setup the guide draws** (#6256): a count that moves each time Add a pool… or Add
 * another pool starts it again, so a guide already open starts from its first read. `left` is the
 * setup that start replaced, where the guide has it to say (#9952).
 */
export type SetupStart = { count: number; left?: SetupLeft };

/** The setup a new one replaced, and whether Add was pressed in another window (#9952). */
export type SetupLeft = PoolSetupLeft & { elsewhere: boolean };

let setupStart: SetupStart = { count: 0 };
const startListeners = new Set<() => void>();

function setStart(to: SetupStart) {
  setupStart = to;
  for (const one of startListeners) one();
}

function startedSetup(left?: SetupLeft) {
  set((was) => ({ ...was, setupMakes: {} }));
  setStart({ count: setupStart.count + 1, left });
}

/** A new pool being made by its setup, and what the last Create said where it made none. */
export type SetupMake = { making: boolean; refused?: string; breaks?: readonly string[] };

/** Each by its draft's id (ADR 0144), and by `` where nothing was chosen yet. */
type SetupMakes = Readonly<Record<string, SetupMake>>;

const NO_MAKE: SetupMake = { making: false };

/** `was` while it is a make that still runs, and else nothing: what the last one said is over. */
export const onlyAMake = (was: SetupMake): SetupMake => (was.making ? was : { making: false });

/**
 * **What draft `draft` is making**, for its guide. Leaving Settings takes the guide away while the
 * make goes on, so the guide that comes back says the pool is being made and offers no second
 * Create. It is the draft's own: what one pool's Create said, or still makes, is never another's.
 * What an earlier setup's make answers is dropped once another has started.
 */
export function useSetupMake(draft: string | null): {
  made: SetupMake;
  /** Whether any draft here is being made. */
  any: boolean;
  /** Says it of draft `of`, the one drawn where none is named. */
  setMade: (to: SetupMake | ((was: SetupMake) => SetupMake), of?: string | null) => void;
  /** What was made from no draft yet is made from `draft`, which the name typed for it started. */
  startedDraft: (draft: string) => void;
} {
  const makes = usePools().setupMakes;
  const [mine] = useState(() => setupStart.count);
  const change = useCallback(
    (to: (was: SetupMakes) => SetupMakes) => {
      if (mine === setupStart.count) set((was) => ({ ...was, setupMakes: to(was.setupMakes) }));
    },
    [mine],
  );
  const setMade = useCallback(
    (to: SetupMake | ((was: SetupMake) => SetupMake), of: string | null = draft) => {
      const key = of ?? "";
      change((was) => ({
        ...was,
        [key]: typeof to === "function" ? to(was[key] ?? NO_MAKE) : to,
      }));
    },
    [change, draft],
  );
  const startedDraft = useCallback(
    (started: string) =>
      change(({ "": none = NO_MAKE, ...others }) => ({ ...others, [started]: none })),
    [change],
  );
  return {
    made: makes[draft ?? ""] ?? NO_MAKE,
    any: Object.values(makes).some((one) => one.making),
    setMade,
    startedDraft,
  };
}

/** How many hold a pool's setup open in this window ({@link usePoolSetupOpen}). */
let setupsOpen = 0;

/**
 * **Holds that a pool's setup is `open` in this window** (#9952), by the Pools page, whose list
 * holds it while a pool is shown, and by the guide itself. Once none is, what was to be said of the
 * setup replaced goes with it: a guide opened later was never on that setup.
 */
export function usePoolSetupOpen(open: boolean) {
  useEffect(() => {
    if (!open) return;
    setupsOpen += 1;
    return () => {
      setupsOpen -= 1;
      if (setupsOpen === 0 && setupStart.left) dismissSetupLeft();
    };
  }, [open]);
}

/** Dismisses what the tab says of the setup replaced; the setup it draws goes on. */
export function dismissSetupLeft() {
  setStart({ count: setupStart.count });
}

/** What this window's own Add says it replaced: nothing where its pool stays, since that pool's
 *  row in Pools offers its setup. */
function dropped(said: Said<PoolSetupAdded>): SetupLeft | undefined {
  // A test's catch-all answers nothing.
  const left = said.status === "ok" ? said.data?.left : undefined;
  return left && left.pool === null ? { ...left, elsewhere: false } : undefined;
}

/** A new start, for a test or story that asked one: a tab open draws from its first read. */
export function forgetPoolSetupStarts() {
  startedSetup();
}

export function usePoolSetupStart(): SetupStart {
  return useSyncExternalStore(
    (listener) => {
      startListeners.add(listener);
      return () => {
        startListeners.delete(listener);
      };
    },
    () => setupStart,
  );
}

/** **Add a pool**, in Pool setup: a new pool's setup, at its first step (#9925). A setup left
 *  unfinished is never resumed here: its pool stands in the list, and the guide says one that had
 *  made no pool was dropped (#9952). */
export async function startANewPoolSetup(): Promise<void> {
  startedSetup(dropped(await caught(commands.poolSetupAdd(null))));
}

/**
 * **A machine picked on Connect** (#6268): the Docker context it was read from, read again by
 * the core, or the route alone. Why not, if not.
 */
export async function pickPoolSetupMachine(prefill: PoolSetupPrefill): Promise<string | undefined> {
  const said = await caught(
    prefill.context !== null
      ? commands.poolSetupDockerContext(prefill.context)
      : commands.poolSetupMachine(prefill.route, null),
  );
  return said.status === "error" ? said.error : undefined;
}

/**
 * **Connect again** (#6268, ADR 0123 §7): a new pool's setup on the machine a pool's Docker
 * context names now, its Connect step filled in. The pool it came from stays as it is. Add keeps
 * the machine itself, so another window hears of the new setup only once it is whole (#9952).
 */
export async function startPoolSetupOn(prefill: PoolSetupPrefill): Promise<string | undefined> {
  const added = await caught(commands.poolSetupAdd(prefill));
  if (added.status === "error") return added.error;
  startedSetup(dropped(added));
  return added.data?.unpicked ?? undefined;
}

/** **Sets up a new pool** of `kind` in Settings › Pools (#10265), in project `plane`'s window, from
 *  its first step. A cluster's kind is kept once the new setup has started, so it opens on it. */
export async function setUpANewPool(plane: string, kind: PoolKind = "docker"): Promise<void> {
  await startANewPoolSetup();
  if (kind === "cluster") await caught(commands.poolSetupChooseCluster(null, null));
  pickPoolSetup();
  showSettingsLink({ group: POOLS }, plane);
}

/**
 * **Goes on with the setup of a new pool** (#10265), in project `plane`'s window: the one that runs
 * here, or the one kept, which waited for a cluster or an earlier launch left. One whose pool is
 * made already is over: that pool is in the list, and a new pool's setup starts instead.
 */
export async function goOnSettingUpAPool(plane: string): Promise<void> {
  // The page first: what is kept is read through Docker, which can take its time.
  showSettingsLink({ group: POOLS }, plane);
  if (!held.page.settingUp) {
    const kept = await caught(commands.poolSetup(plane));
    if (kept.status === "ok" && kept.data?.pool != null) return setUpANewPool(plane);
    startedSetup();
  }
  pickPoolSetup();
}

/** The runner image a new pool is offered, as purlis said it, or why it could not say. */
export type ReleaseImage = RunnerImageOffered | { state: "trouble"; trouble: string };

/**
 * **The runner image a new pool is offered** (the person's ruling of 2026-10-30): the Add a
 * pool dialog's default image, which a pool added with the Image box empty is made from. This
 * version's own; on a machine with an update waiting on its channel, the newer version's, said
 * so; none from a local build or a release that names none. Asked as the dialog opens; the core
 * keeps this version's image once read. `kind` is which of purlis's two images (#9610): the
 * dev-lane image, which builds code, is offered only where the release names one.
 */
export async function readReleaseImage(kind: PoolImageKind = "runner"): Promise<ReleaseImage> {
  const said = await caught(commands.runnerImageOfThisVersion(kind));
  if (said.status === "error") return { state: "trouble", trouble: said.error };
  const offered = said.data as RunnerImageOffered | null;
  // A core that answered nothing it knows (an older one, or none) names no image.
  return typeof offered === "object" && offered !== null && typeof offered.state === "string"
    ? offered
    : { state: "none_named" };
}

/** Adds `adding` on this machine: `undefined` once it is added, else why not. */
export async function addPool(adding: PoolAdding): Promise<string | undefined> {
  const said = await caught(commands.addDockerPool(adding));
  if (said.status === "error") return said.error;
  set((was) => ({ ...was, adding: false, added: adding.name, said: undefined }));
  // Its profiles are asked by what it ends with ({@link askProfiles}, #2049).
  await rereadPools();
  return undefined;
}

/** Where the runner of a chat being started has got to (#3709): nothing to say where it could not
 *  be read, since a start says what it says of any start. */
export async function readRunnerStage(
  plane: PlaneId,
  workspace: string | undefined,
  runsOn: RunsOnPick | null = null,
): Promise<RunnerStage | undefined> {
  const said = await caught(commands.runnerStage(plane, workspace ?? null, runsOn));
  return said.status === "ok" && said.data !== null ? said.data : undefined;
}

/** The contexts of the kubeconfig `kubeconfig` names (empty for kubectl's own default), or
 *  why they could not be read (#3292). */
export async function readClusterContexts(
  kubeconfig: string,
): Promise<ClusterContexts | { trouble: string }> {
  const said = await caught(commands.clusterContexts(kubeconfig.trim() === "" ? null : kubeconfig));
  if (said.status === "error") return { trouble: said.error };
  return typeof said.data === "object" && said.data !== null && Array.isArray(said.data.contexts)
    ? said.data
    : { trouble: "purlis did not say which contexts the kubeconfig has." };
}

/** The cluster operator key the cluster's Pool `pool` names, through `context`, for the person to
 *  check (#3292), or why it could not be read. */
export async function checkClusterPoolKey(
  kubeconfig: string,
  context: string,
  pool: string,
  pasted: string,
): Promise<ClusterPoolKey | { trouble: string }> {
  const said = await caught(
    commands.clusterPoolKey(
      kubeconfig.trim() === "" ? null : kubeconfig,
      context,
      pool,
      pasted.trim() === "" ? null : pasted,
    ),
  );
  if (said.status === "error") return { trouble: said.error };
  return typeof said.data === "object" && said.data !== null && "made_here" in said.data
    ? said.data
    : { trouble: "purlis did not say whether the key is the cluster's pool's." };
}

/** What a key check that showed no key says (#4495): a paste that isn't it, or none yet. */
export function keyNotConfirmed(checked: ClusterPoolKey, pool: string): string | undefined {
  if (checked.key !== null) return undefined;
  return checked.matches === false
    ? `The key you pasted isn't the one pool ${pool} names, so nothing was pinned. Stop here and check with your cluster's admin: you may be reaching another cluster.`
    : "Paste the key your cluster's admin gave you. purlis pins the pool's key only if it is the same.";
}

/** A refused ask as the window draws it: Tauri itself refuses a command in a bare sentence, whatever
 *  shape the command's own refusals are. */
export function refusedWith(error: LimitRefused | string): LimitRefused {
  return typeof error === "string" ? { words: error, limit: null } : error;
}

/** Adds the cluster pool `adding`, pinning the key the person checked: `undefined` once it is
 *  added, else why not (#3292). It ends with nothing to sign in: its runner keeps no profile of
 *  this machine's. */
export async function addClusterPool(adding: ClusterPoolAdding): Promise<LimitRefused | undefined> {
  const said = await commands
    .addClusterPool(adding)
    .catch((why: unknown) => ({ status: "error" as const, error: String(why) }));
  if (said.status === "error") return refusedWith(said.error);
  set((was) => ({ ...was, adding: false, said: undefined }));
  await rereadPools();
  return undefined;
}

/** **The host key the machine at `on` shows** (#10266), for the person to check there for a pool
 *  named `name`, or why it could not be read or the name not used. Nothing is kept. */
export async function readNativeHostKey(
  name: string,
  on: string,
): Promise<NativeHostKey | { trouble: string }> {
  const said = await caught(commands.nativeHostKey(name, on));
  return said.status === "error" ? { trouble: said.error } : said.data;
}

/** **Adds a machine that runs chats without Docker** (#10266), pinning the key the person checked:
 *  the pool once it is added, else why not. */
export async function addNativeHost(
  adding: NativeHostAdding,
): Promise<NativeHostRow | { trouble: string }> {
  const said = await caught(commands.addNativeHost(adding));
  if (said.status === "error") return { trouble: said.error };
  await rereadPools();
  return said.data;
}

/** **The forge tokens the machine of pool `pool` holds for project `plane`** (#10267), forge by
 *  forge, or why it could not be asked. */
export async function readHostForge(
  pool: string,
  plane: string,
): Promise<HostForgeRow[] | { trouble: string }> {
  const said = await caught(commands.nativeHostForge(pool, plane));
  return said.status === "error" ? { trouble: said.error } : said.data;
}

/** Gives the machine of pool `pool` the pasted `token` for project `plane`'s repos on `forge`, or
 *  says why not. The window's alone; the token is in no answer. */
export async function giveHostForgeToken(
  pool: string,
  plane: string,
  forge: Pick<HostForgeRow, "kind" | "host">,
  token: string,
): Promise<HostForgeGiven | { trouble: string }> {
  const said = await caught(
    commands.giveNativeHostForgeToken(pool, plane, forge.kind, forge.host, token),
  );
  return said.status === "error" ? { trouble: said.error } : said.data;
}

/** Has the machine of pool `pool` forget its token for project `plane` on `host`, or says why it
 *  may still hold it. The window's alone. */
export async function revokeHostForgeToken(
  pool: string,
  plane: string,
  host: string,
): Promise<HostForgeRow[] | { trouble: string }> {
  const said = await caught(commands.revokeNativeHostForgeToken(pool, plane, host));
  return said.status === "error" ? { trouble: said.error } : said.data;
}

/** Marks cluster pool `name` as the person's own, or takes the mark back (#4071): `undefined`
 *  once it is kept, else why not. The window's alone. */
export async function markPoolOwned(name: string, owned: boolean): Promise<string | undefined> {
  const said = await caught(commands.setClusterPoolOwned(name, owned));
  await rereadPools();
  return said.status === "error" ? said.error : undefined;
}

/** Has the cluster pool `name`'s runner try whether network policies are enforced, now. `undefined`
 *  once what it found is kept, else why it couldn't. The window's alone. */
export async function checkPoolNetwork(name: string): Promise<string | undefined> {
  const said = await caught(commands.checkClusterPoolNetwork(name));
  await rereadPools();
  return said.status === "error" ? said.error : undefined;
}

/** Says who can sign in to pool `name`'s other machine, as it is pinned (#6271): only the person,
 *  and people they trust with their logins (`owned`), or others might, for `pin`, the pin the row
 *  showed. `undefined` once it is kept, else why not. The window's alone. */
export async function markRemotePoolOwned(
  name: string,
  owned: boolean,
  pin: string,
): Promise<string | undefined> {
  const said = await caught(commands.setRemotePoolOwned(name, owned, pin));
  await rereadPools();
  return said.status === "error" ? said.error : undefined;
}

/** Has pool `name` warm when a project that uses it opens, or not (#7866): its forward opened
 *  and its engine checked ahead of the first chat. `undefined` once it is kept, else why not. The
 *  window's alone. */
export async function setPoolWarmsOnOpen(name: string, on: boolean): Promise<string | undefined> {
  const said = await caught(commands.setPoolWarmsOnOpen(name, on));
  await rereadPools();
  return said.status === "error" ? said.error : undefined;
}

/** Declares what an hour of pool `name`'s runner costs, or that nothing is declared (#10265).
 *  `undefined` once it is kept, else why not. The window's alone, as the two under it. */
export async function setPoolPrice(
  name: string,
  price: PoolPrice | null,
): Promise<string | undefined> {
  const said = await caught(commands.setPoolPrice(name, price));
  await rereadPools();
  return said.status === "error" ? said.error : undefined;
}

/** The last change of how a pool's browsers are watched: the core keeps both settings at once, so
 *  each change waits for the one before it and reads what that left. */
let framing: Promise<unknown> = Promise.resolve();

/** Sets one of how pool `name`'s browsers are watched over its link (#10265), its default at null.
 *  The other stays as it is. */
export function setPoolLinkFrames(
  name: string,
  change: { frames: number | null } | { width: number | null },
): Promise<string | undefined> {
  const mine = framing.then(async () => {
    // Read now, not from what the page holds: a read of it may have failed, or be on its way.
    const now = await caught(commands.dockerPools());
    if (now.status === "error") return now.error;
    const row = now.data.pools.find((pool) => pool.name === name);
    if (row === undefined) return `Pool ${name} is not on this machine any more.`;
    // A row says what is in force: a default there is no choice of the person's to keep.
    const own = (value: number | null | undefined, normal: number | null | undefined) =>
      value === undefined || value === normal ? null : value;
    const to = {
      frames: own(row.frames, now.data.frames),
      width: own(row.width, now.data.width),
      ...change,
    };
    const said = await caught(commands.setPoolLinkFrames(name, to.frames, to.width));
    await rereadPools();
    return said.status === "error" ? said.error : undefined;
  });
  framing = mine.catch(() => undefined);
  return mine;
}

/** How pool `name`'s other machine is reached now, or why that could not be read (#10265). */
export async function readPoolConnection(
  name: string,
): Promise<{ is: PoolConnection } | { trouble: string }> {
  const said = await caught(commands.poolConnection(name));
  if (said.status === "error") return { trouble: said.error };
  // A core that answered nothing (an older one, or none) is said as trouble, never drawn.
  const is = said.data as PoolConnection | null;
  return is === null ? { trouble: "purlis did not say how the pool is reached." } : { is };
}

/** Has pool `name` forget the Docker context its address was read from (#6268, #10265): the pool
 *  stays where it is reached. `undefined` once it is kept, else why not. */
export async function forgetPoolContext(name: string): Promise<string | undefined> {
  const said = await caught(commands.poolSetupKeepPoolAsItIs(name));
  return said.status === "error" ? said.error : undefined;
}

/** Meets the machine at `to` for pool `name`: what it shows, with nothing kept (#10265). */
export const meetPoolMachine = (plane: PlaneId, name: string, to: PoolConnection) =>
  caught(commands.poolConnectionMeet(plane, name, to));

/** Reaches pool `name` at `to` from now on, trusted as `fingerprint` (#10265): `undefined` once it
 *  is kept, else why not, with nothing changed. Then its runner is asked again whether it answers. */
export async function trustPoolMachine(
  plane: PlaneId,
  name: string,
  to: PoolConnection,
  fingerprint: string,
): Promise<string | undefined> {
  const said = await caught(commands.poolConnectionTrust(plane, name, to, fingerprint));
  const why = said.status === "error" ? said.error : (said.data ?? undefined);
  if (why !== undefined) return why;
  await rereadPools();
  void askLink(name);
  // A native host's version is not offered here yet (#10266).
  if (kindOfPool(held, name) === "docker") void askVersion(name);
  return undefined;
}

/** Starts moving pool `name` to purlis's image of `kind` (#9610): a runner of it is made beside the
 *  old one, which keeps its chats until they end, then drains. `undefined` once it has begun, else
 *  why not: the pool's row says where it has got to and how it ends ({@link useRunnerChange},
 *  #10241). The window's alone. */
export async function setPoolImageKind(
  name: string,
  kind: PoolImageKind,
): Promise<string | undefined> {
  const said = await caught(commands.setDockerPoolImageKind(name, kind));
  await rereadPools();
  return said.status === "error" ? said.error : undefined;
}

/** Whose sign-in is asked about: a cluster pool's, by its name, else a kubeconfig's context. */
export type SignInOf = { pool: string | null; kubeconfig: string | null; context: string };

/** The context `context` of the kubeconfig typed, empty for kubectl's own. */
export const signInOf = (kubeconfig: string, context: string): SignInOf => ({
  pool: null,
  kubeconfig: kubeconfig.trim() === "" ? null : kubeconfig.trim(),
  context,
});

/** The program `of` signs in with, where the person hasn't said yes to it, or why the kubeconfig
 *  could not be read. Nothing runs on the cluster. */
export async function askedSignIn(
  of: SignInOf,
): Promise<{ asks: SignInProgram | undefined } | { trouble: string }> {
  const said = await caught(commands.signInProgram(of.pool, of.kubeconfig, of.context));
  if (said.status === "error") return { trouble: said.error };
  return { asks: said.data?.asks ?? undefined };
}

/** Gives cluster pool `name` a changed kubeconfig, or another context of it (#10265): kept only
 *  where it reaches the same cluster under the same operator key. The window's alone. */
export async function setClusterPoolContext(
  name: string,
  kubeconfig: string,
  context: string,
): Promise<string | undefined> {
  const file = kubeconfig === "" ? null : kubeconfig;
  const said = await caught(commands.setClusterPoolContext(name, file, context));
  if (said.status === "error") return said.error;
  await rereadPools();
  void askLink(name);
  return undefined;
}

/** Starts moving pool `name` to a team's own image, by its digest (#10265), as
 *  {@link setPoolImageKind} moves it to one of purlis's. The window's alone. */
export async function setPoolOwnImage(name: string, image: string): Promise<string | undefined> {
  const said = await caught(commands.setDockerPoolOwnImage(name, image));
  await rereadPools();
  return said.status === "error" ? said.error : undefined;
}

/** purlis's own runner image, without its digest. */
const PURLIS_IMAGE = "ghcr.io/purlis/purlis-runner";

/** The team's own image `pool` runs, by its digest, or nothing where it runs one of purlis's. */
export const teamImage = ({ image }: PoolRow): string | undefined =>
  image.startsWith(`${PURLIS_IMAGE}@`) || image.startsWith(`${PURLIS_IMAGE}:`) ? undefined : image;

/** Whether `change`, of a pool's runner, still runs. */
export const underWay = (change: PoolChange | undefined): boolean =>
  change?.at.state === "pulling" || change?.at.state === "making";

/** How long after a pool's row is read it is read again while its runner is being changed. */
export const READ_A_CHANGE_AGAIN_MS = 2000;

/**
 * **The change of `pool`'s runner, watched to its end** (#10241): it runs in the core, minutes
 * where an image is pulled onto another machine, so the pools are read again until it is over.
 * Then the runner now in force is asked what it was asked before: its link, its version, its
 * profiles and its limits. What it answers is the change its row says, one put away left out.
 */
export function useRunnerChange(pool: PoolRow, plane?: string): PoolChange | undefined {
  const change = pool.changing ?? undefined;
  const { name } = pool;
  const runs = underWay(change);
  useEffect(() => {
    if (!runs) return;
    let over = false;
    let timer: ReturnType<typeof setTimeout>;
    // The next read waits for the last one's answer, so a slow one is never dropped for a newer.
    const again = () => {
      timer = setTimeout(() => {
        void rereadPools().finally(() => {
          if (!over) again();
        });
      }, READ_A_CHANGE_AGAIN_MS);
    };
    again();
    return () => {
      over = true;
      clearTimeout(timer);
    };
  }, [runs]);
  const now = runs ? "runs" : change?.id;
  const before = useRef(now);
  useEffect(() => {
    if (before.current === now) return;
    before.current = now;
    if (now !== "runs") void readAfterANewRunner(name, plane);
  }, [now, name, plane]);
  return changeShown(pool, usePools().putAway);
}

/** The change of `pool`'s runner as it is said: one whose end the person put away is not. */
export function changeShown(pool: PoolRow, putAway: Held["putAway"]): PoolChange | undefined {
  const change = pool.changing ?? undefined;
  return putAway[pool.name] === change?.id ? undefined : change;
}

/** Puts away how change `id` of pool `name`'s runner ended. */
export function putAwayChange(name: string, id: number) {
  set((was) => ({ ...was, putAway: { ...was.putAway, [name]: id } }));
}

/** What a pool's runner keeps of this machine's profiles, as last asked: the ones chosen for
 *  it and the others Add a profile… offers (#4047), that they are being asked, or why not. */
export type PoolProfiles = PoolProfilesAnswered | "asking" | { trouble: string };

/** The pools whose profiles are being asked again quietly. */
const askingQuietly = new Set<string>();

/** How long a pool's profiles are shown before they are asked again while its runner fetches
 *  a profile's harness (#4008). */
export const ASK_AGAIN_WHILE_FETCHING_MS = 3000;

/** Asks pool `name`'s runner to keep the profiles chosen for it, and where each stands there
 *  (#2049, #4047): a pool that names none keeps the default of the open project `plane`. Asked
 *  `quietly`, the rows shown stay until the answer comes (#4008). */
export async function askProfiles(name: string, plane?: string, { quietly = false } = {}) {
  // One quiet ask of a pool at a time, however many places show its profiles.
  if (quietly && askingQuietly.has(name)) return;
  if (quietly) askingQuietly.add(name);
  else set((was) => ({ ...was, profiles: { ...was.profiles, [name]: "asking" } }));
  const asked = caught(commands.poolProfiles(name, { plane: plane ?? null }));
  const said = await asked.finally(() => {
    if (quietly) askingQuietly.delete(name);
  });
  const rows: Exclude<PoolProfiles, "asking"> =
    said.status === "error"
      ? { trouble: said.error }
      : typeof said.data === "object" && said.data !== null && Array.isArray(said.data.kept)
        ? said.data
        : { trouble: "purlis did not say which profiles the runner keeps." };
  set((was) => ({
    ...was,
    profiles: { ...was.profiles, [name]: rows },
    answered: { ...was.answered, [name]: rows },
  }));
}

/**
 * **Removes the held runner `runner`**, and what its chats left with it, once the person discarded
 * them. Why not, in the core's words.
 */
export async function removeHeldRunner(runner: string): Promise<string | undefined> {
  const said = await caught(commands.dockerPoolRemoveHeldRunner(runner));
  return said.status === "error" ? said.error : undefined;
}

/**
 * **Lets the older runner `runner` go with the work it holds that no fetch brings** (ruled
 * 2026-11-07), as the person pressed Let it go in Devices: only that runner goes, and its pool
 * stays. `shown` is what the ask named: a runner that holds more now stays. Why not, in the
 * core's words.
 */
export async function letRunnerGo(
  runner: string,
  shown: readonly string[],
): Promise<string | undefined> {
  const said = await caught(commands.dockerPoolLetRunnerGo(runner, [...shown]));
  return said.status === "error" ? said.error : undefined;
}

/**
 * **Removes one of pool `pool`'s older runners by hand** (#10184), as the person answered its ask,
 * which named the work in `left` as lost and, of one that does not run, that it goes unchecked.
 * `discarding` is their second answer, that its chats' conversations go too: without it, one that
 * holds any is not removed, and the answer says so. What the pool's older runners are now is read
 * again either way. Why not, in the core's words.
 */
export async function removeOlderRunner(
  pool: string,
  { runner, standing, left }: PoolOlder,
  discarding: boolean,
): Promise<OlderRemoval | { why: string }> {
  const unchecked = standing.state !== "draining";
  const said = await caught(
    commands.dockerPoolRemoveOlderRunner(runner, [...left], unchecked, discarding),
  );
  await askVersion(pool);
  if (said.status === "error") return { why: said.error };
  const came = said.data;
  if (came.state === "removed" && came.left !== null)
    set((was) => ({ ...was, said: came.left ?? undefined }));
  return came;
}

/**
 * **Brings back the held runner `runner`'s conversations to its pool's runner** (#4633), and then
 * removes it, once none is left behind. Why not, or what is left, in the core's words.
 */
export async function bringBackHeldRunner(runner: string): Promise<string | undefined> {
  const said = await caught(commands.dockerPoolBringBackHeldRunner(runner));
  return said.status === "error" ? said.error : undefined;
}

/**
 * **Replaces pool `name`'s runner** (#4286): new chats start on the new one, and chats running now
 * carry on on the old one until they end. Why not, in the core's words.
 */
export async function replaceRunner(name: string, plane?: string): Promise<string | undefined> {
  const said = await caught(commands.dockerPoolReplaceRunner(name));
  if (said.status === "error") return said.error;
  await readAfterANewRunner(name, plane);
  return undefined;
}

/**
 * **Moves pool `name` to a new runner on the current image** (#5175): as {@link replaceRunner},
 * for a runner whose older purlis holds what a profile can send. Why not, in the core's words.
 */
export async function moveRunnerToThisVersion(
  name: string,
  plane?: string,
): Promise<string | undefined> {
  const said = await caught(commands.poolSetupMoveRunner(name));
  if (said.status === "error") return said.error;
  await readAfterANewRunner(name, plane);
  return undefined;
}

/** What a pool's new runner changes, read again. */
async function readAfterANewRunner(name: string, plane?: string) {
  await Promise.all([
    askLimits(name),
    askLink(name),
    askVersion(name),
    askProfiles(name, plane),
    rereadPools(),
  ]);
}

/** The newest read of each pool's limits out: an answer to an older one is dropped. */
const readingLimits = new Map<string, number>();

/**
 * Reads pool `name`'s limits (#4285). What is shown stays until the answer comes, and stays if the
 * read fails, so a box being typed in isn't lost: the trouble is said only with nothing to show.
 */
export async function askLimits(name: string) {
  const mine = (readingLimits.get(name) ?? 0) + 1;
  readingLimits.set(name, mine);
  const said = await caught(commands.poolLimits(name));
  if (readingLimits.get(name) !== mine) return;
  const limits =
    said.status === "error"
      ? { trouble: said.error }
      : typeof said.data === "object" && said.data !== null && Array.isArray(said.data.groups)
        ? said.data
        : { trouble: "purlis did not say what this pool's limits are." };
  set((was) => {
    const shown = was.limits[name];
    if ("trouble" in limits && shown !== undefined && "groups" in shown) return was;
    return { ...was, limits: { ...was.limits, [name]: limits } };
  });
}

/** **The value in the words `typed` for limit `key`**, or why they aren't one: the core's check. */
export function checkLimit(pool: string, key: string, typed: string) {
  return caught(commands.poolLimitCheck(pool, key, typed));
}

/** Limit `key` of pool `name` as it was just saved, in what is shown of the pool's limits. */
function limitSaved(name: string, key: string, value: number | null) {
  readingLimits.set(name, (readingLimits.get(name) ?? 0) + 1);
  const saved = (one: PoolLimitRow) => (one.key === key ? { ...one, set: value } : one);
  set((was) => {
    const shown = was.limits[name];
    if (shown === undefined || !("groups" in shown)) return was;
    const limits = {
      ...shown,
      groups: shown.groups.map((group) => ({ ...group, limits: group.limits.map(saved) })),
      advanced: shown.advanced.map(saved),
    };
    return { ...was, limits: { ...was.limits, [name]: limits } };
  });
}

/**
 * **Saves `values` to pool `name`'s limits**, a `null` returning that one to purlis's default
 * (#4285), then reads them again, so an open page shows them. Why not, in the core's words: those
 * before it stay saved.
 *
 * **A row shows what was saved as soon as it is** (#4390): the read after it can fail or be
 * overtaken, and a read still out from before the save is dropped, so neither shows the older value.
 */
export async function saveLimits(
  name: string,
  values: ReadonlyArray<readonly [string, number | null]>,
): Promise<string | undefined> {
  let refused: string | undefined;
  for (const [key, value] of values) {
    const saved = await caught(commands.poolLimitSet(name, key, value));
    if (saved.status === "error") {
      refused = saved.error;
      break;
    }
    limitSaved(name, key, value);
  }
  await askLimits(name);
  return refused;
}

/**
 * **Writes the file of every pool's code settings anew, where it cannot be read** (#9343), then
 * reads pool `name`'s limits again, whose Code group says what became of it. Why not, in the
 * core's words.
 */
export async function resetPoolCode(name: string): Promise<string | undefined> {
  const said = await caught(commands.poolCodeReset());
  await askLimits(name);
  return said.status === "error" ? said.error : undefined;
}

/**
 * **Sets pool `name`'s code setting `key` to `typed`, or, `null`, returns it to its default**
 * (#9346), then reads the pool's limits again, whose Code group shows it. Why not, in the core's
 * words.
 */
export async function setPoolCode(
  name: string,
  key: string,
  typed: string | null,
): Promise<string | undefined> {
  const said = await caught(commands.poolCodeSet(name, key, typed));
  await askLimits(name);
  return said.status === "error" ? said.error : undefined;
}

/** Names as a sentence lists them: "a", "a and b", "a, b and c". */
export function namesSaid(names: readonly string[]): string {
  return names.length < 2
    ? (names[0] ?? "")
    : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/**
 * **The profiles signed in on a pool's runner, as last asked** (#10174): the ones a new runner of
 * the pool asks to sign in again. None where the runner has not said.
 */
export function signedInThere(profiles: PoolProfiles | undefined): string[] {
  if (profiles === undefined || profiles === "asking" || "trouble" in profiles) return [];
  return profiles.kept.filter((row) => row.standing === "signed-in").map((row) => row.name);
}

/** Pool `name`'s profiles as last asked, outside React (#4048). */
export function profilesHeld(name: string): PoolProfiles | undefined {
  return held.profiles[name];
}

/** **Adds this machine's profile `profile` to pool `name`** (#4047, Add a profile…), then asks
 *  the pool's profiles again, so its runner keeps it. Why not, in the core's words. */
export async function addProfileToPool(
  name: string,
  profile: string,
  plane?: string,
): Promise<string | undefined> {
  const said = await caught(commands.poolProfileAdd(name, profile, { plane: plane ?? null }));
  await askProfiles(name, plane);
  return said.status === "error" ? said.error : undefined;
}

/** **Takes profile `profile` off pool `name`** (#4047): its runner forgets it, sign-in included,
 *  then the pool's profiles are asked again. What the core said of it, or why not. */
export async function removeProfileFromPool(
  name: string,
  profile: string,
  plane?: string,
): Promise<string | undefined> {
  const said = await caught(commands.poolProfileRemove(name, profile, { plane: plane ?? null }));
  await askProfiles(name, plane);
  return said.status === "error" ? said.error : (said.data ?? undefined);
}

/** **Signs profile `profile` out on pool `name`'s runner and its draining runners** (#4043,
 *  #4121): the harness's own sign-out, run there, then the pool's profiles are asked again. Why it
 *  did not, in the core's words, or what it did on the draining runners. */
export async function signProfileOutOfPool(
  name: string,
  profile: string,
  plane?: string,
): Promise<{ failed: string } | { draining: string | undefined }> {
  const said = await caught(commands.poolSignOut(name, profile));
  await askProfiles(name, plane);
  return said.status === "error" ? { failed: said.error } : { draining: said.data ?? undefined };
}

/** Closes what adding a pool ended with: its profiles to sign in there. */
export function doneWithTheAddedPool() {
  set((was) => ({ ...was, added: undefined }));
}

/** Asks pool `name`'s runner whether it answers with the key pinned for it. */
export async function askLink(name: string) {
  set((was) => ({ ...was, links: { ...was.links, [name]: "asking" } }));
  const said = await caught(commands.dockerPoolLink(name));
  const link: PoolLink =
    said.status === "error"
      ? { state: "down", why: said.error }
      : typeof said.data === "object" && said.data !== null
        ? said.data
        : { state: "down", why: "purlis did not say whether the runner answered." };
  set((was) => ({ ...was, links: { ...was.links, [name]: link } }));
}

/** Asks pool `name`'s runner which version it runs (#2749). A runner that does not say is drawn
 *  as before: its link already says why it does not answer. */
export async function askVersion(name: string) {
  const said = await caught(commands.dockerPoolVersion(name));
  if (said.status === "error" || typeof said.data !== "object" || said.data === null) return;
  const version = said.data;
  set((was) => ({ ...was, versions: { ...was.versions, [name]: version } }));
}

/** What a pool's Remove came to (#6270): `removed`, with what could not be removed in `left`
 *  where something stays; or `refused`, with nothing removed and why in `why`, and `host` where
 *  that is because its machine doesn't answer, so the row offers Forget it here. Both in purlis's
 *  or Docker's words already shown safely. */
export type RemoveCame =
  | { removed: true; left?: string }
  | { removed: false; why: string; host?: string; answers?: boolean };

/** What the core answered a Remove with, as {@link RemoveCame} says it. */
function removeCameOf(said: Said<PoolRemoval>): RemoveCame {
  if (said.status === "error") return { removed: false, why: said.error };
  const data = said.data;
  if (data.state === "unreachable" || data.state === "refused")
    return { removed: false, why: data.why, host: data.host, answers: data.state === "refused" };
  return data.left === null ? { removed: true } : { removed: true, left: data.left };
}

/** `name`'s entries gone from what is held of each pool, by name. */
function without<T>(of: Readonly<Record<string, T>>, name: string): Record<string, T> {
  const left = { ...of };
  Reflect.deleteProperty(left, name);
  return left;
}

/** Removes pool `name`, its runner, its container and its home; answers whether it was removed,
 *  with what could not be, or why nothing was, in purlis's or Docker's words already shown safely. `elsewhere`
 *  is what the person was told: that its runner is on an engine Docker no longer reaches, so nothing
 *  there goes. Where that no longer holds, or the other way round, nothing is done (#4325).
 *  `discarding` names the held runners the person agreed to discard with it (#4860): a runner held
 *  now that it does not name removes nothing. A pool whose machine doesn't answer is kept, and its
 *  row offers Forget it here ({@link forgetPool}). What it came to is said in Settings › Pools,
 *  except where the caller says it itself (`saidByCaller`, as Devices does, #3856): what
 *  Settings › Pools says then stays as it was. */
export async function removePool(
  name: string,
  elsewhere = false,
  discarding: readonly string[] = [],
  { saidByCaller = false }: { saidByCaller?: boolean } = {},
): Promise<RemoveCame> {
  if (held.removing !== undefined)
    return {
      removed: false,
      why: `purlis is removing pool ${held.removing}: remove ${name} once it is gone.`,
    };
  // A machine that answered and refused was offered Remove beside Forget it here (#7187): asked
  // again, Remove goes on to clean it, as it did before (#7122, #7139).
  const despiteItsCheck = held.unreachable[name]?.answers === true;
  set((was) => ({
    ...was,
    removing: name,
    said: saidByCaller ? was.said : undefined,
    unreachable: without(was.unreachable, name),
  }));
  const came = removeCameOf(
    await caught(commands.removeDockerPool(name, elsewhere, [...discarding], despiteItsCheck)),
  );
  const host = !came.removed ? came.host : undefined;
  if (!came.removed && host !== undefined) {
    // Nothing was removed: the row keeps what it knows, and says why with Forget it here.
    set((was) => ({
      ...was,
      removing: undefined,
      unreachable: {
        ...was.unreachable,
        [name]: { why: came.why, host, answers: came.answers === true },
      },
    }));
    return came;
  }
  gone(name, saidByCaller ? held.said : came.removed ? came.left : came.why);
  await rereadPools();
  return came;
}

/** **Forgets pool `name` on this machine without contacting its machine**: its row's Forget it
 *  here, offered once Remove found that machine doesn't answer. What stays there, and how to
 *  remove it, is said as a removal's left is. */
export async function forgetPool(name: string): Promise<void> {
  if (held.removing !== undefined) return;
  set((was) => ({ ...was, removing: name, said: undefined }));
  const said = await caught(commands.forgetDockerPool(name));
  if (said.status === "error") {
    set((was) => ({ ...was, removing: undefined, said: said.error }));
    return;
  }
  gone(name, said.data ?? undefined);
  await rereadPools();
}

/** Puts away the Notice that pool `name`'s machine doesn't answer: the pool stays. */
export function dismissUnreachable(name: string) {
  set((was) => ({ ...was, unreachable: without(was.unreachable, name) }));
}

/** What the window holds of pool `name` goes, as a removal or forgetting leaves it; `said`, what
 *  it left or why it was refused, is said under the list. */
function gone(name: string, said: string | undefined) {
  set((was) => ({
    ...was,
    removing: undefined,
    links: without(was.links, name),
    versions: without(was.versions, name),
    profiles: without(was.profiles, name),
    answered: without(was.answered, name),
    kept: without(was.kept, name),
    limits: without(was.limits, name),
    unreachable: without(was.unreachable, name),
    said,
  }));
}

/** **What names a pool** (#4678): the projects and workspaces its removal sets back to this
 *  machine, while purlis reads them, or why it could not. */
export type NamedBy =
  | { state: "reading" }
  | { state: "read"; named: readonly PoolNamedBy[] }
  | { state: "trouble"; why: string };

/** Reads what names pool `name`, once for each name asked about. */
export function useNamedBy(name: string): NamedBy {
  const [read, setRead] = useState<{ name: string; said: NamedBy }>();
  useEffect(() => {
    let gone = false;
    void caught(commands.poolNamedBy(name)).then((said) => {
      if (gone) return;
      setRead({
        name,
        said:
          said.status === "error"
            ? { state: "trouble", why: said.error }
            : Array.isArray(said.data)
              ? { state: "read", named: said.data }
              : { state: "trouble", why: "purlis did not say what names it." },
      });
    });
    return () => {
      gone = true;
    };
  }, [name]);
  return read?.name === name ? read.said : { state: "reading" };
}

/** **A pool's held runners** (#4860): the older runners kept with their chats' conversations,
 *  which removing the pool discards, while purlis reads them, or why it could not. */
export type HeldRunners =
  | { state: "reading" }
  | { state: "read"; held: readonly string[] }
  | { state: "trouble"; why: string };

/** Reads pool `name`'s held runners, once for each name asked about, but where it `holdsNone`,
 *  as a cluster pool does. */
export function useHeldRunners(name: string, holdsNone: boolean): HeldRunners {
  const [read, setRead] = useState<{ name: string; said: HeldRunners }>();
  useEffect(() => {
    if (holdsNone) return;
    let gone = false;
    void caught(commands.poolHeldRunners(name)).then((said) => {
      if (gone) return;
      setRead({
        name,
        said:
          said.status === "error"
            ? { state: "trouble", why: said.error }
            : Array.isArray(said.data)
              ? { state: "read", held: said.data }
              : { state: "trouble", why: "purlis did not say which runners it holds." },
      });
    });
    return () => {
      gone = true;
    };
  }, [name, holdsNone]);
  if (holdsNone) return { state: "read", held: [] };
  return read?.name === name ? read.said : { state: "reading" };
}

/** **The Docker pools whose runner was removed outside purlis** (#4149): what a refused start's
 *  Notice offers to make again. None where purlis could not ask. */
export async function readRemovedPools(): Promise<readonly PoolRemoved[]> {
  const said = await caught(commands.dockerPoolsRemoved());
  return said.status === "ok" && Array.isArray(said.data) ? said.data : [];
}

/** What a Notice says of a runner removed outside purlis (#4149), by whether its home is still
 *  there. */
export function removedSaid(name: string, homeKept: boolean): string {
  return homeKept
    ? `Pool ${name}'s runner was removed outside purlis: Docker has no container of its id, so purlis no longer links to it. If Docker now points at another engine, point it back instead. Its home is still there: Make the runner again makes a runner from the pool's image and limits, with the sign-ins kept there.`
    : `Pool ${name}'s runner was removed outside purlis: Docker has no container of its id, so purlis no longer links to it. If Docker now points at another engine, point it back instead. Its home went too, and with it the sign-ins kept there: Make the runner again makes a runner from the pool's image and limits, whose profiles you sign in again.`;
}

/** What a row says of a runner made on another engine than Docker reaches now (#4166). */
export function anotherEngineSaid(name: string): string {
  return `Docker points at another engine than the one pool ${name}'s runner was made on. Point Docker back at that engine and its chats come back. If that engine is gone for good, remove the pool and add it again; anything still on that engine stays there.`;
}

/** What a Notice says where a pool on another machine is reached at an engine its runner is not on:
 *  its address was changed (#10265), or the engine there was made anew and trusted (#6270). */
export function movedEngineSaid(name: string, host: string): string {
  return `Pool ${name} has no runner on the Docker engine at ${host}: its runner was made on another one. Make the runner again makes one there from the pool's image and limits, whose profiles you sign in again. The old runner stays where it is, and purlis stops reaching its chats. To keep them, put the old address back under Connection first.`;
}

/**
 * What a row says once its runner was made again, by whether its sign-ins were carried and what
 * became of the old runner's home (#4859).
 */
export function madeAgainSaid(
  name: string,
  signInsKept: boolean,
  oldHome: OldHome = "removed",
): string {
  const made = signInsKept
    ? `Pool ${name}'s runner was made again, with its sign-ins.`
    : `Pool ${name}'s runner was made again: sign its profiles in again there.`;
  switch (oldHome) {
    case "held":
      return `${made} The old runner's home still holds its chats' conversations, so purlis kept it. Bring them back to the new runner or discard them in Devices.`;
    case "unread":
      return `${made} purlis could not read the old runner's home, so it kept it in case it holds conversations. Bring back or discard what it holds in Devices.`;
    case "removed":
      return made;
    case "elsewhere":
      return `${made} The old runner stays on the engine you trusted before, with its home: purlis remembers it, and \`purlis pool left-behind\` lists it.`;
  }
}

/**
 * **Make the runner again** (#4149): pool `name`'s runner, removed outside purlis, made again
 * from the pool's own image and limits, with the sign-ins of its home where that is still there,
 * and paired. Then
 * its link and version are asked again and it keeps the pool's profiles again, as after Add a
 * pool, for the open project `plane`. `undefined` once it is made, else why not.
 */
export async function makeRunnerAgain(name: string, plane?: string): Promise<string | undefined> {
  if (held.remaking !== undefined)
    return `purlis is making pool ${held.remaking}'s runner again: try ${name} once it is done.`;
  set((was) => ({ ...was, remaking: name }));
  const said = await caught(commands.dockerPoolMakeAgain(name));
  const why = said.status === "error" ? said.error : undefined;
  set((was) => {
    const remade = { ...was.remade };
    if (said.status === "ok")
      remade[name] = madeAgainSaid(name, said.data.sign_ins_kept, said.data.old_home);
    else Reflect.deleteProperty(remade, name);
    return { ...was, remaking: undefined, remade };
  });
  if (why !== undefined) return why;
  await Promise.all([askLink(name), askVersion(name), askProfiles(name, plane)]);
  return undefined;
}

/**
 * **When a pool's sign-ins move to its new runner, and why not sooner** (#10410, #10425), said before
 * each press that makes one: Change runner, Update runner and Replace runner. `signedIn` names the
 * profiles signed in there now.
 */
export const signInsMoveSaid = (signedIn: readonly string[]): string =>
  `Sign-ins${signedIn.length === 0 ? "" : ` (${namesSaid(signedIn)})`} move once nothing on the old runner is left to finish or bring back. Until then, new chats ask you to sign in, because only one runner holds a sign-in at a time. If a chat ran without the sandbox, sign-ins don't move, and you sign in again.`;
