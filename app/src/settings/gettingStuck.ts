// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { UsageDataScreen } from "../ui/gettingStuck";

/**
 * **The Settings pages where Usage data may count that a person got stuck** (#10805, ADR 0083 as
 * amended 2026-12-27), all as the one screen Settings: which page it was is never told.
 *
 * **A page is not told until it is put here.** No page is that is about a vault, a sign-in, the
 * sandbox, or what a chat, a persona, a phone or purlis itself may reach, do or send; nor is the
 * list of what a search found, which shows rows of every page. `gettingStuck.test.ts` holds it.
 */
export const TOLD_PAGES: ReadonlySet<string> = new Set([
  "you.text",
  "you.theme",
  "you.look",
  "you.motion",
  "you.colours",
  "you.editor",
  "you.chats",
  "you.notifications",
  "you.diagnostics",
  "you.machine",
  "you.machine.browsers",
  "you.previews",
  "project.saving",
  "project.skills",
  "project.skill-acts",
  "project.chats",
  "project.runs",
  "project.extensions",
  "project.theme",
  "project.appearance",
  "workspace.live",
  "workspace.repos",
  "workspace.extensions",
  "workspace.theme",
  "workspace.appearance",
  "workspace.skills",
]);

/** The screen a Settings page is, on Usage data's list: none for a page that is not told. */
export const screenOf = (page: string): UsageDataScreen | undefined =>
  TOLD_PAGES.has(page) ? "settings" : undefined;
