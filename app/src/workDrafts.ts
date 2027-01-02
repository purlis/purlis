// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A work item's edit not saved yet, kept outside the Work view**, as a memory's draft is
 * (`memories.ts`): a view is drawn only while its tab is in front, and its pane only while the
 * list holds the item, so neither may hold the only copy of what a person typed. Kept in memory
 * for as long as the window is, and written nowhere.
 *
 * One edit for each project, workspace and item. Save and Cancel end it.
 */
import { useSyncExternalStore } from "react";
import type { WorkItemDetail, WorkItemFields, WorkMilestoneChoice, WorkRow } from "./bindings";
import { draftOf, labelsTyped, type WorkDraft } from "./workRows";

type HeldEdit = {
  /** The row and the item as last drawn: what the pane draws from while neither can be read. */
  row: WorkRow;
  read: WorkItemDetail;
  draft: WorkDraft;
  /** What each field of `draft` was typed over: a field equal to it is one nobody changed. */
  from: WorkDraft;
  /** The milestone's title `from.milestone` was taken from. */
  milestone: string | null;
  saving: boolean;
  /** Why the last save was refused. */
  trouble?: string;
};

let edits: ReadonlyMap<string, HeldEdit> = new Map();
const listeners = new Set<() => void>();

export function workDraftId(plane: string, workspace: string, item: string): string {
  return `${plane}\u0000${workspace}\u0000${item}`;
}

/** Sets, or with `undefined` ends, the edit `id`. */
export function setWorkDraft(id: string, edit: HeldEdit | undefined): void {
  const next = new Map(edits);
  if (edit === undefined) next.delete(id);
  else next.set(id, edit);
  edits = next;
  for (const listener of listeners) listener();
}

/** Changes the edit `id`, if it is still held. */
export function updateWorkDraft(id: string, to: Partial<HeldEdit>): void {
  const edit = edits.get(id);
  if (edit !== undefined) setWorkDraft(id, { ...edit, ...to });
}

/** Every edit held, drawn again whenever one changes. */
export function useWorkDrafts(): ReadonlyMap<string, HeldEdit> {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => edits,
  );
}

/** The edit held as `id`, read without React. */
export function workDraft(id: string): HeldEdit | undefined {
  return edits.get(id);
}

/** Forgets every edit. For tests. */
export function forgetWorkDrafts(): void {
  edits = new Map();
  for (const listener of listeners) listener();
}

const FIELDS = ["body", "labels", "milestone"] as const;

/** Whether the person changed any field. */
export function touched(edit: HeldEdit): boolean {
  return FIELDS.some((field) => edit.draft[field] !== edit.from[field]);
}

/**
 * **The form's fields**: what the person typed, and `item` as it is now in every field they did
 * not change, so a Save never sends back an old value somebody else has since replaced.
 */
export function fieldsOf(
  edit: HeldEdit,
  item: WorkItemFields,
  milestones: readonly WorkMilestoneChoice[],
): WorkDraft {
  const now = draftOf(item, milestones);
  const of = (field: keyof WorkDraft) =>
    edit.draft[field] === edit.from[field] ? now[field] : edit.draft[field];
  return { body: of("body"), labels: of("labels"), milestone: of("milestone") };
}

/** `edit` with `field` typed as `value`, over `item` as the form drew it. */
export function typed(
  edit: HeldEdit,
  item: WorkItemFields,
  milestones: readonly WorkMilestoneChoice[],
  field: keyof WorkDraft,
  value: string,
): HeldEdit {
  const untouched = edit.draft[field] === edit.from[field];
  const now = draftOf(item, milestones);
  return {
    ...edit,
    draft: { ...edit.draft, [field]: value },
    from: untouched ? { ...edit.from, [field]: now[field] } : edit.from,
    milestone: untouched && field === "milestone" ? item.milestone : edit.milestone,
  };
}

const sameLabels = (a: string, b: readonly string[]) =>
  labelsTyped(a).join("\u0000") === b.join("\u0000");

/** The fields both the person and somebody else changed since the edit started. */
export function changedElsewhere(edit: HeldEdit, item: WorkItemFields): (keyof WorkDraft)[] {
  const { draft, from } = edit;
  return FIELDS.filter((field) => {
    if (draft[field] === from[field]) return false;
    if (field === "body") return item.body !== from.body && item.body !== draft.body;
    if (field === "labels")
      return !sameLabels(from.labels, item.labels) && !sameLabels(draft.labels, item.labels);
    return item.milestone !== edit.milestone;
  });
}

/** `edit` once the person has seen what `item` holds now: their fields stay as typed. */
export function seen(
  edit: HeldEdit,
  item: WorkItemFields,
  milestones: readonly WorkMilestoneChoice[],
): HeldEdit {
  return { ...edit, from: draftOf(item, milestones), milestone: item.milestone };
}
