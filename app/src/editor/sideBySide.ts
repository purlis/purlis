// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A diff that takes a new answer in place** (#11107): the merge view of two sides, kept while the
 * branch it shows moves. Its documents are changed line for line where they differ, so a stretch
 * the person unfolded stays unfolded where its lines still exist, and the line at the top of what
 * they read stays there. Everything else is folded and marked as a view made afresh would be.
 *
 * The merge view works out its changes a piece of a document at a time as the document is edited,
 * and git's hunks are of the whole of it (ADR 0084 §2). So it is told of no change while its two
 * documents are edited, and then handed the changes of both.
 */
import { Chunk, MergeView, uncollapseUnchanged, type Change } from "@codemirror/merge";
import {
  ChangeSet,
  Compartment,
  StateField,
  type ChangeSpec,
  type EditorState,
  type Extension,
  type Text,
} from "@codemirror/state";
import { BlockType, EditorView } from "@codemirror/view";
import { checkGutter, type CheckMark } from "./checkGutter";
import { isFold } from "./find";
import { changesOf, GIT_LINES, type GitHunk } from "./hunks";

/** What a diff shows: both sides, git's hunks, and the check results to mark. */
export type Shown = {
  base: string;
  head: string;
  hunks: readonly GitHunk[];
  marks: readonly CheckMark[];
};

/** Whether two answers draw the same diff, by what they hold and not by which objects they are. */
export function sameShown(one: Shown, other: Shown): boolean {
  return (
    one.base === other.base &&
    one.head === other.head &&
    JSON.stringify(one.hunks) === JSON.stringify(other.hunks) &&
    JSON.stringify(one.marks) === JSON.stringify(other.marks)
  );
}

/** How a diff folds: every unchanged stretch, to three lines of context. */
export const FOLDED = { margin: 3, minSize: 4 };

type Stretch = { from: number; to: number };

/** The stretches folded away in `state`, first to last. */
function foldsIn(state: EditorState): Stretch[] {
  const out: Stretch[] = [];
  for (const set of state.facet(EditorView.decorations)) {
    if (typeof set === "function") continue;
    set.between(0, state.doc.length, (from, to, deco) => {
      if (isFold(from, to, deco)) out.push({ from, to });
    });
  }
  return out;
}

/** The stretches a person unfolded, by a click or by a find, kept on their lines as the document
 *  changes and forgotten once those lines are gone. */
const unfolded = StateField.define<readonly Stretch[]>({
  create: () => [],
  update(was, tr) {
    let now = was;
    if (tr.docChanged) {
      now = was
        .map(({ from, to }) => ({
          from: tr.changes.mapPos(from, 1),
          to: tr.changes.mapPos(to, -1),
        }))
        .filter(({ from, to }) => from < to);
    }
    for (const effect of tr.effects) {
      if (!effect.is(uncollapseUnchanged)) continue;
      const fold = foldsIn(tr.startState).find(({ from }) => from === effect.value);
      if (fold === undefined) continue;
      now = [...now.filter(({ from, to }) => from < fold.from || to > fold.to), fold];
    }
    return now;
  },
});

/** Where `was` and `now` differ, whole lines at a time. */
const differences = (was: Text, now: Text) => Chunk.build(was, now, { scanLimit: 500 });

/** The edits that make `was` into `now`, where the two differ. */
function edits(was: Text, now: Text, where = differences(was, now)): ChangeSpec[] {
  return where.map((chunk) => ({
    from: chunk.fromA,
    to: Math.min(chunk.toA, was.length),
    insert: now.slice(chunk.fromB, Math.min(chunk.toB, now.length)),
  }));
}

/** Where the line that starts at `line` in `was` is, once `was` became `now`: the same line where
 *  it is left, as far into its block where that was written again, and else the next one left. */
export function lineNow(was: Text, now: Text, line: number, where = differences(was, now)): number {
  const block = where.find(({ fromA, toA }) => fromA <= line && line < toA);
  if (block === undefined || block.fromB === block.toB)
    return ChangeSet.of(edits(was, now, where), was.length).mapPos(line, 1);
  const into = was.lineAt(line).number - was.lineAt(block.fromA).number;
  const last = now.lineAt(Math.min(block.endB, now.length)).number;
  return now.line(Math.min(now.lineAt(block.fromB).number + into, last)).from;
}

/** Where the text of the line at `pos` is drawn, from the top of the window, without the space
 *  the merge view puts above a line to keep the two sides level. */
function topOf(view: EditorView, pos: number): number {
  const block = view.lineBlockAt(pos);
  const parts = Array.isArray(block.type) ? block.type : [];
  const text = parts.find((part) => part.type === BlockType.Text) ?? block;
  return view.documentTop + text.top;
}

