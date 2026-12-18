// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { AskPlace, AskPlaces, AskRunsOn, PoolInPicker } from "./bindings";

/** Which of the three places "Where it works" is on. */
export type Where = "here" | "branch" | "workspace";

/** What the person has picked in the dialog, before it is read against what the core said. */
export type AskPicks = {
  where: Where;
  /** The repo its branch is cut from, of the asking chat's workspace; "" until one is picked. */
  repo: string;
  /** The other workspace; "" until one is picked. */
  workspace: string;
  /** Whether it gets a branch of its own in that workspace. */
  branchThere: boolean;
  /** The repo that branch is cut from; "" until one is picked. */
  repoThere: string;
};

/** Whether the person says which repo: a place with two or more to cut a branch from. */
export const asksRepo = (place: AskPlace | undefined): boolean =>
  place !== undefined && place.branch.refused === null && place.branch.repos.length > 1;

/** `picked` where `place` still offers it: the places are read again after a refusal. */
export const repoOffered = (place: AskPlace | undefined, picked: string): string =>
  place?.branch.repos.includes(picked) === true ? picked : "";

/** The other workspace picked, as the core said it. */
export const placePicked = (places: AskPlaces, workspace: string): AskPlace | undefined =>
  places.workspaces.find((one) => one.workspace === workspace);

/**
 * **The word the core reads for where a chat works** (`ask_persona_chat`'s `place`, #1453):
 * `here`, `worktree[:<repo>]` or `workspace:<name>[:worktree[:<repo>]]`, the words a chat's own
 * dispatch has. The dialog names no folder and no branch.
 *
 * **A word is always sent** (#9733): left out, the persona's own default would decide, and a
 * person who picked this chat's folder would get a branch nobody merges. Until each choice that
 * opened is made there is no word, and `missing` says which one is.
 *
 * **A branch's word names its repo**, the only one too, as the dialog's own help does: where
 * another clone has taken its place since, the core refuses it rather than cut from that one.
 */
export function placeOf(
  places: AskPlaces,
  picks: AskPicks,
): { word: string } | { missing: string } {
  const NO_REPO = { missing: "Choose a repo." };
  const branchOf = (place: AskPlace, picked: string) => {
    if (asksRepo(place)) return picked === "" ? undefined : `worktree:${picked}`;
    const only = place.branch.stands_in ?? place.branch.repos[0];
    return only === undefined ? "worktree" : `worktree:${only}`;
  };
  if (picks.where === "here") return { word: "here" };
  if (picks.where === "branch") {
    const word = branchOf(places.here, picks.repo);
    return word === undefined ? NO_REPO : { word };
  }
  const there = placePicked(places, picks.workspace);
  if (there === undefined) return { missing: "Choose a workspace." };
  const at = `workspace:${picks.workspace}`;
  if (!picks.branchThere || there.branch.refused !== null) return { word: at };
  const word = branchOf(there, picks.repoThere);
  return word === undefined ? NO_REPO : { word: `${at}:${word}` };
}

/** The Runs on select's values: as the workspace has it, this machine, or `pool:<name>`. */
export const AS_SET = "";
export const THIS_MACHINE = "this-machine";
const POOL = "pool:";
export const onPool = (pool: string) => `${POOL}${pool}`;
const poolIn = (value: string) => (value.startsWith(POOL) ? value.slice(POOL.length) : undefined);

/** This machine is a choice of its own where the default is a pool, or can't start a task. */
const offersThisMachine = (place: AskPlace) => place.pool !== null || place.pool_refused !== null;

/**
 * **What a pick in Runs on comes to at `place`** (#9727): the select's value there, and the pool
 * it runs on, or none for this machine. A pick that says what the place's default says already,
 * or that the place can't take, is the default, so the select never holds an option it does not
 * offer.
 */
export function runsAt(place: AskPlace, picked: string): { value: string; pool?: string } {
  const asSet = { value: AS_SET, pool: place.pool ?? undefined };
  const pool = poolIn(picked);
  if (pool !== undefined)
    return place.no_pool !== null || pool === place.pool ? asSet : { value: picked, pool };
  return picked === THIS_MACHINE && offersThisMachine(place) ? { value: THIS_MACHINE } : asSet;
}

/** What `ask_persona_chat` is sent for a value of the select: the pick, none being as the
 *  workspace has it, and what the dialog said that comes to, which the core holds it to. */
export function runsOnOf(place: AskPlace, value: string): AskRunsOn {
  return {
    picked: value === AS_SET ? null : { pool: poolIn(value) ?? null },
    shown: place.pool,
  };
}

/** The options of Runs on at `place`. The first always says what the default comes to. */
export function runsOnOptions(place: AskPlace, pools: readonly PoolInPicker[]) {
  // Refused with no pool named, the setting could not be read: what it is is not known.
  const asSet =
    place.pool !== null
      ? `pool ${place.pool}`
      : place.pool_refused !== null
        ? "not known"
        : "this machine";
  return [
    {
      value: AS_SET,
      label: place.workspace === null ? "This machine" : `Workspace default (${asSet})`,
    },
    ...(offersThisMachine(place)
      ? [{ value: THIS_MACHINE, label: "This machine, whatever the workspace says" }]
      : []),
    ...pools
      .filter((one) => one.pool !== place.pool)
      .map((one) => {
        const why = place.no_pool ?? (one.offered ? undefined : (one.said ?? undefined));
        return {
          value: onPool(one.pool),
          label: `Pool ${one.pool}`,
          disabled: place.no_pool !== null || !one.offered,
          title: why,
        };
      }),
  ];
}

/** The line under Runs on: what the choice means, and what still asks. */
export function runsOnSaid(
  place: AskPlace,
  { value, pool }: { value: string; pool?: string },
  pools: readonly PoolInPicker[],
): string {
  const STILL_ASK = "Its tools and logins there still ask.";
  if (place.no_pool !== null) return place.no_pool;
  if (value === THIS_MACHINE) return "This machine for this task only. No setting changes.";
  if (value === AS_SET && place.pool_refused !== null) return place.pool_refused;
  if (pool === undefined) return "The pools you have set up on this machine are offered.";
  const unfinished = pools.find((one) => one.pool === pool)?.said ?? undefined;
  return [
    value === AS_SET
      ? `The workspace's default is pool ${pool}.`
      : "You chose where it runs, so purlis doesn't ask about that.",
    STILL_ASK,
    unfinished,
  ]
    .filter((one) => one !== undefined)
    .join(" ");
}
