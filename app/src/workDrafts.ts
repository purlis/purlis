// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A work item's edit not saved yet, kept outside the Work view**, as a memory's draft is
 * (`memories.ts`): a view is drawn only while its tab is in front, and its pane only while the
 * list holds the item, so neither may hold the only copy of what a person typed. Kept in memory
 * for as long as the window is, and written nowhere.
 *
 * One edit for each project, workspace and item. Cancel ends it, and so does a save, but for
 * the fields that save could not send.
 */
import { useSyncExternalStore } from "react";
import type {
  WorkItemDetail,
  WorkItemFields,
  WorkMay,
  WorkMilestoneChoice,
  WorkRow,
} from "./bindings";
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
  /** The save on its way, by its number: only its answer acts on this edit. */
  saving?: number;
  /** Why the last save was refused. */
  trouble?: string;
};

let edits: ReadonlyMap<string, HeldEdit> = new Map();
/**
 * What a save answered, until the item is read again after it: a pane drawn meanwhile may hold a
 * read that was asked before the write landed.
 */
let answers: ReadonlyMap<string, WorkItemFields> = new Map();
let sends = 0;
const listeners = new Set<() => void>();

function told(): void {
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

export function workDraftId(plane: string, workspace: string, item: string): string {
  return `${plane}\u0000${workspace}\u0000${item}`;
}

/** Sets, or with `undefined` ends, the edit `id`. */
export function setWorkDraft(id: string, edit: HeldEdit | undefined): void {
  const next = new Map(edits);
  if (edit === undefined) next.delete(id);
  else next.set(id, edit);
  edits = next;
  told();
}

/** Changes the edit `id`, if it is still held. */
export function updateWorkDraft(id: string, to: Partial<HeldEdit>): void {
  const edit = edits.get(id);
  if (edit !== undefined) setWorkDraft(id, { ...edit, ...to });
}

/** Every edit held, drawn again whenever one changes. */
export function useWorkDrafts(): ReadonlyMap<string, HeldEdit> {
  return useSyncExternalStore(subscribe, () => edits);
}

/** The edit held as `id`, read without React. */
export function workDraft(id: string): HeldEdit | undefined {
  return edits.get(id);
}

/** What the last save of `id` answered, where the item has not been read since. */
export function savedOf(id: string): WorkItemFields | undefined {
  return answers.get(id);
}

/** {@link savedOf}, drawn again when it changes. */
export function useSaved(id: string): WorkItemFields | undefined {
  return useSyncExternalStore(subscribe, () => answers.get(id));
}

function setSaved(id: string, item: WorkItemFields | undefined): void {
  const next = new Map(answers);
  if (item === undefined) next.delete(id);
  else next.set(id, item);
  answers = next;
  told();
}

/** The item was read after the save that answered `item`: the read says it now. */
export function forgetSaved(id: string, item: WorkItemFields): void {
  if (answers.get(id) === item) setSaved(id, undefined);
}

/** Forgets every edit and answer. For tests. */
export function forgetWorkDrafts(): void {
  edits = new Map();
  answers = new Map();
  told();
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

/** `edit` with each field of `fields` taken from `now`: nobody's change any more. */
function taken(
  edit: HeldEdit,
  now: WorkDraft,
  fields: readonly (keyof WorkDraft)[],
  title: string | null,
): HeldEdit {
  const draft = { ...edit.draft };
  const from = { ...edit.from };
  for (const field of fields) draft[field] = from[field] = now[field];
  return { ...edit, draft, from, milestone: fields.includes("milestone") ? title : edit.milestone };
}

const untouchedOf = (edit: HeldEdit) =>
  FIELDS.filter((field) => edit.draft[field] === edit.from[field]);

/**
 * `edit` once the person has seen what `item` holds now: their fields stay as typed, over what is
 * there now, and every other field is the item's.
 */
export function seen(
  edit: HeldEdit,
  item: WorkItemFields,
  milestones: readonly WorkMilestoneChoice[],
): HeldEdit {
  const now = draftOf(item, milestones);
  const next = taken(edit, now, untouchedOf(edit), item.milestone);
  return { ...next, from: now, milestone: item.milestone };
}

/** The fields changed that `may` no longer lets a save send. */
export function unsentOf(
  edit: HeldEdit,
  item: WorkItemFields,
  milestones: readonly WorkMilestoneChoice[],
  may: WorkMay,
): (keyof WorkDraft)[] {
  return FIELDS.filter((field) => {
    const typedIn = edit.draft[field];
    if (may[field] || typedIn === edit.from[field]) return false;
    if (field === "body") return typedIn !== item.body;
    if (field === "labels") return !sameLabels(typedIn, item.labels);
    return typedIn !== draftOf(item, milestones).milestone;
  });
}

/** Lets go of `fields`: the edit ends where nothing else in it was changed. */
export function dropFields(
  id: string,
  fields: readonly (keyof WorkDraft)[],
  item: WorkItemFields,
  milestones: readonly WorkMilestoneChoice[],
): void {
  const edit = edits.get(id);
  if (edit === undefined) return;
  const next = taken(edit, draftOf(item, milestones), fields, item.milestone);
  setWorkDraft(id, touched(next) ? next : undefined);
}

/**
 * **The edit `id` is on its way to the forge**, without its `unsent` fields. What the forge
 * answers goes here, whether or not a pane is still drawn, and acts only on the edit that sent
 * it. `undefined` where no edit is held.
 */
export function sendWorkDraft(id: string, unsent: readonly (keyof WorkDraft)[] = []) {
  const held = edits.get(id);
  if (held === undefined) return undefined;
  const sent = ++sends;
  setWorkDraft(id, { ...held, saving: sent, trouble: undefined });
  const mine = () => {
    const edit = edits.get(id);
    return edit?.saving === sent ? edit : undefined;
  };
  return {
    saved(item: WorkItemFields, milestones: readonly WorkMilestoneChoice[]): void {
      setSaved(id, item);
      const edit = mine();
      if (edit === undefined) return;
      if (unsent.length === 0) return setWorkDraft(id, undefined);
      const done = FIELDS.filter((field) => !unsent.includes(field));
      const next = taken(edit, draftOf(item, milestones), done, item.milestone);
      // What the form draws while the item can't be read is what was just saved.
      setWorkDraft(id, { ...next, read: { ...next.read, item }, saving: undefined });
    },
    refused(why: string): void {
      const edit = mine();
      if (edit !== undefined) setWorkDraft(id, { ...edit, saving: undefined, trouble: why });
    },
  };
}
