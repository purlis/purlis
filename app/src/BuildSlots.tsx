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
 * - **A row of this project's goes to its chat**, whose own Stop ends the build. A build of any
 *   other project, one this window holds too among them, is listed by its label and time alone:
 *   the host's answer for this project's line names no other project's chat
 *   (`app/src-tauri/src/buildslots.rs`). A row that opens nothing is no action.
 * - **Asked of the host once a minute while its line is drawn** ({@link BUILDS_ASKED_EVERY}), and
 *   every {@link BUILDS_ASKED_WHILE_OPEN} while its list is open, through the window's one store
 *   of reads (`reads.ts`), each project's line its own read. Neither beat asks while the window
 *   is hidden or dark (`whileShown.ts`, `whenDrawing.ts`).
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

/** **Whose build it is**: its chat's name, its number, or a chat of another project. */
export function whoseSaid(build: BuildShown): string {
  if (build.name !== null) return build.name;
  if (build.chat !== null) return `Chat ${build.chat}`;
  return "A chat in another project";
}

/** Its workspace and project, where it is a build of `plane`, the project whose line it is. */
function whereSaid(build: BuildShown, plane: PlaneId): string | undefined {
  if (build.chat === null) return undefined;
  const project = projectName(plane);
  return build.workspace ? `${build.workspace} · ${project}` : project;
}

/**
 * **The machine's build slots, as project `plane`'s line shows them**: asked again every
 * {@link BUILDS_ASKED_EVERY} while its line is drawn.
 */
export function useBuildSlots(plane: PlaneId): BuildSlotsShown | null | undefined {
  // Nothing tells the window a slot moved, so it is read again on a beat, paused while the window
  // is hidden or its project is behind another (`whileShown.ts`), and owed once while it is
  // visible and dark (`whenDrawing.ts`). Each project's line has its read: the answer names that
  // project's own builds alone.
  const shown = useProjectShown();
  useEffect(() => {
    if (!shown) return;
    const ask = askBuildsAgain(plane);
    return everyWhileShown(BUILDS_ASKED_EVERY, () => whenDrawing(ask));
  }, [shown, plane]);
  return useRead(READS.buildSlots(plane));
}

const asks = new Map<PlaneId, () => void>();

/** A project's beat's ask: one function a project, so beats owed while the window is dark are
 *  one ask. */
function askBuildsAgain(plane: PlaneId): () => void {
  let ask = asks.get(plane);
  if (ask === undefined) {
    ask = () => readAgain(READS.buildSlots(plane));
    asks.set(plane, ask);
  }
  return ask;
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
  // Its name holds the word it shows (WCAG 2.5.3, label in name).
  const label = `Builds: ${counted}`;
  // Only this project's builds name their chat, so only they open one.
  const opens = (build: BuildShown) => (onOpenChat === undefined ? null : build.chat);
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
            plane={plane}
            opens={opens}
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
 * shorter beat, so the times and places it shows move while the person reads them; not while
 * the window is dark, as the line's own beat.
 */
function BuildsList({
  slots,
  plane,
  opens,
  close,
  onOpenChat,
}: {
  slots: BuildSlotsShown;
  plane: PlaneId;
  /** The chat a row opens, where it is one of this project's. */
  opens: (build: BuildShown) => number | null;
  close: () => void;
  onOpenChat?: (session: number) => void;
}) {
  useEffect(() => {
    const ask = askBuildsAgain(plane);
    const now = whenDrawing(ask);
    const stop = everyWhileShown(BUILDS_ASKED_WHILE_OPEN, () => whenDrawing(ask));
    return () => {
      now();
      stop();
    };
  }, [plane]);
  return (
    <List aria-label="Builds holding or waiting for a slot" size="md" className="build-slots">
      {slots.builds.map((build) => {
        const chat = opens(build);
        // Kept by the pool's number for it, so a row stays itself as builds come and go.
        return (
          <ListRow
            key={build.id}
            id={String(build.id)}
            textValue={`${whoseSaid(build)}, ${build.label}, ${standingSaid(build)}`}
            data-testid="build-slot-row"
            // A row that opens nothing is no action: only this project's open their chat.
            onAction={
              chat === null
                ? undefined
                : () => {
                    close();
                    onOpenChat?.(chat);
                  }
            }
          >
            <RowLabel>{whoseSaid(build)}</RowLabel>
            <RowDescription>
              {[whereSaid(build, plane), standingSaid(build)].filter(Boolean).join(" · ")}
            </RowDescription>
            <RowTrail>
              <Badge variant={build.standing === "waiting" ? "waiting" : "neutral"}>
                {build.label}
              </Badge>
            </RowTrail>
          </ListRow>
        );
      })}
    </List>
  );
}
