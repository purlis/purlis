// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { Level } from "./groups";

/** What else a person calls You › Reports (#5688): the palette and the filter find it by each. */
export const REPORTS_ALSO: readonly string[] = [
  "crash",
  "crash reports",
  "telemetry",
  "error reporting",
  "bug report",
  "privacy",
];

/** What else a person calls You › Usage data (#10708): the palette and the filter find it by each. */
export const USAGE_DATA_ALSO: readonly string[] = [
  "telemetry",
  "usage",
  "analytics",
  "privacy",
  "tracking",
  "do not track",
];

/** What else a person calls You › Diagnostics (#7864): the palette and the filter find it by each. */
export const DIAGNOSTICS_ALSO: readonly string[] = [
  "log",
  "logs",
  "debug",
  "verbose",
  "remote log",
  "troubleshooting",
  "typing",
  "slow",
  "lag",
];

/** What else a person calls You › Attention (#6019), as its builder lists them. */
export const ATTENTION_ALSO: readonly string[] = [
  "notifications",
  "quiet",
  "quiet hours",
  "stuck",
  "sound",
  "do not disturb",
];

/**
 * **Every Settings group by its address and its label, without building a level** (#1201).
 *
 * A group's id and label live inside its level's builder (`you.tsx`, `project.ts`,
 * `workspace.tsx`, and the pages `dispatch.tsx`, `GrantedList.tsx`, `thisMachine.tsx`, `diagnostics.tsx`, `browserLimits.tsx`, `pools.tsx`, `phones.tsx`, `notifications.tsx`, `accounts.tsx`, `profiles.tsx`, `previews.tsx` and `skillsSummary.tsx` add),
 * which needs the level's files read before it can say anything. The palette lists one row per
 * group before anything is read, so it reads this list instead. `catalogue.test.ts` reads the
 * builders' sources and fails on a group this list lacks, misnames or keeps after it went.
 *
 * In each level's order, as its group nav lists them. A profile's own page
 * (`project.harness.profile.<name>`) is not here: there is one per profile, so the palette
 * builds its rows from the project's profiles (`profilePageRows` in `actions.ts`, #1201) rather
 * than from this static list. The Persona level has no groups of its own yet.
 */
export type CataloguedGroup = {
  id: string;
  label: string;
  /** Other words the palette finds the group by, never drawn (#5688): what a person may call
   *  it that its label does not say. The group's builder holds the same list, for the filter. */
  also?: readonly string[];
  /** **It widens what chats may reach** (#10000, spec #9987 § Keys and focus): sandbox hosts and
   *  network lists, vault and persona grants, dispatch grants, forge sign-in, profiles and the
   *  sandbox level. A link to one of its settings puts the keyboard on the group's heading, never
   *  on the control, so a link can never put such a control under the next key press. */
  widensReach?: true;
  /** **It applies only at a chat's start** (#10002, spec #9987 § Back to the chat): each such
   *  group's own text says a change reaches a chat from its next start (the sandbox, its level and
   *  hosts, the harness a chat starts on, profiles, where a project's chats run). After a change
   *  to one, the chat Settings was entered from offers "Restart chat and try again" in place of
   *  "Try again". */
  startsOnly?: true;
};

export const SETTINGS_GROUPS: Readonly<
  Record<Exclude<Level, "persona">, readonly CataloguedGroup[]>
