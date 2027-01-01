// PROTOTYPE (#10909), throwaway. One rule for every list (attack 45): while the hand is in it, what comes in waits, and the heading says "3 new".
import { useCallback, useMemo, useReducer, useRef, type ReactNode } from "react";

/** What a person made by a press of their own comes at once, wherever the hand is. */
let pressed = -10_000;
addEventListener("pointerdown", () => { pressed = performance.now(); }, true);
addEventListener("keydown", (event) => { if (event.key === "Enter" || event.metaKey) pressed = performance.now(); }, true);
/** An act of the person's own that comes later than its press, as a name that is typed first. */
export const ownAct = () => { pressed = performance.now(); };
const OWN = 900, AFTER = 1000;

/** `keys`: also while the keyboard is in it. `key`: another place or another filter is another list, and nothing waits in it. */
export function useWaits(key: string, ids: readonly string[], keys = false): { box: (el: HTMLElement | null) => void; away: ReadonlySet<string>; says: ReactNode; /** The hand or the keyboard is in it, and no press of the person's own has just changed it. */ holds: boolean; /** Something else waits than a new row: it is drawn again once nobody is there. */ late: (is: boolean) => void } {
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const now = useRef({ key: "", known: new Set<string>(), away: new Set<string>(), inside: false, typed: false, late: false, timer: 0 }), it = now.current;
  const all = () => { for (const one of it.away) it.known.add(one); if (it.away.size) it.away = new Set(); };
  if (it.key !== key) { it.key = key; it.known = new Set(ids); it.away = new Set(); }
  else {
    // What has gone is new when it comes again.
    const here = new Set(ids); for (const one of it.known) if (!here.has(one)) it.known.delete(one);
    const own = performance.now() - pressed < OWN, fresh = ids.filter((one) => !it.known.has(one) && !it.away.has(one));
    if (fresh.length && (it.inside || it.typed) && !own && !PLANT) it.away = new Set([...it.away, ...fresh]); else for (const one of fresh) it.known.add(one);
    if ([...it.away].some((one) => !ids.includes(one))) it.away = new Set([...it.away].filter((one) => ids.includes(one)));
    if (!it.inside && !it.typed) all();
  }
  const ends = useRef<() => void>(undefined);
  const box = useCallback((el: HTMLElement | null) => {
    ends.current?.(); ends.current = undefined;
    if (!el) return;
    const state = now.current, enter = () => { state.inside = true; clearTimeout(state.timer); };
    const leave = () => { clearTimeout(state.timer); state.timer = window.setTimeout(() => { state.inside = false; if (state.away.size || state.late) redraw(); }, AFTER); };
    const comes = () => { state.typed = keys; }, goes = (event: FocusEvent) => { if (el.contains(event.relatedTarget as Node | null)) return; state.typed = false; if ((state.away.size || state.late) && !state.inside) redraw(); };
    if (el.matches(":hover")) enter();
    el.addEventListener("focusin", comes); el.addEventListener("focusout", goes);
    el.addEventListener("pointerenter", enter); el.addEventListener("pointerleave", leave);
    ends.current = () => { clearTimeout(state.timer); state.inside = false; state.typed = false; el.removeEventListener("focusin", comes); el.removeEventListener("focusout", goes); el.removeEventListener("pointerenter", enter); el.removeEventListener("pointerleave", leave); };
  }, [keys]);
  const says = it.away.size > 0 && <button type="button" className="w-new" onClick={() => { all(); redraw(); }}>{it.away.size} new</button>;
  return { box, away: it.away, says, holds: (it.inside || it.typed) && performance.now() - pressed >= OWN, late: (is) => { it.late = is; } };
}
type Row = { id: string; under?: readonly Row[] };
const flat = (list: readonly Row[], open: ReadonlySet<string>, out: string[] = []) => { for (const one of list) { out.push(one.id); if (one.under && open.has(one.id)) flat(one.under, open, out); } return out; };
/** One held list, for every list of rows (attack 63): while the hand or the keyboard is in it no row comes in, goes or changes its place. What a row says
 *  stays true. What is new waits behind "1 new"; what has gone or moved does so when nobody is there. Under a fold nothing moves, so nothing waits. */
export function useHeldRows<T extends Row>(key: string, next: readonly T[], open: ReadonlySet<string>, keys = true): { box: (el: HTMLElement | null) => void; says: ReactNode; rows: readonly T[] } {
  const ids = useMemo(() => flat(next, open), [next, open]), waits = useWaits(key, ids, keys);
  const was = useRef<{ key: string; rows: readonly T[] }>({ key: "", rows: [] }), made = useRef<{ from: unknown[]; rows: readonly T[] } | null>(null);
  const holds = waits.holds && was.current.key === key && !PLANT, from = [next, open, waits.away, holds, key];
  if (!made.current || made.current.from.some((one, at) => one !== from[at])) {
    let late = false;
    const merge = (old: readonly T[], now: readonly T[]): readonly T[] => {
      const here = now.filter((one) => !waits.away.has(one.id));
      if (!holds) return here.map((one) => (one.under && waits.away.size ? { ...one, under: merge([], one.under as readonly T[]) } : one));
      const by = new Map(here.map((one) => [one.id, one])), had = new Set(old.map((one) => one.id));
      const rows = old.map((one) => { const two = by.get(one.id); if (!two) { late = true; return one; } return two.under && open.has(two.id) ? { ...two, under: merge((one.under ?? []) as readonly T[], two.under as readonly T[]) } : two; });
      // What the person made by a press of their own is in no one's way: it comes where it belongs.
      here.forEach((one, at) => { if (!had.has(one.id)) rows.splice(Math.min(at, rows.length), 0, one); });
      if (rows.length === here.length && rows.some((one, at) => one.id !== here[at].id)) late = true;
      return rows;
    };
    const rows = merge(was.current.rows, next), same = rows.length === next.length && rows.every((one, at) => one === next[at]);
    made.current = { from, rows: same ? next : rows }; waits.late(late);
  }
  was.current = { key, rows: made.current.rows };
  return { box: waits.box, says: waits.says, rows: made.current.rows };
}
/** The old fault, for the check. */
const PLANT = new URLSearchParams(location.search).get("plant") === "slides";
