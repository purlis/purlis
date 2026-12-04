// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A name cut at whole words, measured off layout** (#8116; design D8.8, UI.2, UI.9, C81, C96;
 * map #7990). `CutWords` draws a name whole while it fits its room; otherwise as many whole words
 * as fit, then "…" (`wordCut`). A first word wider than the room is cut by characters, then "…"
 * (D28.30): a name is never drawn empty. Never a CSS ellipsis: the family's lint refuses one on a row name (`lint.js`).
 *
 * **A reader hears the whole name**: the drawn words are `aria-hidden` beside the whole name, so a
 * cut changes nothing a screen reader says.
 *
 * **Nothing in a row reads layout.** A `CutRoom` around the list watches the list's width with
 * one `ResizeObserver` and reads its names' font once, and every `CutWords` in it reads both from
 * the room's context. Widths come from one canvas `measureText` per distinct text and font, kept
 * until a face arrives (`document.fonts`' `loadingdone`) or the theme or the person's layer is
 * drawn again, when every name is measured once more.
 */
import {
  createContext,
  useCallback,
  useContext,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { onTerminalFont } from "../../theme/theme";
import { wordCut, type Cut, type Measure } from "./wordCut";

/** The widths measured, by font and then text, until a font arrives or changes. */
let measured = new Map<string, Map<string, number>>();

/** The canvas's pen, made once it is first asked; `null` where there is no canvas. */
let pen: CanvasRenderingContext2D | null | undefined;

/** **The canvas's measure**: one `measureText` for each text in each font, kept. Where there is
 *  no canvas to measure with, every text measures nothing, and every name is drawn whole. */
export const canvasMeasure: Measure = (text, font) => {
  let inFont = measured.get(font);
  if (inFont === undefined) {
    inFont = new Map();
    measured.set(font, inFont);
  }
  const known = inFont.get(text);
  if (known !== undefined) return known;
  // Made once: a `null` pen (no canvas) is kept too, and asked no more.
  if (pen === undefined) pen = document.createElement("canvas").getContext("2d");
  if (pen === null) return 0;
  if (pen.font !== font) pen.font = font;
  const width = pen.measureText(text).width;
  inFont.set(text, width);
  return width;
};

/** Every room told when the fonts moved. */
const rooms = new Set<() => void>();
let stopFollowing: (() => void) | undefined;

/** **What every room hears when a face arrives or the theme is drawn again**: the widths kept
 *  are forgotten and each room draws its names once more. Listened for once for every room. */
function fontsMoved(): void {
  measured = new Map();
  for (const told of rooms) told();
}

/** Tells `told` whenever the fonts move; answers the way to stop. */
function followFonts(told: () => void): () => void {
  rooms.add(told);
  if (rooms.size === 1) {
    const fonts = (document as Document & { fonts?: EventTarget }).fonts;
    fonts?.addEventListener?.("loadingdone", fontsMoved);
    // Told for a theme drawn in place of another and for each drawing of the person's layer,
    // which is where a font is chosen.
    const stopTheme = onTerminalFont(fontsMoved);
    stopFollowing = () => {
      fonts?.removeEventListener?.("loadingdone", fontsMoved);
      stopTheme();
    };
  }
  return () => {
    rooms.delete(told);
    if (rooms.size === 0) {
      stopFollowing?.();
      stopFollowing = undefined;
      // No list left to cut: nothing is kept for one that is not there.
      measured = new Map();
      pen = undefined;
    }
  };
}

/** The font `element` draws its words in, as a canvas pen takes it. */
export function fontOf(element: Element): string {
  const style = getComputedStyle(element);
  return `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
}

/** A list's room, as its names read it. */
export interface Room {
  /** Its width in px; 0 until its observer has said. */
  width: number;
  /** The font its names are drawn in, read from the first of them; "" until one is drawn. */
  font: string;
  measure: Measure;
}

/** What a room's names hand it: the first one drawn is the one its font is read from. */
const SampleOf = createContext<((name: Element) => void) | null>(null);
const RoomOf = createContext<Room | null>(null);

/**
 * **The room a list's names are cut to**: put around a list, it watches the list's width with one
 * `ResizeObserver`, reads the font its names are drawn in once, from the first of them, and hands
 * both to every `CutWords` inside it. Every name in one room is drawn in one font, the one its
 * first name is drawn in (a row drawn in another weight is measured in that one). `measure` is
 * the seam a test hands a measurer through.
 */
export function CutRoom({
  children,
  measure = canvasMeasure,
}: {
  children: ReactNode;
  measure?: Measure;
}) {
  const box = useRef<HTMLDivElement>(null);
  const sampled = useRef<Element | null>(null);
  const [room, setRoom] = useState({ width: 0, font: "", drawn: 0 });
  const sample = useCallback((name: Element) => {
    if (sampled.current?.isConnected) return;
    sampled.current = name;
    const font = fontOf(name);
    setRoom((was) => (was.font === font ? was : { ...was, font }));
  }, []);
  useLayoutEffect(() => {
    const element = box.current;
    if (element === null) return;
    const stop = followFonts(() =>
      setRoom((was) => {
        const name = sampled.current;
        const font = name?.isConnected ? fontOf(name) : was.font;
        return { ...was, font, drawn: was.drawn + 1 };
      }),
    );
    if (typeof ResizeObserver !== "function") return stop;
    const watch = new ResizeObserver((entries) => {
      const width = entries.at(-1)?.contentRect.width;
      if (width === undefined) return;
      setRoom((was) => (was.width === width ? was : { ...was, width }));
    });
    watch.observe(element);
    return () => {
      watch.disconnect();
      stop();
    };
  }, []);
  // A new value for each width, font or arrival, so each name in it draws once for it.
  const told = useMemo<Room>(
    () => ({ width: room.width, font: room.font, measure }),
    // `room.drawn` is what tells the names a face arrived.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [room.width, room.font, room.drawn, measure],
  );
  return (
    <div data-scope="list" data-part="cut-room" ref={box}>
      <SampleOf.Provider value={sample}>
        <RoomOf.Provider value={told}>{children}</RoomOf.Provider>
      </SampleOf.Provider>
    </div>
  );
}

/** **The room of the list around**: its width, its names' font and its measure, for a row that
 *  works out with `giveWay` what its other parts leave its name. */
export function useCutRoom(): Room {
  const room = useContext(RoomOf);
  if (room === null) throw new Error("CutWords is drawn inside a CutRoom, which measures its list");
  return room;
}

/**
 * **`text` cut to its room**, `less` px fewer than its list's width (what its row's padding and
 * other parts take, `giveWay`'s `nameRoom` taken from the width): for a row that says the name
 * whole in its tooltip while it is cut. Drawn whole until the list's width and font are known.
 */
export function useCutWords(text: string, less: number): Cut {
  const room = useCutRoom();
  if (room.width <= 0 || room.font === "")
    return { drawn: text, cut: false, clipped: false, width: 0 };
  return wordCut(text, Math.max(0, room.width - less), room.measure, room.font);
}

/**
 * **A name, cut at whole words to its list's room**, and heard whole. `less` is what the rest of
 * its line takes from the list's width (a row's padding, mark and trail: `room.width -
 * giveWay(…).nameRoom`), so it is always said: 0 only for a name that spans the whole room.
 */
export function CutWords({ text, less }: { text: string; less: number }) {
  const room = useCutRoom();
  const { drawn, cut, clipped } = useCutWords(text, less);
  const sample = useContext(SampleOf);
  const own = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    if (own.current !== null) sample?.(own.current);
  }, [sample]);
  return (
    <span
      ref={own}
      data-scope="list"
      data-part="cut-words"
      data-cut={cut || undefined}
      data-clipped={clipped || undefined}
      data-fitted={(room.width > 0 && room.font !== "") || undefined}
    >
      <span className="sr-only">{text}</span>
      <span aria-hidden="true">{drawn}</span>
    </span>
  );
}
