// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The terminal surface's read-only mode** (#3676, spec #2897, WCAG 2.2 AA): what a terminal
 * showed, drawn by xterm from the theme's terminal tokens and font, with no cursor and no input,
 * and **read as text**. A saved grade chat (`GradeScorecard.tsx`), the theme specimen's terminals,
 * and any later screen that is over (a finished task's last screen, a session record's replay)
 * are drawn by it. A module beside the pane's terminal (`SessionPane.tsx`), not a component
 * family: the terminal stays its own surface.
 *
 * - **Never only a picture** (WCAG 1.1.1, 1.3.1). The grid is what a sighted person sees and is
 *   hidden from a screen reader; beside it, the screen's own text, as xterm holds it, is a list of
 *   its lines (a row xterm wrapped is joined to the row it continues), so a reader walks it line by
 *   line. Nothing stands for the text with `role="img"`.
 * - **One Tab stop, named and described**: the screen is a region named by `label`, described by
 *   the words that say it is read-only, with the focus ring on its edge. xterm's own text box is
 *   never a Tab stop, and a click in the grid hands the keyboard back to the screen.
 * - **Find and copy from the keyboard.** ⌘F (Ctrl+F off a Mac) opens the window's find bar on it,
 *   which marks every match on the grid; ⌘A selects the whole screen and ⌘C copies what is
 *   selected, on the grid or in the text a reader selected. Esc in the find bar closes it and the
 *   keyboard comes back to the screen.
 * - **It says it is read-only in words, outside the grid** (`note`), as the prototype does.
 * - **Its links are a pane's** (#6215, `paneLinks.ts`): an address in what it showed is
 *   underlined under the pointer, and ⌘-click (Ctrl+click off a Mac) opens it, as in a chat's
 *   pane, where its owner hands it the core (`links`). A still picture has none.
 * - **Drawn as a terminal is**, from the theme in force or the one it is handed (`theme`), at the
 *   text size it is handed (the window's terminal size, or the specimen's fixed one), with no cursor
 *   and nothing typed reaching anything.
 */
import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { Terminal } from "@xterm/xterm";
import { SearchAddon } from "@xterm/addon-search";
import { FindBar } from "./FindBar";
import { opensFindInAFile } from "./keys/findKeys";
import { onAMac } from "./mac";
import { opensTheLinksList } from "./paneLinksKey";
import { INERT_LINKS, linkPane, type LinkCore, type LinkPlace, type LinkedPane } from "./paneLinks";
import type { ChatGo } from "./bindings";
import { usePaneLinks } from "./PaneLinkSurfaces";
import {
  drawnFont,
  inForce,
  linkColour,
  terminalFont,
  xtermLook,
  xtermTheme,
  type Theme,
} from "./theme/theme";

/** Where a read-only screen's links were found: in no project's pane, so no chat's. */
const NOWHERE = { plane: null, session: null };

/** What a read-only screen says of itself when its owner says nothing more. */
export const READ_ONLY_SAID = "Read-only: it takes no input.";

/** What the screen says of a copy the clipboard refused, as a chat's pane says it. */
export const COPY_REFUSED = "The selection could not be put on the clipboard.";

/** Where a copy is written: the page's clipboard, as the Brief's Copy and a Notice's are. */
export type ClipboardOut = Pick<Clipboard, "writeText">;

export interface ReadOnlyTerminalProps {
  /** What the terminal showed: its bytes, escapes and all, as it was given them. */
  screen: string;
  /** What the screen is, as a region: "A grade's chat of deploy". */
  label: string;
  /** The words that say it is read-only, drawn outside the grid and describing it. */
  note?: string;
  /**
   * Whether the note is drawn. It is always said; only a photograph of a theme (the specimen),
   * which no one reads in place, keeps it out of the picture.
   */
  noteShown?: boolean;
  cols: number;
  rows: number;
  /** Where its cursor stands, of a screen that is still going: drawn still, as an outline. None
   *  for a screen that is over. */
  cursor?: { row: number; column: number };
  /** The theme it is drawn in: the one in force when not given. */
  theme?: Theme;
  /** Its text size: the window's terminal text size (`textSizes().terminal`), or a fixed one. */
  fontSize: number;
  /** Told once the screen is written, for a page that waits on it before it says it is drawn. */
  onWriting?: (written: Promise<void>) => void;
  /** A hook for its frame in a view, and for the tests that find it. Never its look. */
  className?: string;
  "data-testid"?: string;
  /**
   * A picture that is never read in place (the theme specimen): drawn and its text laid out the
   * same, but no Tab stop, no find and no copy.
   */
  still?: boolean;
  /** Where a copy goes: the page's clipboard unless a test says otherwise. */
  clipboard?: ClipboardOut;
  /**
   * **The core its links are decided by** (#6215, `paneLinkCore.ts`): a saved chat's screen is
   * handed the window's, and its addresses link as a pane's do. None, as for the theme
   * specimen's pictures, which reach no core: no links.
   */
  links?: LinkCore;
  /** What a `chat 641` link ⌘-clicked shows (#6217, `PaneLinkChats.tsx`). A saved screen is in
   *  no project, so the core links no chat in it; a story stands a core in that does. */
  onChat?: (go: ChatGo, place: LinkPlace) => void;
  /**
   * **What a key typed on the screen sends**, where the screen takes typing: a hibernated
   * chat's, whose typing wakes it (SC-4j, #7639). A character, or Enter as a return. None for
   * a screen that is only read.
   */
  onTyped?: (text: string) => void;
}

