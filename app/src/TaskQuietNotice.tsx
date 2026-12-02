// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback } from "react";
import { commands, type PlaneId } from "./bindings";
import { Notice } from "./Notice";
import { READS, readAgain, useRead } from "./reads";

/**
 * **A task gone quiet, on its tab** (#1981, D-6): purlis watches each task's last activity, and
 * after a quiet stretch says so here and to the chat that asked (`task-quiet`). The note is
 * purlis's own, made from what the task's hooks were heard say, and **it ends nothing**. It comes
 * down by itself when the task is heard from again, and **Dismiss** puts it away. The core words
 * the whole line for the person (`purlis_core::silence::Note::in_window`), apart from the note
 * the chat that asked is given.
 */
export function TaskQuietNotice({ plane, session }: { plane: PlaneId; session: number }) {
  const quiet = useTaskQuiet(plane, session);
  if (quiet.said === null) return null;

  const putAway = () => {
    void commands
      .putAwayTaskQuiet(plane, session)
      .catch(() => {})
      .finally(quiet.read);
  };

  return (
    <Notice cause={`task-quiet:${session}`} at="pane" label="Quiet" onDismiss={putAway}>
      {quiet.said}
    </Notice>
  );
}

/**
 * Task `session`'s quiet note, read through the window's store (`reads.ts`) when the pane is
 * given the chat and each time the core says it came or went, and `read` to read it again after a
 * press. A note that cannot be read shows nothing: the chat that asked is still told.
 */
export function useTaskQuiet(
  plane: PlaneId,
  session: number,
): { said: string | null; read: () => void } {
  const said = useRead(READS.taskQuiet(plane, session));
  const read = useCallback(() => readAgain(READS.taskQuiet(plane, session)), [plane, session]);
  return { said: typeof said === "string" ? said : null, read };
}
