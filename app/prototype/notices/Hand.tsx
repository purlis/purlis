// PROTOTYPE (#10907), throwaway: never merged. The one signal: a hand in the title bar.
import { useEffect, useRef, useState, type ComponentPropsWithRef } from "react";
import { Hand } from "lucide-react";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { ends, get, set, showEnd, wsOf } from "../whole/store";
import { PROJECTS } from "../world";
import { useAll, useLook } from "../whole/ui";
import { reduced } from "./Act";
import { goBack, keyTo } from "./place";
import { needsYou, inOrder, inScope, narrowest, put, q, soonAway, urgent, useQ } from "./queue";
import { Left } from "./Card";
import { switches } from "./switches";

/** Three small hops, 900 ms: the hand moves, its ground and number stay. */
const HOPS: Keyframe[] = [
  { transform: "none" }, { transform: "translateY(-4px)", offset: 0.17 }, { transform: "none", offset: 0.33 }, { transform: "translateY(-3px)", offset: 0.5 },
  { transform: "none", offset: 0.67 }, { transform: "translateY(-1px)", offset: 0.83 }, { transform: "none" },
];
/** The maintainer's first words: it blinks. Five seconds and no more, since what blinks longer has
 *  to have a way to stop it (WCAG 2.2.2), and once a second is far under what can cause harm. */
const BLINK: Keyframe[] = [{ opacity: 1 }, { opacity: 1, offset: 0.45 }, { opacity: 0.2, offset: 0.55 }, { opacity: 0.2, offset: 0.9 }, { opacity: 1 }];

export function HandButton({ n, time, mode, beat, quiet, nine, ref, ...rest }: ComponentPropsWithRef<"button"> & {
  n: number; /** What runs out first and is not in sight: its time stands where the number does. */ time?: string; mode: string; /** Moves once each time it goes up. */ beat: number; quiet?: boolean; nine?: boolean;
}) {
  const button = useRef<HTMLButtonElement>(null);
  const was = useRef(beat);
  useEffect(() => {
    if (was.current === beat) return;
    was.current = beat;
    if (quiet || reduced() || document.hidden) return;
    if (mode === "hop") button.current!.querySelector("svg")!.animate(HOPS, { duration: 900, easing: "ease-in-out" });
    if (mode === "blink") button.current!.animate(BLINK, { duration: 1000, iterations: 5 });
  }, [beat, mode, quiet]);
  return (
    <button
      // The tooltip hands its own props and ref through.
      {...rest} ref={(on) => { button.current = on; if (typeof ref === "function") ref(on); else if (ref) ref.current = on; }}
      type="button" className="w-hand" data-lit={n > 0 || undefined} data-quiet={quiet || undefined}>
      <Hand aria-hidden="true" />{n > 0 && <span data-time={time ? "" : undefined}>{time ?? (nine && n > 9 ? "9+" : n > 99 ? "99+" : n)}</span>}
    </button>
  );
}

/** Asks opens at the narrowest scope that holds all the hand counted, what runs out first on top. From a
 *  terminal the keyboard goes to that terminal's own ask, else to the first one's refusal. */
export function openAsks(scope = narrowest(), own?: string) {
  const s = get();
  if (ends.on) showEnd("right", "asks");
  else if (s.right.low !== "asks") set({ right: { ...s.right, top: "asks" } });
  put({ scope });
  keyTo(() => {
    const column = document.querySelector('[aria-label="Attention"] .n-asks');
    const mine = own === undefined ? undefined : inOrder(q().asks.filter((one) => one.chat === own))[0];
    // On the ask itself, by key or by pointer: Enter there answers nothing.
    return (mine && column?.querySelector<HTMLElement>(`[data-ask="${mine.id}"]`)) ?? column?.querySelector<HTMLElement>("[data-ask], .w-rest") ?? document.querySelector<HTMLElement>('[aria-label="Attention"] .w-scopes button');
  });
}
/** Those this walk was at. A walk ends where it began, in the terminal. */
const walked = new Set<string>();
/** ⌘⇧I, from anywhere: to the next ask in the chosen view, then its last line; and when
 *  none is left, back to where the keyboard was. */
