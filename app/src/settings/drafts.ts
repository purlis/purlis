// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Raw drafts, kept by the window** (#10005, spec #9987 § Drafts): what is typed into Edit as
 * TOML (a project's `charter.toml` or `charter.local.toml`) or Edit as JSON (a workspace's
 * `workspace.json`), by project and file, out of Settings' own state. So a draft survives Done,
 * a retarget that draws Settings afresh, and Back, and is there again when its file is opened.
 *
 * **A draft not saved is unsaved work** (`unsavedWork.ts`), registered under {@link DRAFT_KIND}
 * while its text differs from the text it began from:
 *
 * - a quit and its project's close ask about it, and a workspace's removal about that
 *   workspace's draft (its `workspace` is set);
 * - a project's move to another window carries it (`handOver`, and the taker below);
 * - its save writes through the core's own check, as Settings' Save does, from wherever it is
 *   asked: Settings need not be shown;
 * - its check answers `"moved"` when the file changed on disk since the draft began, so the
 *   question offers only Keep editing and Discard and leave, and Settings' own "Keep my edit /
 *   Discard" is where the person chooses;
 * - Keep editing opens Settings at its editor;
 * - it follows its workspace through a rename, and goes with a workspace removed outside the
 *   window, which the window then says ({@link draftsFollow}).
 *
 * **Kept in memory only**, as the registry is: a relaunch starts afresh.
 */
import { useMemo, useSyncExternalStore } from "react";
import { commands } from "../bindings";
import { keepUnsaved, takesHandedWork, type UnsavedWork } from "../unsavedWork";
import { readAgainWhereShown } from "./driver";
import type { RawDraft } from "./RawToml";
import { showSettings } from "./show";

/** **Which file a draft is of**: a project's own two, or a workspace's manifest. */
export type DraftOf =
  | { plane: string; file: "shared" | "local" }
  | { plane: string; file: "workspace"; workspace: string };

/** The kind a draft registers as unsaved work under, and is carried to another window by. */
export const DRAFT_KIND = "settings-draft";

/** One draft as the window keeps it: its file, the file's name, and the draft. */
type Kept = { of: DraftOf; name: string; draft: RawDraft };

/** What a draft carries to another window. */
type Handed = Kept;

const kept = new Map<string, Kept>();
const listeners = new Set<() => void>();

/** One key per file: the project, the file, and the workspace for a manifest. */
function keyOf(of: DraftOf): string {
  return of.file === "workspace"
    ? `${of.plane}\u0000workspace\u0000${of.workspace}`
    : `${of.plane}\u0000${of.file}`;
}

/** The text a draft began from, as the editor compares it. */
const beganFrom = (draft: RawDraft) => draft.base ?? "";

/** **Whether `draft` holds work not saved**: its text is not what it began from. */
export function unsavedDraft(draft: RawDraft | undefined): boolean {
  return draft !== undefined && draft.text !== beganFrom(draft);
}

/** The driver's target a draft's file is read by (`driver.ts`). */
const targetOf = (of: DraftOf) =>
  of.file === "workspace" ? `${of.plane}\u0000${of.workspace}` : of.plane;

/** What the question calls a draft: its file, and the workspace a manifest is of. */
const calledOf = ({ of, name }: Kept) =>
  of.file === "workspace" ? `${name} of ${of.workspace}` : name;

/** **Writes `text` over `of`, made against `base`**: why nothing was written, or `undefined`. */
async function written(
  of: DraftOf,
  base: string | null,
  text: string,
): Promise<readonly string[] | undefined> {
  const said =
    of.file === "workspace"
      ? await commands.saveWorkspaceSettings(of.plane, of.workspace, base, { kind: "raw", text })
      : await commands.saveProjectSettings(of.plane, of.file, base, { kind: "raw", text });
  if (said.status === "error") return [said.error];
  return said.data.kind === "refused" ? said.data.reasons : undefined;
}

