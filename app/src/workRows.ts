// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type {
  ForgeKind,
  WorkChat,
  WorkGroup,
  WorkItemChange,
  WorkItemFields,
  WorkMay,
  WorkMilestoneChoice,
  WorkModel,
  WorkRow,
  WorkVisibility,
} from "./bindings";

/**
 * **What the Work view says of its model** (W6, #737; `WorkView.tsx`): the rows of one state,
 * how many of how many it shows, and each row's words. Pure, so the view, its stories and its
 * tests read one copy.
 */

/** Which of the two lists the view shows: the open items or the closed ones. */
export type WorkShown = "open" | "closed";

/** The rows of `shown`'s state, in the model's order (the latest changed first). */
export function rowsShown(model: WorkModel, shown: WorkShown): WorkRow[] {
  return model.rows.filter((row) => row.state === shown);
}

/**
 * **What the view groups the items by** (W7, #737): nothing (the list), their state (the board's
 * Open and Closed columns) or their milestone (a group per milestone, with its progress). The
 * groups are the model's (`board.rs`); the view only draws them.
 */
export type WorkGroupBy = "none" | "state" | "milestone";

/** The model's groups on `by`: none for the list. */
export function groupsOf(model: WorkModel, by: WorkGroupBy): WorkGroup[] {
  if (by === "none") return [];
  return by === "state" ? model.groups.state : model.groups.milestone;
}

/** **The model's rows by key**: built once per model, and read by each of its groups. */
export function rowsByKey(model: WorkModel): ReadonlyMap<string, WorkRow> {
  return new Map(model.rows.map((row) => [row.key, row]));
}

/** The rows of `group`, in its order, from the model's rows by key ({@link rowsByKey}). */
export function groupRows(byKey: ReadonlyMap<string, WorkRow>, group: WorkGroup): WorkRow[] {
  return group.rows.flatMap((key) => byKey.get(key) ?? []);
}

/** A milestone's progress in words: "2 of 3 closed". */
export function progressSaid(group: WorkGroup): string {
  return `${group.closed} of ${group.total} closed`;
}

/** **A group's count, said** where its badge draws a bare number: "3 items", "1 item". */
export function groupCountSaid(group: WorkGroup): string {
  return group.total === 1 ? "1 item" : `${group.total} items`;
}

/** A repo as the person names it, from its place: `github:github.com/acme/api` is `acme/api`. */
function repoNamed(place: string): string {
  const at = place.indexOf("/", place.indexOf(":") + 1);
  return at < 0 ? place : place.slice(at + 1);
}

/**
 * **The repos a milestone spans**, where its title is shared by more than one and their
 * milestones are drawn as one group: "In acme/api and team/app". None for a group in one repo.
 */
export function groupReposSaid(group: WorkGroup): string | undefined {
  if (group.repos.length < 2) return undefined;
  const names = group.repos.map(repoNamed);
  const last = names.pop();
  return `In ${names.join(", ")} and ${last}`;
}

/** A group's name with its due day where it has one: "1.0, due 2026-12-31". */
export function groupSaid(group: WorkGroup): string {
  return group.due === null ? group.title : `${group.title}, due ${group.due}`;
}

/**
 * **"200 of 431"**, where the model's cap left some of the items purlis holds of `group` out of its
 * rows. Items the forge counts that purlis does not hold are not rows it could show.
 */
export function groupCappedSaid(group: WorkGroup): string | undefined {
  return group.rows.length < group.held ? `${group.rows.length} of ${group.held}` : undefined;
}

/**
 * **What a group with no row says**: that it holds no item, or, where it holds some but none is
 * among the rows the model's cap kept (a milestone whose items are all closed and older than the
 * latest 200), that none of them is shown.
 */
export function groupNoneSaid(group: WorkGroup): string {
  return group.held === 0
    ? `No items in ${group.title}`
    : "None of its items is among the latest 200 shown";
}

/** How many items of `shown`'s state there are, before the model's cap. */
export function totalOf(model: WorkModel, shown: WorkShown): number {
  return shown === "open" ? model.open_total : model.closed_total;
}

/**
 * **"200 of 431"**, where the model left some of `shown`'s items out (its cap is 200 of each
 * state): `undefined` where it holds them all.
 */
export function cappedSaid(model: WorkModel, shown: WorkShown): string | undefined {
  const drawn = rowsShown(model, shown).length;
  const total = totalOf(model, shown);
  return drawn < total ? `${drawn} of ${total}` : undefined;
}

/** A repo as its people name it: `acme/api` for `github:github.com/acme/api`. */
export function repoSaid(repo: string): string {
  const place = repo.slice(repo.indexOf(":") + 1);
  const path = place.indexOf("/");
  return path === -1 ? place : place.slice(path + 1);
}

/** An item as its people name it: `acme/api#12`, or a GitLab epic's `team&5`. */
export function keySaid(row: WorkRow): string {
  return row.key.startsWith(row.repo)
    ? `${repoSaid(row.repo)}${row.key.slice(row.repo.length)}`
    : row.key;
}

/**
 * **Who can read an item's repo, in a word**, as the forge said it (`null` before the fill read
 * the repo). Unknown is said as unknown: it is never drawn as private, nor as public.
 */
export function visibilitySaid(visibility: WorkVisibility | null): string {
  return visibility ?? "visibility unknown";
}

/** A milestone, with its due day where it has one. */
export function milestoneSaid(row: WorkRow): string {
  const milestone = row.milestone;
  if (milestone === null) return "";
  return milestone.due === null ? milestone.title : `${milestone.title}, due ${milestone.due}`;
}