export function inWalk() {
  const on = document.activeElement;
  const at = on?.closest<HTMLElement>("[data-ask], [data-ghost]");
  const inside = on?.closest('[data-view="asks"]') != null;
  if (!inside) walked.clear();
  if (at) walked.add(at.dataset.ask ?? at.dataset.ghost!);
  const s = get();
  const own = inside ? undefined : on?.closest<HTMLElement>("[data-pane]")?.dataset.pane;
  const mine = own === undefined ? undefined : inOrder(q().asks.filter((one) => one.chat === own && !walked.has(one.id)))[0];
  // Only in the view the person chose. At its end the line that says what waits beside it, then back to where the keyboard was (189).
  const scope = q().scope, seen = inScope(q().asks, s, scope);
  const next = seen.find((one) => one.id === mine?.id) ?? seen.find((one) => !walked.has(one.id));
  if (next) {
    walked.add(next.id);
    openAsks(scope);
    return keyTo(() => { const card = document.querySelector<HTMLElement>(`[data-view="asks"] [data-ask="${next.id}"]`); card?.scrollIntoView({ block: "nearest" }); return card; });
  }
  if (!on?.matches(".w-rest") && (!inside || document.querySelector('[data-view="asks"] .w-rest'))) {
    openAsks(scope);
    return keyTo(() => { const line = document.querySelector<HTMLElement>('[data-view="asks"] .w-rest'); line?.scrollIntoView({ block: "nearest" }); return line ?? document.querySelector<HTMLElement>('[data-view="asks"] .w-scopes button'); });
  }
  walked.clear();
  return goBack();
}
/** Its row can be read now: not scrolled away, not closed, and nothing lies over it. */
function rowInSight(id: string) {
  const row = document.querySelector(`[data-view="asks"] [data-ask="${id}"]`), at = row?.getBoundingClientRect();
  if (!row || !at || at.width === 0 || document.hidden) return false;
  const seen = (x: number, y: number) => { const on = document.elementFromPoint(x, y); return on !== null && row.contains(on); };
  const left = row.querySelector(".n-left")?.getBoundingClientRect();
  return seen(at.left + at.width / 2, at.top + Math.min(12, at.height / 2)) && (!left || seen(left.left + left.width / 2, left.top + left.height / 2));
}
const warned = new Set<string>();
/** What runs out within five minutes and cannot be seen, and its time as the hand says it. Read twice a second, drawn when it changes. */
function useRunsOut(): { id: string; time: string } | null {
  const [now, setNow] = useState<{ id: string; time: string } | null>(null);
  useEffect(() => {
    const look = () => {
      const s = get(), all = q().asks.filter((one) => urgent(one) && !q().works[one.id]).sort((a, b) => a.until! - b.until!);
      // The first that is NOT in sight: one in sight says its own time.
      const first = all.find((one) => !(one.project === s.project && rowInSight(one.id))), left = first ? Math.ceil((first.until! - Date.now()) / 1000) : 0;
      const to = first && left > 0 ? { id: first.id, time: left < 100 ? `${left} s` : `${Math.round(left / 60)} min` } : null;
      setNow((was) => (was?.id === to?.id && was?.time === to?.time ? was : to));
      // Its beginning was said when it came. Once more near the end, wherever its row is.
      for (const one of all) { const rest = Math.ceil((one.until! - Date.now()) / 1000); if (rest > 0 && rest <= 15 && !warned.has(one.id)) { warned.add(one.id); put({ said: `${one.short.replaceAll("`", "")}: it runs out in ${rest} seconds` }); } }
    };
    look();
    const timer = setInterval(look, 500);
    return () => clearInterval(timer);
  }, []);
  return now;
}
/** To the ask itself, wherever it is. */
function openOne(id: string) {
  const ask = q().asks.find((one) => one.id === id);
  if (!ask) return openAsks();
  if (ask.project !== get().project) set({ project: ask.project });
  put((was) => ({ turned: { ...was.turned, [id]: true } }));
  openAsks("project");
  return keyTo(() => { const card = document.querySelector<HTMLElement>(`[data-view="asks"] [data-ask="${id}"]`); card?.scrollIntoView({ block: "nearest" }); return card; });
}
export function TheHand() {
  const out = useRunsOut();
  const s = useAll();
  const { choices } = useLook();
  const all = useQ();
  const mine = inScope(all.asks, s, "project");
  const far = all.asks.length - mine.length;
  const by = new Map<string, number>();
  for (const one of mine) { const ws = one.chat === null ? "This project's setup" : s.chats[one.chat]?.ws ?? ""; by.set(ws, (by.get(ws) ?? 0) + 1); }
  const list = [...by].sort(([a, n], [b, m]) => Number(b === wsOf(s)) - Number(a === wsOf(s)) || m - n);
  const run = soonAway(all.asks, s), n = needsYou(all.asks, s);
  const soon = mine.find((one) => urgent(one)) ?? run[0];
  // Nothing opens by hover (#10903): the hand's tooltip is its name and its key.
  const tip = choices.card === "ask" ? "Asks, ⌘⇧I" : n === 0 ? (far > 0 ? `Nothing here. ${far} in other projects` : "Nothing needs you") : (
    <span className="w-hand-tip">
      {list.map(([ws, many]) => <span key={ws}><span>{ws}</span><span>{many}</span></span>)}
      {soon && <span><span>{soon.short}</span><Left until={soon.until!} /></span>}
      {far > 0 && <span className="w-hand-rest"><span>In other projects</span><span>{far}</span></span>}
      {s.quiet && <span className="w-hand-rest"><span>Quiet is on</span></span>}
    </span>
  );
  const says = n === 0 ? `Nothing needs you here${far > 0 ? `, ${far} in other projects` : ""}, open Asks` : `${n} ${n === 1 ? "needs" : "need"} you${run.length ? `, ${run.length === 1 ? "one" : run.length} of them in ${PROJECTS[run[0].project]}` : ""}${out ? ", one runs out soon, open it" : ", open Asks"}${s.quiet ? ". Quiet is on" : ""}`;
  return (
    <span className="w-hand-room"><Tooltip tip={tip}>
      <HandButton n={n} time={out?.time} mode={switches.hand} beat={q().hops} quiet={s.quiet} aria-label={says} onClick={() => (out ? openOne(out.id) : openAsks())} nine={choices.count === "nine" || switches.count === "nine"} />
    </Tooltip></span>
  );
}