export type SideBySide = {
  /** The base, then the head. */
  views: readonly [EditorView, EditorView];
  /** Draws `next` in the views there are. */
  show(next: Shown): void;
  destroy(): void;
};

/** `shown` in a merge view in `host`, which scrolls it: the base on the left, the head on the
 *  right, each with its own extensions. */
export function sideBySide(
  host: HTMLElement,
  extensions: { base: Extension; head: Extension },
  shown: Shown,
): SideBySide {
  const gutter = new Compartment();
  let changes: Change[] = changesOf(shown.base, shown.head, shown.hunks);
  const diffConfig = { override: () => changes };
  const merge = new MergeView({
    parent: host,
    a: { doc: shown.base, extensions: [GIT_LINES, unfolded, extensions.base] },
    b: {
      doc: shown.head,
      extensions: [GIT_LINES, unfolded, gutter.of(checkGutter(shown.marks)), extensions.head],
    },
    gutter: true,
    collapseUnchanged: FOLDED,
    diffConfig,
  });
  const { a, b } = merge;
  let settling: number | undefined;

  /** Tells both sides `merge.chunks`: the merge view does so on an edit alone, so this is one that
   *  leaves the document as it was. */
  const tellTheChanges = () => {
    const added = b.state.update({ changes: { from: 0, insert: " " } });
    b.dispatch([added, added.state.update({ changes: { from: 0, to: 1 } })]);
  };

  /** Folds what a view made afresh would, but for what the person unfolded. */
  const foldAgain = () => {
    merge.reconfigure({ collapseUnchanged: FOLDED });
    // An unchanged stretch is on both sides, so the folds of the two go in pairs.
    const [ofA, ofB] = [foldsIn(a.state), foldsIn(b.state)];
    const wasOpen = (view: EditorView, fold: Stretch | undefined) =>
      fold !== undefined &&
      view.state.field(unfolded).some(({ from, to }) => from <= fold.to && to >= fold.from);
    const open = ofB.map((fold, at) => wasOpen(b, fold) || wasOpen(a, ofA[at]));
    const unfold = (view: EditorView, folds: Stretch[]) =>
      view.dispatch({
        effects: folds.filter((_, at) => open[at]).map(({ from }) => uncollapseUnchanged.of(from)),
      });
    unfold(a, ofA);
    unfold(b, ofB);
  };

  /** The line at the top of the box, and how far below its edge it is drawn. None where the box
   *  stands at its very top: it stays there, so that a change that comes above is seen. */
  const placeRead = () => {
    if (host.scrollTop <= 0) return undefined;
    b.elementAtHeight(0);
    const edge = host.getBoundingClientRect().top;
    const line = b.lineBlockAtHeight(edge - b.documentTop).from;
    return { line, below: topOf(b, line) - edge };
  };

  /** Scrolls the box so that the line of `place` is drawn as far below its edge again. */
  const putBack = (place: ReturnType<typeof placeRead>) => {
    // Each asks its view to measure what it was last given, so the place is read as drawn.
    a.elementAtHeight(0);
    b.elementAtHeight(0);
    if (place === undefined) host.scrollTop = 0;
    else host.scrollTop += topOf(b, place.line) - host.getBoundingClientRect().top - place.below;
  };

  return {
    views: [a, b],
    show(next) {
      if (JSON.stringify(next.marks) !== JSON.stringify(shown.marks))
        b.dispatch({ effects: gutter.reconfigure(checkGutter(next.marks)) });
      const same = sameShown({ ...next, marks: shown.marks }, shown);
      shown = next;
      if (same) return;
      const read = placeRead();
      const [was, now] = [b.state.doc, b.state.toText(next.head)];
      const where = differences(was, now);
      const place = read && { ...read, line: lineNow(was, now, read.line, where) };
      changes = [];
      a.dispatch({ changes: edits(a.state.doc, a.state.toText(next.base)) });
      b.dispatch({ changes: edits(was, now, where) });
      changes = changesOf(next.base, next.head, next.hunks);
      merge.chunks = Chunk.build(a.state.doc, b.state.doc, diffConfig);
      tellTheChanges();
      foldAgain();
      putBack(place);
      // Once more on the next frame, before it is drawn: the merge view levels its sides on it.
      if (settling !== undefined) cancelAnimationFrame(settling);
      settling = requestAnimationFrame(() => putBack(place));
    },
    destroy() {
      if (settling !== undefined) cancelAnimationFrame(settling);
      merge.destroy();
    },
  };
}
