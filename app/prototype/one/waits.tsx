// PROTOTYPE (#10909), throwaway. One rule for every list (attack 45): while the hand is in it, what comes in waits, and the heading says "3 new".
import { useCallback, useReducer, useRef, type ReactNode } from "react";

/** What a person made by a press of their own comes at once, wherever the hand is. */
let pressed = -10_000;
addEventListener("pointerdown", () => { pressed = performance.now(); }, true);
addEventListener("keydown", (event) => { if (event.key === "Enter" || event.metaKey) pressed = performance.now(); }, true);
const OWN = 900, AFTER = 1000;

/** `keys`: also while the keyboard is in it. `key`: another place or another filter is another list, and nothing waits in it. */
export function useWaits(key: string, ids: readonly string[], keys = false): { box: (el: HTMLElement | null) => void; away: ReadonlySet<string>; says: ReactNode } {
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const now = useRef({ key: "", known: new Set<string>(), away: new Set<string>(), inside: false, typed: false, timer: 0 }), it = now.current;
  const all = () => { for (const one of it.away) it.known.add(one); if (it.away.size) it.away = new Set(); };
  if (it.key !== key) { it.key = key; it.known = new Set(ids); it.away = new Set(); }
  else {
    const own = performance.now() - pressed < OWN, fresh = ids.filter((one) => !it.known.has(one) && !it.away.has(one));
    if (fresh.length && (it.inside || it.typed) && !own) it.away = new Set([...it.away, ...fresh]); else for (const one of fresh) it.known.add(one);
    if ([...it.away].some((one) => !ids.includes(one))) it.away = new Set([...it.away].filter((one) => ids.includes(one)));
    if (!it.inside && !it.typed) all();
  }
  const ends = useRef<() => void>(undefined);
  const box = useCallback((el: HTMLElement | null) => {
    ends.current?.(); ends.current = undefined;
    if (!el) return;
    const state = now.current, enter = () => { state.inside = true; clearTimeout(state.timer); };
    const leave = () => { clearTimeout(state.timer); state.timer = window.setTimeout(() => { state.inside = false; if (state.away.size) redraw(); }, AFTER); };
    const comes = () => { state.typed = keys; }, goes = (event: FocusEvent) => { if (el.contains(event.relatedTarget as Node | null)) return; state.typed = false; if (state.away.size && !state.inside) redraw(); };
    if (el.matches(":hover")) enter();
    el.addEventListener("focusin", comes); el.addEventListener("focusout", goes);
    el.addEventListener("pointerenter", enter); el.addEventListener("pointerleave", leave);
    ends.current = () => { clearTimeout(state.timer); state.inside = false; state.typed = false; el.removeEventListener("focusin", comes); el.removeEventListener("focusout", goes); el.removeEventListener("pointerenter", enter); el.removeEventListener("pointerleave", leave); };
  }, [keys]);
  const says = it.away.size > 0 && <button type="button" className="w-new" onClick={() => { all(); redraw(); }}>{it.away.size} new</button>;
  return { box, away: it.away, says };
}
