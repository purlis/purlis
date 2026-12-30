// PROTOTYPE (#10909), throwaway: never merged. What was in sight, for reading and for a yes: time counts only in a window
// that is in sight, and a long text is read when every part of it was in view for a second.
import { useEffect, type RefObject } from "react";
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
/** Every part of each `[data-read-part]` was in view for a second. Gone past in a flick is not read, and nor is what stood
 *  under something else. `data-read-part` names what is read with it; more elements of one name are read together. */
export function useSeen(ask: Ask, box: RefObject<HTMLElement | null>, ready: boolean) {
  useEffect(() => {
    if (!ready) return undefined;
    const had = new Map<string, number[]>();
    let last = performance.now();
    const timer = setInterval(() => {
      const now = performance.now(), passed = Math.min(400, now - last);
      last = now;
      if (!inWindow() || !box.current) return;
      const names = new Map<string, boolean>();
      for (const el of box.current.querySelectorAll<HTMLElement>("[data-read-part]")) {
        const at = el.getBoundingClientRect(), view = viewOf(el);
        const name = el.dataset.readPart!, key = `${name}\n${el.textContent}`;
        const parts = had.get(key) ?? Array.from({ length: Math.max(1, Math.ceil(at.height / PART)) }, () => 0);
        const is = parts.map((ms, n) => {
          const middle = at.top + Math.min(at.height - 4, n * PART + PART / 2);
          if (ms >= 1000 || middle < view.top || middle > view.bottom) return ms;
          const over = document.elementFromPoint(at.left + Math.min(at.width / 2, 40), middle);
          return over && (el.contains(over) || over.contains(el)) ? ms + passed : ms;
        });
        had.set(key, is);
        names.set(name, (names.get(name) ?? true) && is.every((ms) => ms >= 1000));
      }
      const read = [...names].filter(([, all]) => all).map(([name]) => (name === "first" ? readKey(ask) : name));
      const mine = q().seen[ask.id] ?? [];
      if (!read.every((one) => mine.includes(one))) put((all) => ({ seen: { ...all.seen, [ask.id]: [...new Set([...(all.seen[ask.id] ?? []), ...read])] } }));
    }, 100);
    return () => clearInterval(timer);
  }, [ask, box, ready]);
}
