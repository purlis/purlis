// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The narrowed head's words** (N2.1 #8179; design UI.6, UI.8; R-380, R-438, R-439, R-440's later
 * part): the pure half of `ExplorerHead`, word for word from the spec's Window copy rows.
 */

import { commitsSaid } from "./Cockpit";

/** What the Explorer is narrowed to: a branch folder, or a repo's own folder. */
export type HeadKind = "branch" | "folder";

/** **The title**: "Only <name>" (R-380). */
export const onlySaid = (name: string) => `${ONLY} ${name}`;

/** The word the title row draws before the name, which is cut apart from it. */
export const ONLY = "Only";

/** **The head's own name** (R-438): "Only <name>, <repo>" for a branch, "Only <name>" for a
 *  repo's own folder, whose name is its repo. */
export const headNamed = (name: string, repo: string, kind: HeadKind) =>
  kind === "folder" ? onlySaid(name) : `${onlySaid(name)}, ${repo}`;

/** **The title's accessible name**: "Explorer: only <name>, <repo>" (R-438); a repo's own folder,
 *  whose name is its repo, says it once. */
export const titleNamed = (name: string, repo: string) =>
  name === repo ? `Explorer: only ${name}` : `Explorer: only ${name}, ${repo}`;

/**
 * **The chat count** (R-439): "N chats in this branch", "1 chat in this branch", or "… in this
 * folder" for a repo's own folder, never "in this branch" there. Nothing for none: the head keeps
 * its room, so the title is cut the same with and without it.
 */
export function chatCountSaid(count: number, kind: HeadKind): string | undefined {
  if (count <= 0) return undefined;
  return `${count} ${count === 1 ? "chat" : "chats"} in this ${kind}`;
}

/** What line two is made of, each part as far as it is read. */
export interface Facts {
  repo: string;
  kind: HeadKind;
  /** How far a branch is from its base, `null` where none is recorded; a repo's own folder
   *  says none. */
  apart?: { ahead: number; behind: number; base: string | null };
  /** The branch a repo's own folder has checked out. */
  on?: string;
  /** How many files it changed. */
  changes?: number;
}

/**
 * **Line two's facts** (R-381, R-440's later part): "<repo> · ↑N ↓N · N changes", and a repo's own
 * folder "<repo> · on main · N changes". A count past the core's cap is "10,000+" (#1152), and a
 * branch with no base says so. A part not read yet is left out, never guessed.
 */
export function factsSaid({ repo, kind, apart, on, changes }: Facts): string {
  const parts = [repo];
  if (kind === "folder") {
    if (on !== undefined && on !== "") parts.push(`on ${on}`);
  } else if (apart !== undefined)
    parts.push(
      apart.base === null
        ? "No base recorded"
        : `↑${commitsSaid(apart.ahead)} ↓${commitsSaid(apart.behind)}`,
    );
  if (changes !== undefined) parts.push(`${changes} ${changes === 1 ? "change" : "changes"}`);
  return parts.join(" · ");
}