> = {
  you: [
    { id: "you.text", label: "Text" },
    { id: "you.theme", label: "Theme" },
    { id: "you.look", label: "Density and fonts" },
    { id: "you.motion", label: "Motion and contrast" },
    { id: "you.colours", label: "Your colours" },
    { id: "you.editor", label: "Editor" },
    { id: "you.chats", label: "Chats list" },
    { id: "you.notifications", label: "Attention", also: ATTENTION_ALSO },
    { id: "you.reports", label: "Reports", also: REPORTS_ALSO },
    { id: "you.usage", label: "Usage data", also: USAGE_DATA_ALSO },
    { id: "you.diagnostics", label: "Diagnostics", also: DIAGNOSTICS_ALSO },
    { id: "you.machine", label: "This machine" },
    { id: "you.machine.browsers", label: "Browsers" },
    { id: "you.machine.pools", label: "Pools" },
    { id: "you.machine.phones", label: "Phones" },
    { id: "you.accounts", label: "Accounts", widensReach: true },
    { id: "you.profiles", label: "Profiles", widensReach: true, startsOnly: true },
    { id: "you.previews", label: "Previews" },
  ],
  project: [
    { id: "project.general", label: "General" },
    { id: "project.saving", label: "Saving" },
    { id: "project.harness", label: "Harness & profiles", widensReach: true, startsOnly: true },
    // Behind the Skill studio's flag (#4610): offered only while it is on.
    { id: "project.skills", label: "Skills" },
    // Behind the same flag (#6031).
    {
      id: "project.skill-sources",
      label: "Skill sources",
      also: ["skill policy", "skill_policy", "allow list", "block list", "minimum age"],
    },
    { id: "project.skill-acts", label: "Recorded skill acts", also: ["skill audit", "audit"] },
    { id: "project.sandbox", label: "Sandbox", widensReach: true, startsOnly: true },
    { id: "project.sandbox.mine", label: "Your hosts", widensReach: true, startsOnly: true },
    { id: "project.sandbox.yours", label: "Your level", widensReach: true, startsOnly: true },
    { id: "project.sandbox.personas", label: "Persona hosts", widensReach: true, startsOnly: true },
    { id: "project.sandbox.network", label: "Network", widensReach: true, startsOnly: true },
    { id: "project.dispatch", label: "Dispatch", widensReach: true },
    { id: "project.chats", label: "Chats", also: ["hibernate", "idle", "rest"] },
    { id: "project.runs", label: "Runs on", startsOnly: true },
    { id: "project.forges", label: "Forges", widensReach: true },
    {
      id: "project.lock",
      label: "Repo locks",
      also: ["lock", "ruleset", "protected branch", "protected tag", "bypass"],
    },
    { id: "project.extensions", label: "Extensions" },
    { id: "project.theme", label: "Theme" },
    { id: "project.appearance", label: "Appearance" },
  ],
  workspace: [
    { id: "workspace.live", label: "Live" },
    { id: "workspace.repos", label: "Repos" },
    { id: "workspace.dispatch", label: "Dispatch", widensReach: true },
    { id: "workspace.extensions", label: "Extensions" },
    { id: "workspace.theme", label: "Theme" },
    { id: "workspace.appearance", label: "Appearance" },
    // Behind the Skill studio's flag (#2767): offered only while it is on.
    { id: "workspace.skills", label: "Skills" },
  ],
};

/**
 * **Whether a link into `group` lands on its heading** ({@link CataloguedGroup.widensReach}): the
 * group itself, or the nearest catalogued group it is a page or part of
 * (`project.harness.profile.<name>` is Harness & profiles').
 */
export function widensReach(group: string): boolean {
  return catalogued(group)?.widensReach === true;
}

/**
 * **Whether a change in `group` reaches a chat only at its next start**
 * ({@link CataloguedGroup.startsOnly}), read as {@link widensReach} reads its field.
 */
export function appliesAtStart(group: string): boolean {
  return catalogued(group)?.startsOnly === true;
}

/** `group`'s own entry, or that of the nearest catalogued group it is a page or part of. */
function catalogued(group: string): CataloguedGroup | undefined {
  const all = Object.values(SETTINGS_GROUPS).flat();
  for (let at = group; at !== ""; at = at.includes(".") ? at.slice(0, at.lastIndexOf(".")) : "") {
    const found = all.find((one) => one.id === at);
    if (found !== undefined) return found;
  }
  return undefined;
}
