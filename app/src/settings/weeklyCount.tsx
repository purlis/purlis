// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useSyncExternalStore } from "react";
import { commands, type WeeklyCount } from "../bindings";
import { Card, CardTitle } from "../ui/card/Card";
import { Choice } from "./components";
import type { LiveSetting } from "./groups";

/**
 * **You › Usage data › Weekly count** (#10709, ADR 0083 as amended 2027-01-01): whether this
 * computer's update check reads the weekly file, which is how purlis counts the computers that use
 * it. It is the updater's and no part of Usage data: it stands beside that answer so a person
 * decides on both in one place, and neither moves the other. On until the person turns it off.
 *
 * Kept in this machine's store and read again as the page is opened, after each press and as the
 * window comes to the front, since another window may have changed it.
 */
type Held = {
  /** What the core said, or none until it has and where it could not. */
  count: WeeklyCount | undefined;
  /** Why it could not be read, in the core's words. */
  unread: string | undefined;
  /** Why the last press was not kept, in the core's words. */
  refused: string | undefined;
  /** A press being kept now, drawn as the person's already. */
  choosing: boolean | undefined;
};

const START: Held = {
  count: undefined,
  unread: undefined,
  refused: undefined,
  choosing: undefined,
};

let held: Held = START;
const listeners = new Set<() => void>();
/** Counts the readings, so an older one never speaks over a newer one. */
let reading = 0;
let latest: Promise<void> = Promise.resolve();
/** Counts the presses: only the last one's end is told. */
let pressed = 0;
/** One press is kept at a time, in the order they were made. */
let keeping: Promise<void> = Promise.resolve();

function become(next: Partial<Held>): void {
  held = { ...held, ...next };
  for (const listener of listeners) listener();
}

const failed = (err: unknown) => ({ status: "error" as const, error: String(err) });

/** Settles once what this reads, or something newer, is what is held. */
function read(): Promise<void> {
  return (latest = readNow());
}

async function readNow(): Promise<void> {
  const mine = (reading += 1);
  const said = await commands.weeklyCount().catch(failed);
  if (mine !== reading) return latest;
  if (said.status === "error") return become({ count: undefined, unread: said.error });
  // A core that answered nothing (an older one, or none) is said as trouble, never drawn as on.
  const count = (said.data as WeeklyCount | null | undefined) ?? undefined;
  become({
    count,
    unread: count ? undefined : "purlis did not say whether the weekly count is on.",
  });
}

function turn(on: boolean): void {
  const mine = (pressed += 1);
  become({ choosing: on, refused: undefined });
  keeping = keeping.then(async () => {
    const kept = await commands.setWeeklyCount(on).catch(failed);
    await read();
    if (mine !== pressed) return;
    become({ choosing: undefined, refused: kept.status === "error" ? kept.error : undefined });
  });
}

const readAgain = () => void read();

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  if (listeners.size === 1) {
    held = START;
    readAgain();
    window.addEventListener("focus", readAgain);
  }
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) window.removeEventListener("focus", readAgain);
  };
}

const DO_NOT_TRACK_SAYS =
  "DO_NOT_TRACK is set where purlis was started, and it wins over this switch. To change that, unset it and start purlis again.";

/** What holds the switch while `DO_NOT_TRACK` is set. */
const HELD = { label: "DO_NOT_TRACK", says: DO_NOT_TRACK_SAYS };

export const weeklyCount: LiveSetting = {
  id: "you.usage.weekly",
  label: "Weekly count",
  help: "Counts how many computers use purlis. Once a week, the check for an update reads a copy of the update file, and purlis sees only how often that copy was downloaded. It sends no ID, and is separate from your answer about usage data. Off, updates still arrive.",
  writes: "this machine",
  useControl: function useWeeklyCount() {
    const { count, unread, refused, choosing } = useSyncExternalStore(subscribe, () => held);
    const stopped = count?.do_not_track === true;
    const why = [refused, unread].filter((one) => one !== undefined);
    return {
      error: why.length === 0 ? undefined : why,
      ...(stopped ? { heldBy: HELD } : {}),
      control: (ids) => (
        <>
          {stopped && (
            <Card className="usage-data-why">
              <CardTitle>The weekly count is off</CardTitle>
              <p>{DO_NOT_TRACK_SAYS}</p>
            </Card>
          )}
          <Choice
            kind="switch"
            ids={ids}
            checked={choosing ?? count?.on ?? false}
            disabled={count === undefined && choosing === undefined}
            onCheckedChange={turn}
          />
        </>
      ),
    };
  },
};