/** **The text of `of` on disk now**: `null` for a file not there, `undefined` unread. */
async function onDisk(of: DraftOf): Promise<string | null | undefined> {
  if (of.file === "workspace") {
    const said = await commands.workspaceSettings(of.plane, of.workspace);
    if (said.status === "error") return undefined;
    return said.data.exists ? said.data.text : null;
  }
  const said = await commands.projectSettings(of.plane);
  if (said.status === "error") return undefined;
  const file = said.data[of.file];
  return file.exists ? file.text : null;
}

/** **Settings at `of`'s editor**: its level, its target, and the file open. */
export function showDraftEditor(of: DraftOf): void {
  asksMade += 1;
  const at = asksMade;
  askNow = { key: keyOf(of), at };
  // Where Settings shows no such editor (its workspace gone, its project not in this window), the
  // ask is let go of, or it would open the editor at some later, unasked time.
  setTimeout(() => {
    if (askNow?.at === at) editorOpened();
  }, ASK_PATIENCE);
  showSettings(
    of.file === "workspace"
      ? { level: "workspace", plane: of.plane, workspace: of.workspace }
      : { level: "project", plane: of.plane },
  );
  told();
}

/** The work the draft `one` is, as the registry holds it. */
function workOf(one: Kept): UnsavedWork {
  const { of, draft } = one;
  return {
    key: `${DRAFT_KIND}\u0000${keyOf(of)}`,
    plane: of.plane,
    workspace: of.file === "workspace" ? of.workspace : undefined,
    name: calledOf(one),
    kind: DRAFT_KIND,
    handOver: (): Handed => one,
    save: async () => {
      const why = await written(of, draft.base, draft.text).catch((err: unknown) => [String(err)]);
      // What shows the file now reads it again, as a save from Settings leaves it.
      readAgainWhereShown(targetOf(of));
      if (why === undefined) {
        setDraft(of, one.name, (now) => (now?.text === draft.text ? undefined : now));
        return undefined;
      }
      setDraft(of, one.name, (now) => now && { ...now, refused: why });
      return why.join(" ");
    },
    discard: () => setDraft(of, one.name, undefined),
    check: async () => {
      const now = await onDisk(of).catch(() => undefined);
      return now === undefined || now === draft.base ? true : "moved";
    },
    keep: () => showDraftEditor(of),
  };
}

/** Every draft as it is this moment: a new list on every change, the same one between. */
let now: readonly Kept[] = [];

