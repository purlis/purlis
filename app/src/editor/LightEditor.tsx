// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The light editor** (RC-5, ADR 0081 §1, R4): charter's one CodeMirror 6 component, for
 * reading a file and, in its merge view, a diff. One editor stack, TypeScript only.
 *
 * - **Read only here.** RC-10 makes the head side editable while the chat is idle, with the
 *   stale check and the human-edit record (ADR 0084 §8); nothing in this file writes. Settings'
 *   editable editor of a whole file (`TextEditor.tsx`, DS-10) is built on this file's pieces.
 * - **No code from an extension runs inside it** (ADR 0081 §2): its grammars are charter's
 *   fixed set (`languages.ts`) and its look is the theme's tokens (`look.ts`).
 * - **Content is data**: CodeMirror draws a document as text, never as markup (ADR 0084 §2).
 *
 * This module and everything it imports is its own chunk, loaded when the first file or diff
 * opens (`Views.tsx`), so a window that never opens one carries none of it (ADR 0086 row M2).
 */
import { EDITOR_HOLDER } from "../keys/contexts";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { unifiedMergeView } from "@codemirror/merge";
import { checkGutter, type CheckMark } from "./checkGutter";
import { Compartment, EditorState, Text, type Extension } from "@codemirror/state";
import {
  EditorView,
  highlightActiveLineGutter,
  highlightSpecialChars,
  lineNumbers,
} from "@codemirror/view";
import { FindBar } from "../FindBar";
import { opensFindInAFile } from "../keys/findKeys";
import { isKey } from "../keys/registry";
import { finderOver, findable } from "./find";
import { changesOf, GIT_LINES, sidesDrawn, type GitHunk } from "./hunks";
import { grammarFor } from "./languages";
import { look } from "./look";
import { FOLDED, sameShown, sideBySide, type Shown } from "./sideBySide";

/** What every view of a file has: line numbers, the theme, read only, and a name. CodeMirror
 *  draws its text as a `textbox`, which a screen reader says by its name and nothing else, so
 *  each one is named for the file it shows (DS-6, #629). */
function reading(language: Compartment, name: string): Extension[] {
  return [
    // A Tab stop it already is, through `contenteditable`; said with a `tabindex` too, so a side
    // that scrolls is seen to hold what the keyboard reaches (axe's scrollable-region-focusable).
    EditorView.contentAttributes.of({ "aria-label": name, tabindex: "0" }),
    lineNumbers(),
    highlightActiveLineGutter(),
    highlightSpecialChars(),
    EditorState.readOnly.of(true),
    language.of([]),
    look,
    findable,
  ];
}

/** The find bar's key on a file, read by the key registry too (#2921): `keys/findKeys.ts`. */
export { opensFindInAFile };

/**
 * The find bar of a light editor over `views` (#946, #1088): the key that opens it, and the bar
 * while it is open. Closing it gives the keyboard back to the first view. The editable editor
 * of a whole file in Settings finds with it too (`TextEditor.tsx`, DS-10).
 */
export function useFindIn(views: { current: readonly EditorView[] }, label: string) {
  const [asked, setAsked] = useState(0);
  const [open, setOpen] = useState(false);
  // Made once: it reads the views when a find runs, never while drawing.
  const [finder] = useState(() => finderOver(() => views.current));
  const onKeyDown = (event: KeyboardEvent) => {
    if (!isKey(event.nativeEvent, "file.find")) return;
    event.preventDefault();
    event.stopPropagation();
    setOpen(true);
    setAsked((n) => n + 1);
  };
  const close = () => {
    setOpen(false);
    views.current[0]?.focus();
  };
  const bar = open ? <FindBar finder={finder} label={label} asked={asked} onClose={close} /> : null;
  return { onKeyDown, bar };
}

/** Loads the path's grammar into each view, once it has arrived. */
export function colour(path: string, language: Compartment, views: EditorView[]): () => void {
  let gone = false;
  const load = grammarFor(path);
  if (load) {
    void load().then((grammar) => {
      if (gone) return;
      for (const view of views) view.dispatch({ effects: language.reconfigure(grammar) });
    });
  }
  return () => {
    gone = true;
  };
}

/** The lines a selection covers, first to last, or none for a bare cursor. A selection that
 *  ends at the very start of a line does not take that line. */
export function linesSelected(
  doc: EditorState["doc"],
  from: number,
  to: number,
): { first: number; last: number } | undefined {
  if (from === to) return undefined;
  const first = doc.lineAt(from).number;
  const end = doc.lineAt(to);
  const last = end.from === to && end.number > first ? end.number - 1 : end.number;
  return { first, last };
}

/** One file, read only. `line`, when given, is brought into view (a jump from a diff, a
 *  record or the knowledge graph), with the cursor at `column` on it (a pane's file link).
 *  `onLine` hears the line the cursor moves to, which is the line *Open in your editor* hands
 *  on (RC-20); `onLines` hears the lines selected, which a reference to part of the file names
 *  (FM-9). `landing` names the jump that brought the file here, so a jump again to the same line
 *  and column brings it into view again. */
