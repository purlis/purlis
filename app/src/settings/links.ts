// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useSyncExternalStore } from "react";
import type { EntryReferrer } from "./driver";
import { LEVELS, type GroupLink, type Level } from "./groups";
import { leaveSettingsFor } from "./leaving";
import { showSettingsLink } from "./show";

/**
 * **Deep links into Settings** (SE-22, #1172; the spec on #558, V89c). A group's stable id
 * (`groups.ts`: `project.saving`, `you.editor`) is its address: anything that tells a person to
 * change a setting — a doctor row, a notice — names the group, and following it opens Settings
 * at that group's level with that group shown.
 *
 * **The group is held per level and target** (D-SE22a): Settings shows one level of one target
 * at a time, over the window (#10011), and which group it shows there is held here — a
 * **place** — for as long as the window runs: the group last looked at there, or the one a link
 * last landed on. That is also how each level remembers its last group (V89b, user story 31),
 * and why it is not written to the launch's record: it is this session's.
 */

/**
 * A link into Settings: the group's address, and — at the Workspace level — which workspace.
 * It may also name one setting of the group (NO-7, #1232), by its id (`project.saving.plane.mode`):
 * the group is shown and that setting's control is focused.
 */
export type SettingsLink = {
  group: string;
  workspace?: string;
  setting?: string;
  /** **The control of that setting's row** the keyboard goes to (R-357), where the row holds
   *  several: its label, and which one of them (a profile or pool its name holds). */
  control?: LinkedControl;
};

/** A control of a setting's row, by its label (`words`), the one whose name holds `about`
 *  first where several say it. */
export type LinkedControl = { words: string; about?: string };

/** The level a group's address is at — the word before its first dot — or `undefined`. */
export function levelOf(group: string): Level | undefined {
  const at = group.split(".")[0];
  return LEVELS.find((one) => one.id === at)?.id;
}

/**
 * **Where a group is remembered**: a level and its target. You is the machine's, the same in
 * every project; a project's level is that project's; a workspace's is that workspace's.
 */
export function settingsPlace(level: Level, plane?: string, workspace?: string): string {
  if (level === "you") return "you";
  return [level, plane ?? "", level === "workspace" ? (workspace ?? "") : ""].join("\u0000");
}

/**
 * What a place shows: its group, and how many links have landed on it — a count that moves on
 * a link and never on a click, so a tab can tell "a link brought me here" (and clear its filter
 * so the group is on screen) from "the person picked a group". `setting` is the setting the last
 * link named, until the tab has focused it ({@link focusedSetting}).
 */
export type Shown = { group: string; linked: number; setting?: string; control?: LinkedControl };

let shown = new Map<string, Shown>();
const listeners = new Set<() => void>();

function put(place: string, next: Shown): void {
  shown = new Map(shown).set(place, next);
  for (const listener of listeners) listener();
}

/** The person picked `group` at `place`: it is the one shown there from now on. */
export function chooseGroup(place: string, group: string): void {
  const was = shown.get(place);
  if (was?.group === group) return;
  put(place, { group, linked: was?.linked ?? 0 });
}

/** A link landed on `group` at `place` — on its setting `setting`, when it names one, and on
 *  that row's `control`. */
export function linkToGroup(
  place: string,
  group: string,
  setting?: string,
  control?: LinkedControl,
): void {
  put(place, { group, linked: (shown.get(place)?.linked ?? 0) + 1, setting, control });
}

/** The tab at `place` focused the setting the last link named: a redraw does not do it again. */
export function focusedSetting(place: string): void {
  const was = shown.get(place);
  if (was?.setting !== undefined) put(place, { group: was.group, linked: was.linked });
}

/** The control of that setting's row the last link to `place` named, until a tab has focused
 *  the setting. */
export function linkedControl(place: string): LinkedControl | undefined {
  const was = shown.get(place);
  return was?.setting === undefined ? undefined : was.control;
}

/** The group of the setting the last link to `place` named, until a tab has focused it. */
export function linkedGroup(place: string): string | undefined {
  const was = shown.get(place);
  return was?.setting === undefined ? undefined : was.group;
}

/** The group `place` shows now, picked or linked; `undefined` before either. */
export function groupShownAt(place: string): string | undefined {
  return shown.get(place)?.group;
}

/** The setting the last link to `place` named, until a tab has focused it. */
export function linkedSetting(place: string): string | undefined {
  return shown.get(place)?.setting;
}