/** When the forge last changed an item: its day, as the forge's clock says it (UTC). */
export function updatedSaid(stamp: string): string {
  return /^\d{4}-\d{2}-\d{2}/.exec(stamp)?.[0] ?? stamp;
}

/** A linked chat's name: its own where this app has it open. */
export function chatSaid(chat: WorkChat): string {
  if (chat.name === null) return "a chat not open here";
  return chat.branch === null ? chat.name : `${chat.name} (${chat.branch})`;
}

/** Whether a press on a linked chat can bring it to the front: it is open in this app. */
export function chatShows(chat: WorkChat): chat is WorkChat & { session: number } {
  return chat.open && chat.session !== null;
}

/**
 * **Whether a chat can be started on an item** (W15, #739): an open issue. An epic has no request
 * to close it, and a closed item has no work left to start.
 */
export function startable(row: WorkRow): boolean {
  return row.kind === "issue" && row.state === "open";
}

/** One state a linked chat's card shows (W15), as the model says it. */
export type ChatStateShown = "running" | "needs-you" | "request" | "ci-red";

/**
 * **A linked chat's live state, in words** (W15, #739): each state the model says it is in, in
 * the order the card draws them: needs you first, as the one that waits on the person. Each is
 * said in its forge's words (W17a, #740): a pull request and its CI on GitHub (`PR #41 open`,
 * `CI failing`), a merge request by its iid and its pipeline on GitLab (`MR !7 open`,
 * `Pipeline failed`).
 */
export function chatStatesSaid(
  chat: WorkChat,
  forge: ForgeKind,
): { state: ChatStateShown; said: string }[] {
  const states: { state: ChatStateShown; said: string }[] = [];
  if (chat.needs_you) states.push({ state: "needs-you", said: "Needs you" });
  if (chat.running) states.push({ state: "running", said: "Running" });
  if (chat.request !== null)
    states.push({
      state: "request",
      said: forge === "gitlab" ? `MR !${chat.request} open` : `PR #${chat.request} open`,
    });
  if (chat.ci_red)
    states.push({ state: "ci-red", said: forge === "gitlab" ? "Pipeline failed" : "CI failing" });
  return states;
}

/** The repos the forge hasn't answered for yet, in a sentence; `undefined` where there are none. */
export function unreadSaid(unread: readonly string[]): string | undefined {
  if (unread.length === 0) return undefined;
  const names = unread.map(repoSaid);
  const list =
    names.length === 1
      ? names[0]
      : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
  return `Not read from the forge yet: ${list}. Their items are listed once purlis has read them.`;
}

/** What the view says when there is nothing to list at all. */
export function emptySaid(model: WorkModel): { headline: string; body: string } {
  if (model.unread.length > 0)
    return {
      headline: "Not read from the forge yet",
      body: "purlis reads each repo's issues from its forge in the background, more often while this view is open. They're listed here once it has.",
    };
  return {
    headline: "No issues in this workspace's repos",
    body: "The forge listed none for its repos, or none of its repos is on GitHub or GitLab.",
  };
}

// ---- The detail pane (W12, #738) ----------------------------------------------------------

/** Whether the person may change anything of an item from its pane: a control offered at all. */
export function editable(may: WorkMay): boolean {
  return may.body || may.labels || may.milestone;
}

/**
 * **What the pane's edit holds**, as typed: the description, the labels as one line of names
 * separated by commas, and the milestone chosen (its number, `""` for none, or {@link KEPT} while
 * the item stays in a milestone the list of open ones does not offer: a closed one, or one past
 * the pages read).
 */
export type WorkDraft = { body: string; labels: string; milestone: string };

/** The milestone choice that keeps the item where it is: one not among the open ones listed. */
export const KEPT = "kept";

/** The pane's edit as it starts: the item as the forge last answered it. */
export function draftOf(
  item: WorkItemFields,
  milestones: readonly WorkMilestoneChoice[],
): WorkDraft {
  const listed = milestones.find((m) => m.title === item.milestone);
  return {
    body: item.body,
    labels: item.labels.join(", "),
    milestone: item.milestone === null ? "" : listed === undefined ? KEPT : String(listed.number),
  };
}

/** Labels typed as one line: each name trimmed, the empty ones dropped, each once. */
export function labelsTyped(line: string): string[] {
  const kept: string[] = [];
  for (const name of line.split(",").map((one) => one.trim()))
    if (name !== "" && !kept.includes(name)) kept.push(name);
  return kept;
}

/**
 * **The change Save sends**: each field the person changed from `item` and `may` change, and
 * nothing else; `undefined` where nothing changed, so Save has nothing to send.
 */
export function changeOf(
  draft: WorkDraft,
  item: WorkItemFields,
  milestones: readonly WorkMilestoneChoice[],
  may: WorkMay,
): WorkItemChange | undefined {
  const change: WorkItemChange = { body: null, labels: null, milestone: null };
  if (may.body && draft.body !== item.body) change.body = draft.body;
  const labels = labelsTyped(draft.labels);
  if (may.labels && labels.join("\u0000") !== item.labels.join("\u0000")) change.labels = labels;
  if (
    may.milestone &&
    draft.milestone !== draftOf(item, milestones).milestone &&
    draft.milestone !== KEPT
  )
    change.milestone = { number: draft.milestone === "" ? null : Number(draft.milestone) };
  return change.body === null && change.labels === null && change.milestone === null
    ? undefined
    : change;
}
