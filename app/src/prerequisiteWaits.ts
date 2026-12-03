// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useMemo, useSyncExternalStore } from "react";
import { commands, PREREQUISITES_CHANGED, type PlaneId, type Prerequisites } from "./bindings";
import { listen, untilStopped } from "./here";
import { projectName } from "./projectName";

/**
 * **What each project's open prerequisites wait on, in the core's words** (#7720; ADR 0130 §3,
 * §8): what the dot on a project's tab says. The rail asks each of its projects' lists once and
 * then hears the core's `prerequisites-changed` event, as the project's own alert does
 * (`PrerequisiteDialog.tsx`), whether or not that project's view draws its Notices. Only an entry
 * still `open` is said: one answered this run (`deferred`) shows no dot.
 */
const held = new Map<PlaneId, string>();
/** How many lists the event told of each project: an ask's answer older than one is dropped. */
const heard = new Map<PlaneId, number>();
let snapshot: ReadonlyMap<PlaneId, string> = new Map();
const listeners = new Set<() => void>();

/**
 * **The core's words for one open entry** (`purlis_core::prerequisites::waiting_for`), joined as
 * it joins them: "two's policy needs your answer in the purlis window on this machine".
 */
export function waitsSaid(list: Prerequisites): string | undefined {
  const name = projectName(list.plane);
  const said = list.list
    .filter((one) => one.state === "open")
    .map(() => `${name}'s policy needs your answer in the purlis window on this machine`);
  return said.length === 0 ? undefined : said.join("; ");
}

function tell(): void {
  snapshot = new Map(held);
  for (const listener of listeners) listener();
}

/** Whether a read is a list to hold: an answer of any other shape says nothing. */
const holdable = (data: unknown): data is Prerequisites =>
  Array.isArray((data as Prerequisites | null | undefined)?.list);

/** Holds what `list` waits on for its project, or that it waits on nothing. */
function holdWaits(list: Prerequisites): void {
  const said = waitsSaid(list);
  if (held.get(list.plane) === said) return;
  if (said === undefined) held.delete(list.plane);
  else held.set(list.plane, said);
  tell();
}

/** Forgets every project's lists: what a test starts from. */
export function forgetWaits(): void {
  held.clear();
  heard.clear();
  tell();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

/**
 * **What each of `planes` waits on, in the core's words**: its list asked once, then each list the
 * event tells. A project not among `planes` says nothing.
 */
export function useWaits(planes: readonly PlaneId[]): ReadonlyMap<PlaneId, string> {
  const key = planes.join("\n");
  useEffect(() => {
    const stop = untilStopped(
      listen<Prerequisites>(PREREQUISITES_CHANGED, (event) => {
        if (!holdable(event.payload)) return;
        heard.set(event.payload.plane, (heard.get(event.payload.plane) ?? 0) + 1);
        holdWaits(event.payload);
      }),
    );
    for (const plane of key === "" ? [] : key.split("\n")) {
      const before = heard.get(plane) ?? 0;
      void commands
        .projectPrerequisites(plane)
        .then((answer) => {
          if (answer.status !== "ok" || !holdable(answer.data)) return;
          if ((heard.get(plane) ?? 0) === before) holdWaits(answer.data);
        })
        // A list that cannot be read draws no dot: the project's own alert still asks.
        .catch(() => undefined);
    }
    return stop;
  }, [key]);
  const all = useSyncExternalStore(subscribe, () => snapshot);
  return useMemo(
    () => new Map([...all].filter(([plane]) => key.split("\n").includes(plane))),
    [all, key],
  );
}