/**
 * **Settings › Sandbox › Network › Allowed** (#5939): the row of the project's Sandbox network group that
 * lists what was allowed, where a vault a persona holds by a row of it is removed. Its ids are
 * `GrantedList`'s `NETWORK` group's, spelled here so a Notice links there without drawing the
 * settings page in.
 */
export const ALLOWED_LIST: SettingsLink = {
  group: "project.sandbox.network",
  setting: "project.sandbox.network.allowed",
};

/** The words of a link to [`ALLOWED_LIST`]. */
export const OPEN_ALLOWED_LIST = "Open the Allowed list";

/**
 * **A link out of Settings** (#1387, #1388; the spec on #1221, stories 37 and 38): what Settings
 * does not hold itself has one home elsewhere — extensions in the Extensions dialog, a vault or a
 * persona in its own tab — and Settings links to it. The link names a row of the window's
 * catalogue (`actions.ts`) by its id, and the project's window runs that row as the palette
 * would (`PlaneView` hears it). A row the catalogue does not hold now does nothing.
 */
export const SETTINGS_ACTION = "charter-settings-action";

/** What a link out of Settings asked of a project's window: which project, and the row's id. */
export type SettingsActionAsk = { plane: string; action: string };

/** The id of the catalogue's row of a settings group (`actions.ts`): this, then the group, then
 *  `:<workspace>` at the Workspace level. */
export const SETTINGS_GROUP_ROW = "settings.group:";

/** Asks the window of the project `plane` to run the catalogue's row `action`: from Settings,
 *  once Settings has closed and the project offers it (`leaving.ts`). **A link to another group
 *  stays in Settings** (spec #9987 § The asks table): it shows that group, never leaving. */
export function askSettingsAction(plane: string, action: string): void {
  if (action.startsWith(SETTINGS_GROUP_ROW)) {
    // A group's address holds no colon; a workspace's name may.
    const row = action.slice(SETTINGS_GROUP_ROW.length);
    const at = row.indexOf(":");
    return showSettingsLink(
      at === -1 ? { group: row } : { group: row.slice(0, at), workspace: row.slice(at + 1) },
      plane,
    );
  }
  leaveSettingsFor({
    plane,
    row: action,
    go: () =>
      window.dispatchEvent(
        new CustomEvent<SettingsActionAsk>(SETTINGS_ACTION, { detail: { plane, action } }),
      ),
  });
}

/**
 * **Sign in a profile** (#2035, ADR 0095 §3): the project's window opens a shell tab at its root
 * and the core types the profile's own sign-in into it (`type_profile_sign_in`), which the person
 * drives there. Settings' Sign in sends it; `PlaneView` hears it. The window names the profile,
 * never the command.
 */
export const PROFILE_SIGN_IN = "charter-profile-sign-in";

/**
 * **Sign a profile out on a pool's runner in a terminal** (#4124): for a harness whose sign-out
 * asks which sign-in goes. The project's window opens a shell tab and the core types it.
 */
export const PROFILE_SIGN_OUT = "charter-profile-sign-out";

/** What it asked of a project's window. */
export type ProfileSignOutAsk = { plane: string; profile: string; pool: string };

/** Asks the window of the project `plane` to sign `profile` out on pool `pool`'s runner. */
export function askProfileSignOut(plane: string, profile: string, pool: string): void {
  leaveSettingsFor({
    plane,
    go: () =>
      window.dispatchEvent(
        new CustomEvent<ProfileSignOutAsk>(PROFILE_SIGN_OUT, { detail: { plane, profile, pool } }),
      ),
  });
}

/** What Sign in asked of a project's window: which project, the profile's name, the plan's
 *  provider where purlis names one (opencode's), the pool whose runner it is signed in on,
 *  where it is not this machine (#2049), and whether by the harness's device-code flow (#4044). */
export type ProfileSignInAsk = {
  plane: string;
  profile: string;
  provider?: string;
  pool?: string;
  device?: boolean;
};

/** Asks the window of the project `plane` to sign the profile `profile` in, to `provider`'s
 *  plan where its harness serves several, on pool `pool`'s runner where one is named, by the
 *  harness's device-code flow with `device`. */
export function askProfileSignIn(
  plane: string,
  profile: string,
  provider?: string,
  pool?: string,
  device?: boolean,
): void {
  leaveSettingsFor({
    plane,
    go: () =>
      window.dispatchEvent(
        new CustomEvent<ProfileSignInAsk>(PROFILE_SIGN_IN, {
          detail: { plane, profile, provider, pool, device },
        }),
      ),
  });
}