/**
 * What a key pressed on a screen that takes typing types: a character, Enter's return, or
 * Backspace's DEL, which takes back the character typed before it. A key mid-composition (an
 * input method's) types nothing here: a kept screen has no text box to compose in.
 */
function typedBy(event: KeyboardEvent<HTMLElement>): string | undefined {
  if (event.ctrlKey || event.metaKey || event.altKey || event.nativeEvent.isComposing) {
    return undefined;
  }
  if (event.key === "Enter") return "\r";
  if (event.key === "Backspace") return "\u007f";
  return event.key.length === 1 ? event.key : undefined;
}

/** What a paste on a screen that takes typing types: its text, each line ended as Enter ends one. */
export function pastedAsTyped(text: string): string {
  return text.replace(/\r\n|\n/g, "\r");
}

/**
 * **The screen's lines, as text**: every row xterm holds, the scrollback with it, a row xterm
 * wrapped joined to the one it continues, blank rows left out, trailing spaces cut.
 */
export function linesOf(pane: Terminal): string[] {
  const buffer = pane.buffer.active;
  const lines: string[] = [];
  for (let at = 0; at < buffer.length; at += 1) {
    const row = buffer.getLine(at);
    if (!row) continue;
    // Untrimmed, so a space a row wrapped on stays between the words either side of it.
    const text = row.translateToString(false);
    if (row.isWrapped && lines.length > 0) lines[lines.length - 1] += text;
    else lines.push(text);
  }
  return lines.map((one) => one.trimEnd()).filter((one) => one !== "");
}

/** Whether `event` is the select-all or the copy chord: ⌘ on a Mac, Ctrl elsewhere. */
function chord(event: KeyboardEvent, key: "a" | "c", mac: boolean): boolean {
  if (event.key.toLowerCase() !== key || event.altKey || event.shiftKey) return false;
  return mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
}