export function LightEditor({
  path,
  text,
  line,
  column,
  landing,
  onLine,
  onLines,
}: {
  path: string;
  text: string;
  line?: number;
  column?: number;
  landing?: number;
  onLine?: (line: number) => void;
  onLines?: (lines: { first: number; last: number } | undefined) => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const views = useRef<readonly EditorView[]>([]);
  const find = useFindIn(views, `Find in ${path}`);
  // Held in a ref, so a new callback does not draw the file again.
  const hears = useRef(onLine);
  const selects = useRef(onLines);
  useEffect(() => {
    hears.current = onLine;
    selects.current = onLines;
  }, [onLine, onLines]);
  useEffect(() => {
    if (!host.current) return;
    const language = new Compartment();
    const cursor = EditorView.updateListener.of((update) => {
      if (!update.selectionSet) return;
      const state = update.state;
      hears.current?.(state.doc.lineAt(state.selection.main.head).number);
      const { from, to } = state.selection.main;
      selects.current?.(linesSelected(state.doc, from, to));
    });
    const view = new EditorView({
      parent: host.current,
      state: EditorState.create({ doc: text, extensions: [reading(language, path), cursor] }),
    });
    if (line !== undefined && line >= 1 && line <= view.state.doc.lines) {
      const there = view.state.doc.line(line);
      const at = there.from + Math.min(Math.max((column ?? 1) - 1, 0), there.length);
      view.dispatch({
        selection: { anchor: at },
        effects: EditorView.scrollIntoView(at, { y: "center" }),
      });
    }
    views.current = [view];
    const stop = colour(path, language, [view]);
    return () => {
      stop();
      views.current = [];
      view.destroy();
    };
  }, [path, text, line, column, landing]);
  return (
    <>
      <div
        ref={host}
        // The key registry's mark for "an editor has the keyboard here" (#2921).
        {...{ [EDITOR_HOLDER]: "" }}
        className="light-editor"
        data-testid="light-editor"
        onKeyDown={find.onKeyDown}
      />
      {find.bar}
    </>
  );
}

/**
 * A diff in CodeMirror's merge view: the base on the left, the head on the right.
 *
 * **The lines it marks are git's** (ADR 0084 §2): `hunks` is what git reported, and the merge
 * view's own diff runs only inside each hunk, for the words (`hunks.ts`). Unchanged stretches
 * are collapsed to three lines of context. Its lines are git's too, whatever ends them, and where
 * the ends differ each carriage return is marked (`hunks.ts`).
 *
 * **In one column where there is no room for two** (`oneColumn`, the phone layout's, #9763): the
 * head, with what it replaced drawn above each change, its long lines broken.
 *
 * **An answer that draws the same diff changes nothing, and another is taken in place** (#11107,
 * `sideBySide.ts`): what the person unfolded stays so, and the line they read stays where it is. In
 * one column, whose file is not read again while it is shown, another answer is drawn afresh.
 */
const NO_MARKS: readonly CheckMark[] = [];

export function MergeViewer({
  path,
  base: baseText,
  head: headText,
  hunks,
  marks = NO_MARKS,
  label,
  oneColumn = false,
}: {
  path: string;
  base: string;
  head: string;
  hunks: readonly GitHunk[];
  /** The check results to mark in the head's gutter (ADR 0117). */
  marks?: readonly CheckMark[];
  /** Its accessible name: which file, and against what (#1189). */
  label?: string;
  /** One column in place of two, for a narrow screen. */
  oneColumn?: boolean;
}) {
  const host = useRef<HTMLDivElement>(null);
  const views = useRef<readonly EditorView[]>([]);
  const find = useFindIn(views, `Find in what changed in ${path}`);
  /** The diff drawn: what it shows, how it takes another answer where it can, and its end. */
  const drawn = useRef<{ shown: Shown; show?: (next: Shown) => void; destroy: () => void }>(
    undefined,
  );
  // Only another file, or another layout, ends the diff drawn.
  useEffect(
    () => () => {
      drawn.current?.destroy();
      drawn.current = undefined;
      views.current = [];
    },
    [path, oneColumn],
  );
  useEffect(() => {
    if (!host.current) return;
    const { base, head } = sidesDrawn(baseText, headText);
    const shown: Shown = { base, head, hunks, marks };
    const was = drawn.current;
    if (was !== undefined && sameShown(was.shown, shown)) return;
    if (was?.show !== undefined) {
      was.show(shown);
      was.shown = shown;
      return;
    }
    was?.destroy();
    const language = new Compartment();
    if (oneColumn) {
      const changes = changesOf(base, head, hunks);
      const view = new EditorView({
        parent: host.current,
        doc: head,
        extensions: [
          GIT_LINES,
          checkGutter(marks),
          reading(language, `${path}, what changed`),
          EditorView.lineWrapping,
          unifiedMergeView({
            original: Text.of(base.split("\n")),
            mergeControls: false,
            gutter: true,
            collapseUnchanged: FOLDED,
            diffConfig: { override: () => changes },
          }),
        ],
      });
      views.current = [view];
      const stop = colour(path, language, [view]);
      const destroy = () => {
        stop();
        view.destroy();
      };
      drawn.current = { shown, destroy };
      return;
    }
    const sides = sideBySide(
      host.current,
      { base: reading(language, `${path}, before`), head: reading(language, `${path}, after`) },
      shown,
    );
    views.current = sides.views;
    const stop = colour(path, language, [...sides.views]);
    const destroy = () => {
      stop();
      sides.destroy();
    };
    drawn.current = { shown, show: sides.show, destroy };
  }, [path, baseText, headText, hunks, marks, oneColumn]);
  return (
    <>
      <div
        ref={host}
        // The key registry's mark for "an editor has the keyboard here" (#2921).
        {...{ [EDITOR_HOLDER]: "" }}
        role="group"
        aria-label={label ?? `What changed in ${path}`}
        className="light-editor merge"
        data-testid="merge-viewer"
        onKeyDown={find.onKeyDown}
      />
      {find.bar}
    </>
  );
}
