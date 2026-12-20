// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **An ask that leaves Settings** (#10012, spec #9987 § Target and § The asks table): what
 * Settings asks of a project view (open a vault or a persona, a profile's sign-in shell, a theme
 * chat, a chat's log, a catalogue row) is never run under Settings, where the view is covered
 * and offers nothing. The window closes Settings first and runs the ask once the target's view
 * has settled in front and, for a catalogue row, offers that row. **One pending ask per window**:
 * a later ask takes its place, and a retarget before it runs drops it.
 *
 * With Settings not shown, the window runs it at once. With no window hearing (a story, a test
 * of one part), it runs at once too.
 */

/** What leaves: the project it is for, the catalogue row it runs (when it is one), and how. */
export type LeavingAsk = {
  plane: string;
  /** The catalogue row (`actions.ts`) the project's view must offer before the ask runs. */
  row?: string;
  go: () => void;
};

const hearing = new Set<(ask: LeavingAsk) => void>();

/** **Asks `ask` of its project's view**, through the window. */
export function leaveSettingsFor(ask: LeavingAsk): void {
  if (hearing.size === 0) return ask.go();
  for (const hear of hearing) hear(ask);
}

/** The window hears every ask that leaves Settings from now on; the answer stops it. */
export function hearLeaving(hear: (ask: LeavingAsk) => void): () => void {
  hearing.add(hear);
  return () => {
    hearing.delete(hear);
  };
}

/** How long an ask that left Settings waits for its project to offer its row, then is dropped. */
export const LEAVING_PATIENCE = 10_000;