/**
 * **New theme** and **Edit with a chat** (#2333): the project's window opens a chat at the level
 * Settings › Theme is at, with a prompt that names purlis's purlis-theme skill typed into it and never
 * sent (`theme_chat`, ADR 0061). Settings' gallery sends it; `PlaneView` hears it. The window
 * names the level and, for Edit, the card's theme and its folder's level; the core writes the
 * prompt.
 */
export const THEME_CHAT = "charter-theme-chat";

/** What the gallery asked of a project's window: which project and workspace, and the card's
 *  theme (`null` for New theme) with its folder's level. */
export type ThemeChatAsk = {
  plane: string;
  workspace: string | null;
  theme: string | null;
  from: string | null;
};

/** Asks the window of the project `ask.plane` to open a theme chat. */
export function askThemeChat(ask: ThemeChatAsk): void {
  leaveSettingsFor({
    plane: ask.plane,
    go: () => window.dispatchEvent(new CustomEvent<ThemeChatAsk>(THEME_CHAT, { detail: ask })),
  });
}

/** **Pool setup** (#10265): Settings › Pools with setup drawn in the place of a pool's detail. A
 *  link, so a tab window's way in reaches the window that shows Settings. */
export const POOL_SETUP_LINK = {
  group: "you.machine.pools",
  setting: "you.machine.pools.setup",
} as const satisfies SettingsLink;

/**
 * **A chat on a pool** (#10265): Pool setup's last screen, in Settings, asks the project's window to
 * open its picker for a chat there, once Settings has closed. `PlaneView` hears it.
 */
export const CHAT_ON_POOL = "purlis-chat-on-pool";

/** What it asked: which project, the pool, and the workspace Try it's chat ran in, if any. */
export type ChatOnPoolAsk = { plane: string; pool: string; workspace?: string };

/** Asks the window of the project `ask.plane` for a chat on pool `ask.pool`. */
export function askChatOnPool(ask: ChatOnPoolAsk): void {
  leaveSettingsFor({
    plane: ask.plane,
    go: () => window.dispatchEvent(new CustomEvent<ChatOnPoolAsk>(CHAT_ON_POOL, { detail: ask })),
  });
}

/** The catalogue's rows a link out of Settings runs, by the ids `actions.ts` gives them. */
export const OPEN_EXTENSIONS = "extensions.show";
/** The Extensions group's link, at every level: where an extension is installed and approved. */
export const EXTENSIONS_LINK: GroupLink = { label: "Go to Extensions…", action: OPEN_EXTENSIONS };
/** Opens the vault picker: Settings names "a vault", not one. */
export const PICK_VAULT = "vault.pick";
/** Opens the vault `vault`'s tab. */
export const openVault = (vault: string) => `vault.open:${vault}`;
/** Opens the persona `persona`'s tab. */
export const showPersona = (persona: string) => `persona.show:${persona}`;

/** What `place` shows, redrawn as it changes; `undefined` until a group is picked or linked. */
export function useShownGroup(place: string): Shown | undefined {
  return useSyncExternalStore(subscribe, () => shown.get(place));
}

/** One function for every tab, so React never resubscribes a tab because it redrew. */
function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Forgets every place's group: a fresh window's state, for tests. */
export function forgetGroups(): void {
  shown = new Map();
}

/**
 * **Where a referrer changed at another level is followed** (#1241, D-1241-5): a collection's
 * refusal names what uses an entry, and one kept somewhere other than the entry's own level
 * says which level and which workspace or persona. A persona's is its tab, through the
 * catalogue's row ({@link showPersona}); a group of another level's Settings is a link, which
 * the window shows through `show.ts`.
 *
 * `undefined` for a referrer at the entry's own level (no `level`, as every referrer was before
 * #1241): its group opens in the tab it was refused in. `null` for one that names a level and
 * no place there to follow: it is said, and no link is drawn.
 */
export function referrerElsewhere(
  referrer: Pick<EntryReferrer, "group" | "level" | "target">,
): { action: string; label: string } | { link: SettingsLink } | null | undefined {
  const { group, level, target } = referrer;
  if (level === undefined || level === null) return undefined;
  if (level === "persona")
    return target ? { action: showPersona(target), label: `Show ${target}` } : null;
  if (group === null) return null;
  if (level === "workspace") return target ? { link: { group, workspace: target } } : null;
  return { link: { group } };
}
