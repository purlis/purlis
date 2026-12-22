// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A project's mark for what isn't saved in it** (charter-app#302, #10005): one dot on its rail
 * icon and its project switcher's row, for its uncommitted files, a Settings draft not saved
 * (`settings/drafts.ts`), or both. Its words, said to a screen reader, name which; its tooltip
 * line is what the Saving tab would say of its files, with the draft after it.
 */

/** What a project or a raw file with a draft not saved says of it. */
export const DRAFT_NOT_SAVED = "a settings draft not saved";

/** **The mark, as the rail and the switcher draw it.** */
export type UnsavedMark = {
  /** A save of its files that cannot go on: the dot in the failed colour. */
  blocked: boolean;
  /** Its tooltip's second line. */
  says: string;
  /** What a screen reader hears: "uncommitted files", "a settings draft not saved" or both. */
  words: string;
};

/**
 * **The mark for `files`**, what the Saving tab says of a project's files where any wait to be
 * saved (`SavingView.unsavedOf`), **and `draft`**, whether a Settings draft of it is not saved:
 * `undefined` where neither.
 */
export function unsavedMark(
  files: { blocked: boolean; says: string } | undefined,
  draft: boolean,
): UnsavedMark | undefined {
  if (files === undefined && !draft) return undefined;
  const filesSaid =
    files === undefined ? undefined : files.blocked ? "saving is blocked" : "uncommitted files";
  const words = [filesSaid, draft ? DRAFT_NOT_SAVED : undefined]
    .filter((one) => one !== undefined)
    .join(" and ");
  const says =
    files === undefined
      ? `${DRAFT_NOT_SAVED.charAt(0).toUpperCase()}${DRAFT_NOT_SAVED.slice(1)}`
      : draft
        ? `${files.says} · ${DRAFT_NOT_SAVED}`
        : files.says;
  return { blocked: files?.blocked ?? false, says, words };
}
