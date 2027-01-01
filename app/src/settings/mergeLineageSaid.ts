// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { PolicyState } from "../bindings";

/** What the row lets a chat do, and what purlis does not check. The sentence on giving goes with
 *  the command that brings it (#10674). */
export const MERGE_LINEAGE_HELP =
  "Let a chat merge requests from further down: the tasks its tasks started. It may also give a task's branch to another task, which may then push to it. Another chat must check each request first. You are not asked; each merge shows in Updates. purlis checks the vouch, not CI. Giving a branch arrives in a later build.";

export const FROM_THEIR_NEXT_CALL = "Chats already running follow from their next call.";

/** The rows that wait for the person's Accept before merges go through: a looser `guards.merge`,
 *  or its first opt-in (the core's `MERGE_ROUTE_ROW`). */
const MERGES_WAIT = ["guards.merge", "merges through the forge route"];

/**
 * **Where the key stands, in one sentence**: `written` is what the file on disk says, `state`
 * what `HEAD` says and what is in force. On is never said alone while something else holds the
 * merges it is for: what holds every merge first, then what narrows them.
 */
export function mergeLineageSaid(state: PolicyState, written: boolean): string {
  if (written !== (state.merge_lineage !== "off"))
    return "Written. It applies once the project is saved.";
  if (state.merge_lineage === "off")
    return "A chat merges only its own requests and those of tasks it started itself. To be asked before every merge, set `guards.merge` to `enforce`.";
  if (state.merge_lineage === "waiting") return "Saved. Accept it below.";
  if (state.locked.includes("guards.merge"))
    return "On, but merges are held here: an administrator's lock enforces `guards.merge`.";
  if (!state.merges_accepted)
    return state.waiting.some((row) => MERGES_WAIT.includes(row.family))
      ? "On, but merges are held here until you accept the change to `guards.merge` below."
      : "On, but merges are held here: `guards.merge` is `enforce` in this project.";
  if (state.lineage_locked)
    return "On, but only a chat's own requests merge here: an administrator's lock denies `[policy] lineage`.";
  if (!state.lineage_allowed)
    return "On, but only a chat's own requests merge here: `[policy] lineage` is denied.";
  return "On.";
}

/** What turning the key off leaves in the merge queue. */
export const queuedSaid = (count: number): string =>
  count === 1
    ? "1 request is already in a merge queue and will still merge."
    : `${count} requests are already in a merge queue and will still merge.`;
