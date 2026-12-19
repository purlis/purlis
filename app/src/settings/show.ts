// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { Level } from "./groups";
import { levelOf, type SettingsLink } from "./links";

/**
 * **The one way into Settings** (#9997, spec #9987 § Window state): ⌘, and the app menu,
 * palette rows, right-click "Project settings…" and "Workspace settings…", the Inbox, the
 * question band, the action-result link and every settings link call {@link showSettings}, and
 * the window (`App`) alone hears it. The window holds one Settings state from what it is asked,
 * and today shows Settings as a tab of the target project, or drawn alone where the opener is
 * with no project open.
 */

/**
 * **Where a way into Settings came from, when it was a chat**: a chat's own notice on its pane
 * (a sign-in needed, a vault refused, a lock open) or an Inbox ask about a chat. The chat's
 * project and number, and the tab window it is shown in (`undefined` for the project window).
 * The window fills `window` itself, since the press happened in it. A way in from anything
 * else has no origin.
 */
export type SettingsOrigin = { plane: string; chat: number; window?: number };

/**
 * **What a way into Settings asks for**: the level it opens at, the target project (the
 * window's front project when `undefined`), the workspace at the Workspace level, the deep link
 * (a group, a setting and its control) and the origin. A link's group is at `level`.
 */
export type SettingsAt = {
  level: Level;
  plane?: string;
  workspace?: string;
  link?: SettingsLink;
  origin?: SettingsOrigin;
};

/**
 * **What following `link` asks for**, where the caller knows the link and not its level (a
 * refusal's way, a referrer elsewhere, a placed control): the level its group is at, its
 * workspace, in project `plane`. `undefined` for a group of no level, which opens nothing.
 */
export function linkedAt(
  link: SettingsLink,
  plane?: string,
  origin?: SettingsOrigin,
): SettingsAt | undefined {
  const level = levelOf(link.group);
  if (level === undefined) return undefined;
  return {
    level,
    ...(plane === undefined ? {} : { plane }),
    ...(link.workspace === undefined ? {} : { workspace: link.workspace }),
    link,
    ...(origin === undefined ? {} : { origin }),
  };
}

const hearing = new Set<(at: SettingsAt) => void>();

/** **Shows Settings at `at`**, through the window. With no window hearing it does nothing. */
export function showSettings(at: SettingsAt): void {
  for (const hear of hearing) hear(at);
}

/** The window hears every way into Settings from now on; the answer stops it. */
export function hearSettingsShown(hear: (at: SettingsAt) => void): () => void {
  hearing.add(hear);
  return () => {
    hearing.delete(hear);
  };
}
