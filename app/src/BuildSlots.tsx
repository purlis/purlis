// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The machine's build slots, on the status bar** (#9561, `docs/design/build-slots.md`): chats'
 * heavy builds take turns in a few slots the session host keeps for the whole machine, and this
 * item says who holds them and who waits.
 *
 * - **On the line only while a slot is held or waited for**: `Builds 3 of 3 · 2 waiting`. Zero
 *   draws nothing, as every count on the line (`StatusLine.tsx`).
 * - **A press opens the list**: holders first, then builds past their wait, then waiters in
 *   their places. Each row names its chat, its workspace and project, the build (`cargo test`,
 *   from a closed set, never a chat's own words) and how long it has held or waited.
 * - **A row of this project's goes to its chat**, whose own Stop ends the build. A build of a
 *   project this window does not show in front is listed by its label and time alone.
 * - **Asked of the host every few seconds while drawn** ({@link BUILDS_ASKED_EVERY}), through the
 *   window's one store of reads (`reads.ts`): every project's line shares the one ask.
 */
import { useEffect } from "react";
import { Hammer } from "lucide-react";
import type { BuildShown, BuildSlotsShown, PlaneId } from "./bindings";
import { READS, readAgain, useRead } from "./reads";
import { everyWhileShown } from "./whileShown";
import { useProjectShown } from "./projectShown";
import { whenDrawing } from "./whenDrawing";
import { projectName } from "./projectName";
import { StatusItem } from "./ui/status/StatusItem";
import { PopoverDialog, PopoverTrigger } from "./ui/popover/Popover";
import { List, ListRow } from "./ui/list/List";
import { RowDescription, RowLabel, RowTrail } from "./ui/list/Row";
import { Badge } from "./ui/badge/Badge";

/**
 * How often the Builds item asks the host again while the window is shown, in ms: the count in
 * the status bar, as current as the alerts reading is (`alerts.ts`).
 */
export const BUILDS_ASKED_EVERY = 60_000;

/** How often its list asks again while it is open, in ms, so its times and places move. */
export const BUILDS_ASKED_WHILE_OPEN = 5_000;

/** **How long, in a person's words**: `45s`, `3m`, `1h 5m`. */
export function lastedSaid(seconds: number): string {
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  const left = minutes % 60;
  return left === 0 ? `${hours}h` : `${hours}h ${left}m`;
}

/** `1st`, `2nd`, `3rd`, `4th`, `11th`, `22nd`. */
export function ordinal(n: number): string {
  const tens = n % 100;
  if (tens >= 11 && tens <= 13) return `${n}th`;
  switch (n % 10) {
    case 1:
      return `${n}st`;
    case 2:
      return `${n}nd`;
    case 3:
      return `${n}rd`;
    default:
      return `${n}th`;
  }
}

/** **What the item says on the line**: `3 of 3`, then `· 2 waiting` where any wait. Nothing
 *  where no build holds or waits. */
export function buildsCounted(slots: BuildSlotsShown | null | undefined): string | undefined {
  if (!slots || slots.builds.length === 0) return undefined;
  const held = slots.builds.filter((build) => build.standing === "held").length;
  const waiting = slots.builds.filter((build) => build.standing === "waiting").length;
  const counted = `${held} of ${slots.slots}`;
  return waiting === 0 ? counted : `${counted} · ${waiting} waiting`;
}

/** **Where one build stands, and for how long**, as its row says it. */
export function standingSaid(build: BuildShown): string {
  const lasted = lastedSaid(build.for_secs);
  switch (build.standing) {
    case "held":
      return `Building for ${lasted}`;
    case "narrow":
      return `Building 2 cores wide after its wait, for ${lasted}`;
    case "waiting":
      return build.place === null
        ? `Waiting for ${lasted}`
        : `${ordinal(build.place)} in line, waiting for ${lasted}`;
  }
}

/** **Whose build it is**: its chat's name, or a chat of a project this window does not show. */
export function whoseSaid(build: BuildShown): string {
  if (build.name !== null) return build.name;
  if (build.chat !== null) return `Chat ${build.chat}`;
  return "A chat in another project";
}

/** Its workspace and project, where this window holds them. */
function whereSaid(build: BuildShown): string | undefined {
  if (build.plane === null) return undefined;
  const project = projectName(build.plane);
  return build.workspace ? `${build.workspace} · ${project}` : project;
}

/** **The machine's build slots, asked again every {@link BUILDS_ASKED_EVERY} while drawn.** */
export function useBuildSlots(): BuildSlotsShown | null | undefined {
  // Nothing tells the window a slot moved, so it is read again on a beat, paused while the window
  // is hidden or its project is behind another (`whileShown.ts`), and owed once while it is
  // visible and dark (`whenDrawing.ts`). Not asked as a project comes back to the front: the
  // slots are the machine's, the same for every project, and held across a switch.
  const shown = useProjectShown();
  useEffect(() => {
    if (!shown) return;
    return everyWhileShown(BUILDS_ASKED_EVERY, () => whenDrawing(askBuildsAgain));
  }, [shown]);
  return useRead(READS.buildSlots());
}

/** The beat's ask: one function, so beats owed while the window is dark are one ask. */
function askBuildsAgain(): void {
  readAgain(READS.buildSlots());
}

/**
 * **The Builds item**: drawn only while a build holds or waits for a slot. `plane` is the
 * project whose line it stands on, and `onOpenChat` goes to one of its chats.
 */
export function BuildsItem({
  slots,
  plane,
  onOpenChat,
}: {
  slots: BuildSlotsShown | null | undefined;
  plane: PlaneId;
  onOpenChat?: (session: number) => void;
}) {
  const counted = buildsCounted(slots);
  if (!slots || counted === undefined) return null;
  const waiting = slots.builds.some((build) => build.standing === "waiting");
  const label = `Build slots: ${counted}`;
  const here = (build: BuildShown) =>
    onOpenChat !== undefined && build.plane === plane && build.chat !== null;
  return (
    <PopoverTrigger>
      <StatusItem
        data-testid="status-builds"
        aria-label={label}
        tooltip="Chats' builds take turns in the machine's build slots."
        aria-haspopup="dialog"
        tone={waiting ? "waiting" : undefined}
        icon={<Hammer aria-hidden="true" />}
        count={counted}
      >
        Builds
      </StatusItem>
      <PopoverDialog aria-label="Build slots" side="top" align="end" layout="list">
        {({ close }) => (
          <BuildsList
            slots={slots}
            opens={(build) => (here(build) ? build.chat : null)}
            close={close}
            onOpenChat={onOpenChat}
          />
        )}
      </PopoverDialog>
    </PopoverTrigger>
  );
}

/**
 * **The list of who holds and who waits, while it is open**: asked again at once and on a
 * shorter beat, so the times and places it shows move while the person reads them.
 */
function BuildsList({
  slots,
  opens,
  close,
  onOpenChat,
}: {
  slots: BuildSlotsShown;
  /** The chat a row opens, where it is one of this project's. */
  opens: (build: BuildShown) => number | null;
  close: () => void;
  onOpenChat?: (session: number) => void;
}) {
  useEffect(() => {
    askBuildsAgain();
    return everyWhileShown(BUILDS_ASKED_WHILE_OPEN, askBuildsAgain);
  }, []);
  return (
    <List
      aria-label="Builds holding or waiting for a slot"
      size="md"
      className="build-slots"
      onAction={(key) => {
        const build = slots.builds[Number(key)];
        const chat = build === undefined ? null : opens(build);
        if (chat === null) return;
        close();
        onOpenChat?.(chat);
      }}
    >
      {slots.builds.map((build, at) => (
        <ListRow
          key={at}
          id={String(at)}
          textValue={`${whoseSaid(build)}, ${build.label}, ${standingSaid(build)}`}
          data-testid="build-slot-row"
        >
          <RowLabel>{whoseSaid(build)}</RowLabel>
          <RowDescription>
            {[whereSaid(build), standingSaid(build)].filter(Boolean).join(" · ")}
          </RowDescription>
          <RowTrail>
            <Badge variant={build.standing === "waiting" ? "waiting" : "neutral"}>
              {build.label}
            </Badge>
          </RowTrail>
        </ListRow>
      ))}
    </List>
  );
}