/** **A read-only terminal**: the note, then the screen, drawn and read, with its find bar. */
export function ReadOnlyTerminal({
  screen,
  label,
  note = READ_ONLY_SAID,
  noteShown = true,
  cols,
  rows,
  cursor,
  theme,
  fontSize,
  onWriting,
  className,
  "data-testid": testId,
  clipboard,
  still = false,
  links,
  onChat,
  onTyped,
}: ReadOnlyTerminalProps) {
  const noteId = useId();
  const holder = useRef<HTMLDivElement>(null);
  const region = useRef<HTMLElement>(null);
  const drawn = useRef<{ pane: Terminal; search: SearchAddon } | null>(null);
  const [lines, setLines] = useState<string[]>([]);
  // What a copy the clipboard refused says, under the screen.
  const [copy, setCopy] = useState<string>();
  const [finding, setFinding] = useState<{ search: SearchAddon; asked: number } | null>(null);
  /** Its links' surfaces: a hovered link's tooltip, and the answer to one that did not open. */
  /** Its link hook, while its screen is drawn: what *Links in this pane…* reads (#6220). */
  const linkedNow = useRef<LinkedPane | undefined>(undefined);
  const {
    hands: linkHands,
    surfaces: linkSurfaces,
    list: openLinksList,
  } = usePaneLinks({
    from: NOWHERE,
    core: links,
    colour: () => linkColour(theme ?? inForce()),
    onScreen: () => linkedNow.current?.onScreen() ?? Promise.resolve([]),
    onChat,
  });
  // Read once, as it is drawn: a later write of the same screen is the same picture.
  const told = useRef(onWriting);
  // What is drawn: the screen, then its cursor put in its place or hidden. A screen that is over
  // has none. xterm draws no cursor before its first focus, which this never takes, or its return
  // to the main screen (`?1047l`), which moves nothing here.
  const drawing =
    screen +
    (cursor === undefined
      ? "\u001b[?25l"
      : `\u001b[?1047l\u001b[${cursor.row + 1};${cursor.column + 1}H`);
  const wanted = useRef(drawing);
  const written = useRef<string>(undefined);
  useLayoutEffect(() => {
    told.current = onWriting;
    wanted.current = drawing;
  });
  // A layout effect, so the terminal is opened and its screen handed over in the commit the page
  // renders in, and a page that waits on it knows what to wait on.
  useLayoutEffect(() => {
    const where = holder.current;
    if (!where) return;
    const look = theme ?? inForce();
    const pane = new Terminal({
      // A program's own link (OSC 8) opens nothing here, unless the pane links (#6218).
      linkHandler: INERT_LINKS,
      fontSize,
      fontFamily:
        theme === undefined ? terminalFont() : (drawnFont("terminal", theme) ?? "monospace"),
      theme: xtermTheme(look),
      // Its line height and bold are the theme's; a screen that is over never blinks.
      ...xtermLook(look, true),
      cols,
      rows,
      cursorBlink: false,
      disableStdin: true,
      scrollback: 10_000,
      // The search addon draws every match as a decoration, which xterm.js 6.0.0 still calls
      // proposed API.
      allowProposedApi: true,
    });
    const search = new SearchAddon();
    if (!still) pane.loadAddon(search);
    pane.open(where);
    // xterm's own text box is never a Tab stop: the screen's region is.
    pane.textarea?.setAttribute("tabindex", "-1");
    drawn.current = { pane, search };
    const linked = still || linkHands === undefined ? undefined : linkPane(pane, linkHands);
    linkedNow.current = linked;
    let live = true;
    written.current = wanted.current;
    const whole = new Promise<void>((done) =>
      pane.write(wanted.current, () => {
        if (live) setLines(linesOf(pane));
        done();
      }),
    );
    told.current?.(whole);
    return () => {
      live = false;
      drawn.current = null;
      setFinding(null);
      linked?.dispose();
      linkedNow.current = undefined;
      pane.dispose();
    };
  }, [cols, rows, theme, fontSize, still, linkHands]);
  // A screen that moved is written over the one before in one write, so a screen that is followed
  // never blinks and the person's place, size and find bar stay.
  useLayoutEffect(() => {
    const pane = drawn.current?.pane;
    if (pane === undefined || written.current === drawing) return;
    written.current = drawing;
    const whole = new Promise<void>((done) =>
      pane.write(`\u001bc${drawing}`, () => {
        if (drawn.current?.pane === pane) setLines(linesOf(pane));
        done();
      }),
    );
    told.current?.(whole);
  }, [drawing]);

  const keys = (event: KeyboardEvent<HTMLElement>) => {
    const now = drawn.current;
    if (!now || event.defaultPrevented) return;
    const mac = onAMac();
    // **Links in this pane…** (#6220): ⇧⌘L, Ctrl+Shift+L off a Mac, on a screen that links.
    if (linkedNow.current !== undefined && opensTheLinksList(event, mac)) {
      event.preventDefault();
      openLinksList?.();
    } else if (opensFindInAFile(event, mac)) {
      event.preventDefault();
      setFinding((open) => ({ search: now.search, asked: (open?.asked ?? 0) + 1 }));
    } else if (chord(event, "a", mac)) {
      event.preventDefault();
      now.pane.selectAll();
    } else if (chord(event, "c", mac)) {
      // Text a reader selected in the screen's own lines is copied as the page copies any text.
      const picked = window.getSelection();
      const inHere =
        picked !== null &&
        picked.toString() !== "" &&
        region.current?.contains(picked.anchorNode) === true;
      if (inHere || !now.pane.hasSelection()) return;
      event.preventDefault();
      const out = clipboard ?? navigator.clipboard;
      setCopy(undefined);
      // A clipboard that refuses the words is said, never left silent.
      out.writeText(now.pane.getSelection()).catch(() => setCopy(COPY_REFUSED));
    } else if (onTyped !== undefined) {
      const typed = typedBy(event);
      if (typed === undefined) return;
      event.preventDefault();
      onTyped(typed);
    }
  };
  const closeFind = () => {
    setFinding(null);
    region.current?.focus();
  };

  return (
    <div
      className={className ? `read-only-terminal ${className}` : "read-only-terminal"}
      data-testid={testId}
    >
      <p
        id={noteId}
        className={noteShown ? "read-only-terminal-note ui-text-secondary" : "sr-only"}
      >
        {note}
      </p>
      <div className="read-only-terminal-frame">
        {/* Its role written out, as well as a named section's own: a scenario spec asks for it
          by `[role="region"]`, which a CSS selector matches only when the attribute is there. */}
        <section
          ref={region}
          className="read-only-terminal-screen"
          role="region"
          aria-label={label}
          aria-describedby={noteId}
          tabIndex={still ? undefined : 0}
          onKeyDown={still ? undefined : keys}
          onPaste={
            still || onTyped === undefined
              ? undefined
              : (event) => {
                  const text = event.clipboardData.getData("text/plain");
                  if (text === "") return;
                  event.preventDefault();
                  onTyped(pastedAsTyped(text));
                }
          }
        >
          {/* What a sighted person sees; its text is the list beside it. A click in it hands the
            keyboard back to the screen, so the keys stay the screen's. */}
          <div
            ref={holder}
            className="read-only-terminal-grid"
            aria-hidden="true"
            onFocus={() => region.current?.focus({ preventScroll: true })}
          />
          <ol className="sr-only" aria-label={`${label}, line by line`}>
            {lines.map((line, at) => (
              <li key={at}>{line}</li>
            ))}
          </ol>
        </section>
        {finding && (
          <FindBar
            search={finding.search}
            asked={finding.asked}
            label={`Find in ${label}`}
            onClose={closeFind}
          />
        )}
      </div>
      {!still && (
        // Always there, so a screen reader hears a refused copy as it comes.
        <p className="read-only-terminal-said ui-text-secondary" role="status">
          {copy ?? ""}
        </p>
      )}
      {linkSurfaces}
    </div>
  );
}