function told(): void {
  now = [...kept.values()];
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/**
 * **Sets the draft of `of`**, whose file is called `name`, or works it out from the draft as it
 * now is; `undefined` lets it go. Registered as unsaved work while it holds any.
 */
export function setDraft(
  of: DraftOf,
  name: string,
  to: RawDraft | undefined | ((was: RawDraft | undefined) => RawDraft | undefined),
): void {
  const key = keyOf(of);
  const was = kept.get(key)?.draft;
  const next = typeof to === "function" ? to(was) : to;
  if (next === was) return;
  const one = next === undefined ? undefined : { of, name, draft: next };
  if (one === undefined) kept.delete(key);
  else kept.set(key, one);
  keepUnsaved(
    `${DRAFT_KIND}\u0000${key}`,
    one !== undefined && unsavedDraft(one.draft) ? workOf(one) : undefined,
  );
  told();
}

/**
 * **Workspace `from` of `plane` is called `to` now**: its draft, the unsaved work it is, and an
 * ask for its editor go by the new name, so its save writes there.
 */
export function renameDraftWorkspace(plane: string, from: string, to: string): void {
  const was: DraftOf = { plane, file: "workspace", workspace: from };
  const is: DraftOf = { plane, file: "workspace", workspace: to };
  const one = kept.get(keyOf(was));
  if (askNow?.key === keyOf(was)) askNow = { ...askNow, key: keyOf(is) };
  if (one === undefined) return;
  // The new name first, so the work is never missing from the registry between the two.
  setDraft(is, one.name, one.draft);
  setDraft(was, one.name, undefined);
}

/**
 * **The rename between two readings of a project's workspaces**, if it is one (#10004): exactly
 * one went and exactly one other came. The window is told of no rename, so anything else is read
 * as a removal, never guessed at.
 */
export function renameIn(
  before: readonly string[],
  after: readonly string[],
): { from: string; to: string } | undefined {
  const came = after.filter((one) => !before.includes(one));
  const went = before.filter((one) => !after.includes(one));
  return came.length === 1 && went.length === 1 ? { from: went[0], to: came[0] } : undefined;
}

/**
 * **`plane`'s workspaces were `before` and are `after`**: the drafts of those gone follow a
 * rename, or are let go of with a removal, whose file no save can write any more. Answers each
 * removed workspace whose draft held work not saved, for the window to say.
 */
export function draftsFollow(
  plane: string,
  before: readonly string[],
  after: readonly string[],
): readonly string[] {
  const renamed = renameIn(before, after);
  if (renamed !== undefined) {
    renameDraftWorkspace(plane, renamed.from, renamed.to);
    return [];
  }
  return before.filter((workspace) => {
    if (after.includes(workspace)) return false;
    const of: DraftOf = { plane, file: "workspace", workspace };
    const one = kept.get(keyOf(of));
    if (one === undefined) return false;
    setDraft(of, one.name, undefined);
    return unsavedDraft(one.draft);
  });
}

/** Every draft, drawn again as they change. */
function useKept(): readonly Kept[] {
  return useSyncExternalStore(subscribe, () => now);
}

/** **The draft of `of`**, drawn again as it changes. */
export function useDraft(of: DraftOf | undefined): RawDraft | undefined {
  const key = of === undefined ? undefined : keyOf(of);
  return useKept().find((one) => keyOf(one.of) === key)?.draft;
}

/** **The files with a draft not saved**, each by its {@link DraftOf}, drawn again as they
 *  change: what the draft mark is drawn from. */
export function useUnsavedDrafts(): readonly DraftOf[] {
  const all = useKept();
  return useMemo(() => all.filter((one) => unsavedDraft(one.draft)).map((one) => one.of), [all]);
}

/** How long an ask for an editor waits for Settings to show it: past the entry gate's own wait
 *  (`entering.ts`) and a level's reading. */
const ASK_PATIENCE = 5_000;
/** How many times an editor was asked for, so each ask is told from the last. */
let asksMade = 0;
/** **The editor Keep editing asked for**, by its draft's key, until Settings opened it: the
 *  same object until it changes, as {@link useEditorAsked} reads it. */
let askNow: EditorAsk | undefined;

/** One ask for a draft's editor: its draft's key, and which ask it is. */
export type EditorAsk = { key: string; at: number };

/** **Whether `a` and `b` are the same file's draft.** */
export function sameDraft(a: DraftOf, b: DraftOf): boolean {
  return keyOf(a) === keyOf(b);
}

/**
 * **The editor Keep editing asked for**, by its draft's key, until it is opened
 * ({@link editorOpened}): Settings opens it as it is drawn at that file's level.
 */
export function useEditorAsked(): EditorAsk | undefined {
  return useSyncExternalStore(subscribe, () => askNow);
}

/** Whether `ask` is for the editor of `of`. */
export const askedFor = (ask: EditorAsk, of: DraftOf) => ask.key === keyOf(of);

/** **The editor asked for is open**: the ask opens nothing again. */
export function editorOpened(): void {
  if (askNow === undefined) return;
  askNow = undefined;
  told();
}

/** **Every draft let go of**, and what asked for an editor: for tests. */
export function forgetDrafts(): void {
  for (const { of, name } of [...kept.values()]) setDraft(of, name, undefined);
  askNow = undefined;
  told();
}

// A draft carried here from another window is kept here again, as it was (#4028).
takesHandedWork(DRAFT_KIND, (_key, data) => {
  const { of, name, draft } = data as Handed;
  setDraft(of, name, draft);
});
