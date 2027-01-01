// PROTOTYPE (#10909), throwaway: never merged. What was in sight, for reading and for a yes: time counts only in a window
// that is in sight, and a long text is read when every part of it was in view for a second.
import { useEffect, useRef, useState, type RefObject } from "react";
import { put, q, readKey, type Ask, type FileChange } from "./queue";

export const inWindow = () => !document.hidden && document.visibilityState === "visible";
/** What of `el` its scrollers leave to be seen. */
export function viewOf(el: Element) {
  let top = 0, bottom = innerHeight;
  for (let at = el.parentElement; at; at = at.parentElement) {
    if (!/auto|scroll|hidden|clip/.test(getComputedStyle(at).overflowY)) continue;
    const box = at.getBoundingClientRect();
    top = Math.max(top, box.top); bottom = Math.min(bottom, box.bottom);
  }
  return { top, bottom };
}
/** Read before, and as it is now: other lines are another file. */
export const keyOf = (file: FileChange) => `${file.path}\n${file.lines.join("\n")}`;

const PART = 60;
/** ONE READER OF "IN VIEW", for Push, Merge, Allow and Done: a person could read it. A part counts only while all of it is in the window
 *  and nothing lies over it, at its left, middle and right; its longest line counts once its end was in view too. A second of that is read. */
type Part = { ms: number; end: boolean };
const PLANT = new URLSearchParams(location.search).get("plant") === "covered";
const sideways = (el: Element) => {
  let left = 0, right = innerWidth;
  for (let at = el.parentElement; at; at = at.parentElement) {
    if (!/auto|scroll|hidden|clip/.test(getComputedStyle(at).overflowX)) continue;
    const box = at.getBoundingClientRect();
    left = Math.max(left, box.left); right = Math.min(right, box.left + at.clientLeft + at.clientWidth);
  }
  return { left, right };
};
export class Reader {
  private had = new Map<string, { width: number; parts: Part[] }>();
  private last = performance.now();
  /** One look at all of them: which names are read, and the first part that is not. */
  look(all: Iterable<HTMLElement>) {
    const now = performance.now(), passed = Math.min(400, now - this.last);
    this.last = now;
    const names = new Map<string, boolean>();
    let gap: { el: HTMLElement; n: number; of: number; end: boolean } | undefined;
    for (const el of all) {
      const at = el.getBoundingClientRect(), view = viewOf(el), wide = sideways(el), name = el.dataset.readPart!, key = el.dataset.readKey ?? `${name}\n${el.textContent}`;
      // Another width breaks its lines elsewhere: then it is read anew. Only taller, as under a comment field, keeps what was read.
      const was = this.had.get(key), width = Math.round(at.width), many = Math.max(1, Math.ceil(at.height / PART));
      const parts = Array.from({ length: many }, (_, n) => (was?.width === width ? was.parts[n] : undefined) ?? { ms: 0, end: false });
      if (inWindow() && at.width > 0) parts.forEach((part, n) => {
        if (part.ms >= 1000 && part.end) return;
        const top = at.top + n * PART, bottom = Math.min(at.bottom, top + PART);
        if (top < view.top - 2 || bottom > view.bottom + 2) return;
        const from = Math.max(at.left, wide.left) + 4, to = Math.min(at.right, wide.right) - 4, ys = [top + Math.min(4, (bottom - top) / 2), (top + bottom) / 2, bottom - Math.min(4, (bottom - top) / 2)];
        const clear = PLANT || [from, (from + to) / 2, to].every((x) => ys.every((y) => { const over = document.elementFromPoint(x, y); return over !== null && (el.contains(over) || over.contains(el)); }));
        if (!clear) return;
        part.ms += passed;
        // A line that runs out of sight is read once it was scrolled to its end.
        part.end ||= ![...el.querySelectorAll<HTMLElement>("*")].some((one) => one.scrollWidth > one.clientWidth + 1 && /auto|scroll/.test(getComputedStyle(one).overflowX) && one.scrollLeft + one.clientWidth < one.scrollWidth - 2)
          && ![...el.children].some((one) => { const box = one.getBoundingClientRect(); return box.bottom > top && box.top < bottom && (one.querySelector("code") ?? one).getBoundingClientRect().right > wide.right + 2; });
      });
      if (at.width > 0) this.had.set(key, { width, parts });
      const n = parts.findIndex((one) => one.ms < 1000 || !one.end);
      if (n >= 0) gap ??= { el, n, of: parts.length, end: parts[n].ms >= 1000 };
      names.set(name, (names.get(name) ?? true) && n < 0);
    }
    return { read: [...names].filter(([, all_]) => all_).map(([name]) => name), gap };
  }
}
/** The same reader for a page: what was read is told once. */
export function useRead(box: RefObject<HTMLElement | null>, has: (name: string) => boolean, told: (names: string[]) => void) {
  const now = useRef({ has, told });
  now.current = { has, told };
  useEffect(() => {
    const reader = new Reader();
    const timer = setInterval(() => {
      if (!box.current) return;
      const { read } = reader.look([...box.current.querySelectorAll<HTMLElement>("[data-read-part]")].filter((one) => !now.current.has(one.dataset.readPart!)));
      if (read.length) now.current.told(read);
    }, 100);
    return () => clearInterval(timer);
  }, [box]);
}
/** Every part of each `[data-read-part]` was in view for a second. Gone past in a flick is not read, and nor is what stood
 *  under something else. `data-read-part` names what is read with it; more elements of one name are read together. */
export type Missing = { part: "first" | "last" | "middle" | "end"; go: () => void };
export const missingSays = (one: Missing) => (one.part === "end" ? "the end of its long lines" : one.part === "middle" ? "some of its lines" : `its ${one.part} lines`);
export function useSeen(ask: Ask, box: RefObject<HTMLElement | null>, ready: boolean): Missing | null {
  const [missing, setMissing] = useState<Missing | null>(null);
  useEffect(() => {
    if (!ready) return undefined;
    const reader = new Reader();
    const timer = setInterval(() => {
      if (!inWindow() || !box.current) return;
      const { read: names, gap } = reader.look(box.current.querySelectorAll<HTMLElement>("[data-read-part]"));
      const part = !gap ? undefined : gap.end ? "end" : gap.n < gap.of / 3 ? "first" : gap.n >= gap.of * 0.6 ? "last" : "middle";
      const go = () => {
        if (!gap) return;
        if (gap.end) { const wide = [gap.el, ...gap.el.querySelectorAll<HTMLElement>("*")].find((one) => one.scrollWidth > one.clientWidth + 1 && /auto|scroll/.test(getComputedStyle(one).overflowX)) ?? gap.el.closest<HTMLElement>(".pg-hunk"); wide?.scrollTo({ left: wide.scrollWidth }); return; }
        let at = gap.el.parentElement;
        while (at && !(/auto|scroll/.test(getComputedStyle(at).overflowY) && at.scrollHeight > at.clientHeight + 1)) at = at.parentElement;
        at?.scrollBy({ top: gap.el.getBoundingClientRect().top + gap.n * PART - at.getBoundingClientRect().top - 24 });
      };
      setMissing((was) => (was?.part === part ? (was && Object.assign(was, { go })) : part ? { part, go } : null));
      const read = names.map((name) => (name === "first" ? readKey(ask) : name));
      const mine = q().seen[ask.id] ?? [];
      if (!read.every((one) => mine.includes(one))) put((all) => ({ seen: { ...all.seen, [ask.id]: [...new Set([...(all.seen[ask.id] ?? []), ...read])] } }));
    }, 100);
    return () => clearInterval(timer);
  }, [ask, box, ready]);
  return missing;
}
