// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { Level } from "./groups";
import { levelOf, type SettingsLink } from "./links";

/**
 * **The one way into Settings** (#9997, spec #9987 § Window state): ⌘, and the app menu,
 * palette rows, right-click "Project settings…" and "Workspace settings…", the Inbox, the
 * question band, the action-result link and every settings link call {@link showSettings} or,
 * holding a link, {@link showSettingsLink}, and the window (`App`) alone hears them. The window
 * holds one Settings state from what it is asked, and shows Settings over the window with the
 * target project in front (`Cover.tsx`, #10011), or over the Welcome, at You, with no project
 * open.
 */

/**
 * **Where a way into Settings came from, when it was a chat**: a chat's own notice on its pane
 * (a sign-in needed, a vault refused, a lock open) or an Inbox ask about a chat. The chat's
 * project and number, and the tab window it is shown in (`undefined` for the project window).
 * The window fills `window` itself, since the press happened in it, so a caller gives a
 * {@link ChatOrigin}. A way in from anything else has no origin.
 */
export type SettingsOrigin = { plane: string; chat: number; window?: number };

/** **A chat origin as a way in gives it**: the window adds the tab window. */
export type ChatOrigin = Omit<SettingsOrigin, "window">;

/**
 * **What the window hears a way into Settings ask for**: the level it opens at, the target
 * project (the window's front project when `undefined`), the workspace at the Workspace level,
 * the deep link (a group, a setting and its control) and the origin. A link's group is always
 * at `level`: only {@link showSettingsLink} sends a link, and it reads the level from the link.
 */
export type SettingsAt = {
  level: Level;
  plane?: string;
  workspace?: string;
  link?: SettingsLink;
  origin?: SettingsOrigin;
};

/**
 * **A way into Settings at a level, with no link**: the level, the target project, the
 * workspace at the Workspace level and the chat it came from. A way in that holds a link calls
 * {@link showSettingsLink} instead, so no level typed by hand sits beside a link and disagrees
 * with the level its group is at.
 */
export type SettingsAsk = (
  | { level: Exclude<Level, "workspace">; workspace?: never }
  // A workspace's level is asked with the workspace it is about: none, and there is nothing
  // to show at it.
  | { level: "workspace"; workspace: string }
) & {
  plane?: string;
  origin?: ChatOrigin;
  link?: never;
};

const hearing = new Set<(at: SettingsAt) => void>();

function tell(at: SettingsAt): void {
  for (const hear of hearing) hear(at);
}

/** **Shows Settings at `ask`**, through the window. With no window hearing it does nothing. */
export function showSettings(ask: SettingsAsk): void {
  tell(ask);
}

/**
 * **Shows Settings at `link`**, through the window: at the level its group is at, with its
 * workspace, in project `plane` (the front project when `undefined`), from the chat `origin`
 * when a chat's notice or ask holds the link. A group at no level opens nothing.
 */
export function showSettingsLink(link: SettingsLink, plane?: string, origin?: ChatOrigin): void {
  const level = levelOf(link.group);
  if (level === undefined) return;
  tell({
    level,
    ...(plane === undefined ? {} : { plane }),
    ...(link.workspace === undefined ? {} : { workspace: link.workspace }),
    link,
    ...(origin === undefined ? {} : { origin }),
  });
}

/** The window hears every way into Settings from now on; the answer stops it. */
export function hearSettingsShown(hear: (at: SettingsAt) => void): () => void {
  hearing.add(hear);
  return () => {
    hearing.delete(hear);
  };
}

/**
 * **What the window holding a project hears a tab window of it ask** (#10012, spec #9987 §
 * Windows): a tab window shows no Settings of its own, so its ways in reach the holder through
 * `ask_settings_in_holder`, which brings that window forward and tells it this.
 */
export const SETTINGS_ASKED_HERE = "settings-asked-here";
