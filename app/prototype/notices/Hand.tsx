// PROTOTYPE (#10907), throwaway: never merged. The one signal: a hand in the title bar.
import { useEffect, useRef, type ComponentPropsWithRef } from "react";
import { Hand } from "lucide-react";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { ends, get, set, showEnd, wsOf } from "../whole/store";
import { PROJECTS } from "../world";
import { useAll, useLook } from "../whole/ui";
import { reduced } from "./Act";
import { goBack, keyTo } from "./place";
import { inOrder, inScope, narrowest, put, q, soonAway, urgent, useQ } from "./queue";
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

export function HandButton({ n, mode, beat, quiet, nine, ref, ...rest }: ComponentPropsWithRef<"button"> & {
  n: number; mode: string; /** Moves once each time it goes up. */ beat: number; quiet?: boolean; nine?: boolean;
}) {
  const button = useRef<HTMLButtonElement>(null);
  const was = useRef(beat);
  const had = useRef(n);
  // One fewer: the hand lowers for a moment.
  useEffect(() => {
    const fell = n < had.current;
    had.current = n;
    if (fell && !quiet && !reduced() && !document.hidden) button.current!.querySelector("svg")!.animate([{ translate: "0 0" }, { translate: "0 3px" }, { translate: "0 0" }], { duration: 200, easing: "ease-out" });
  }, [n, quiet]);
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
      <Hand aria-hidden="true" />{n > 0 && <span>{nine && n > 9 ? "9+" : n > 99 ? "99+" : n}</span>}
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
    return keyTo(() => document.querySelector<HTMLElement>(`[data-view="asks"] [data-ask="${next.id}"]`));
  }
  if (!on?.matches(".w-rest") && (!inside || document.querySelector('[data-view="asks"] .w-rest'))) {
    openAsks(scope);
    return keyTo(() => { const line = document.querySelector<HTMLElement>('[data-view="asks"] .w-rest'); line?.scrollIntoView({ block: "nearest" }); return line ?? document.querySelector<HTMLElement>('[data-view="asks"] .w-scopes button'); });
  }
  walked.clear();
  return goBack();
}
export function TheHand() {
  const s = useAll();
  const { choices } = useLook();
  const all = useQ();
  const mine = inScope(all.asks, s, "project");
  const far = all.asks.length - mine.length;
  const by = new Map<string, number>();
  for (const one of mine) { const ws = one.chat === null ? "This project's setup" : s.chats[one.chat]?.ws ?? ""; by.set(ws, (by.get(ws) ?? 0) + 1); }
  const list = [...by].sort(([a, n], [b, m]) => Number(b === wsOf(s)) - Number(a === wsOf(s)) || m - n);
  const run = soonAway(all.asks, s), n = mine.length + run.length;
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
  const says = n === 0 ? `Nothing needs you here${far > 0 ? `, ${far} in other projects` : ""}, open Asks` : `${n} ${n === 1 ? "needs" : "need"} you${run.length ? `, ${run.length} of ${run.length === 1 ? "it" : "them"} in ${PROJECTS[run[0].project]}` : ""}, open Asks${s.quiet ? ". Quiet is on" : ""}`;
  return (
    <Tooltip tip={tip}>
      <HandButton n={n} mode={switches.hand} beat={q().hops} quiet={s.quiet} aria-label={says} onClick={() => openAsks()} nine={choices.count === "nine" || switches.count === "nine"} />
    </Tooltip>
  );
}
