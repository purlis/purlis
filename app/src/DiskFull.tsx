// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState, type CSSProperties } from "react";
import { HardDrive } from "lucide-react";
import type { DiskFullShown, PlaneId } from "./bindings";
import { diskFullOf, useChatsHere, useChatsSelect } from "./chatState";
import { Notice } from "./Notice";
import { Tooltip } from "./ui/tooltip/Tooltip";

/**
 * **What Dismiss put away, for as long as this window runs**: when each task's disk was last found
 * almost full by then, by its project and chat. Kept outside the pane so moving to another tab and
 * back does not bring it back. A disk that recovered and fell again is shown.
 */
const dismissedFalls = new Map<string, string>();

/** Forgets every dismissal: for a test. */
export function forgetDiskFullDismissals(): void {
  dismissedFalls.clear();
}

/** At the words' size, as the row's other marks are. */
const MARK: CSSProperties = { width: "1em", height: "1em" };

/** What the core says of task `session`'s disk, where it is almost full. */
function useDiskFull(session: number) {
  return useChatsSelect(useChatsHere(), (states) => diskFullOf(states, session));
}

/**
 * **The disk this task works on is almost full, on its pane** (#9010): the core's line, told to
 * the chat that asked as well. A task on a full disk may be unable to start any command, so purlis
 * says it. It comes down by itself once the disk has room again.
 */
export function DiskFullNotice({ plane, session }: { plane: PlaneId; session: number }) {
  const full = useDiskFull(session);
  if (full === undefined) return null;
  return <DiskFullLine plane={plane} session={session} full={full} />;
}

/** The Notice for `full`, as {@link DiskFullNotice} draws it. */
export function DiskFullLine({
  plane,
  session,
  full,
}: {
  plane: PlaneId;
  session: number;
  full: DiskFullShown;
}) {
  const chat = `${plane}\u0000${session}`;
  const [dismissed, setDismissed] = useState(() => dismissedFalls.get(chat));
  if (dismissed === full.at) return null;
  return (
    <Notice
      cause={`disk-full:${session}`}
      at="pane"
      tone="trouble"
      label="Disk almost full"
      onDismiss={() => {
        dismissedFalls.set(chat, full.at);
        setDismissed(full.at);
      }}
    >
      {full.said} The chat that asked for it was told too.
    </Notice>
  );
}

/**
 * **The same on the task's row** (#9010), for a task in no pane: a disk, with the core's line as
 * its tooltip and its name. It stays while the disk is full, whether or not the Notice was
 * dismissed.
 */
export function DiskFullMark({ session }: { session: number }) {
  const full = useDiskFull(session);
  return full === undefined ? null : <DiskFullIcon full={full} />;
}

/** The mark for `full`, as {@link DiskFullMark} draws it. */
export function DiskFullIcon({ full }: { full: DiskFullShown }) {
  return (
    <Tooltip tip={full.said}>
      <span className="ui-text-secondary" data-mark="disk-full" role="img" aria-label={full.said}>
        <HardDrive aria-hidden="true" style={MARK} />
      </span>
    </Tooltip>
  );
}
