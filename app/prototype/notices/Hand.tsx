// PROTOTYPE (#10907), throwaway: never merged. The one signal: a hand in the title bar.
import { useEffect, useRef, type ComponentPropsWithRef } from "react";
import { Hand } from "lucide-react";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { ends, get, set, showEnd, wsOf } from "../whole/store";
import { useAll, useLook } from "../whole/ui";
import { reduced } from "./Act";
import { byKey, firstOf, goBack, keyTo } from "./place";
import { inOrder, inScope, narrowest, put, q, urgent, useQ } from "./queue";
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

/** Asks opens at the narrowest scope that has a row of its own, what runs out first on top. From a
 *  terminal the keyboard goes to that terminal's own ask, else to the first one's refusal. */
export function openAsks(scope = narrowest(), own?: string) {
  const s = get();
  if (ends.on) showEnd("right", "asks");
  else if (s.right.low !== "asks") set({ right: { ...s.right, top: "asks" } });
  put({ scope });
  keyTo(() => {
    const column = document.querySelector('[aria-label="Attention"] .n-asks');
    const mine = own === undefined ? undefined : inOrder(q().asks.filter((one) => one.chat === own))[0];
    const to = (mine && column?.querySelector<HTMLElement>(`[data-ask="${mine.id}"]`)) ?? column?.querySelector<HTMLElement>("[data-ask], .w-rest");
    to?.scrollIntoView({ block: "nearest" });
    // ⌘⇧I is no Enter: it may go to the first answer. A pointer leaves the choice open.
    return (byKey ? firstOf(to) : to) ?? document.querySelector<HTMLElement>('[aria-label="Attention"] .w-scopes button');
  });
}
/** ⌘⇧I, from anywhere: to the asks, and from them back to where the keyboard was. */
export function turnAsks() {
  const on = document.activeElement;
  if (on?.closest('[data-view="asks"], .n-over')) return goBack();
  openAsks(narrowest(), on?.closest<HTMLElement>("[data-pane]")?.dataset.pane);
}
addEventListener("keydown", (event) => {
  if (!(event.metaKey || event.ctrlKey) || !event.shiftKey || event.key.toLowerCase() !== "i") return;
  event.preventDefault();
  event.stopPropagation();
  turnAsks();
}, true);
export function TheHand() {
  const s = useAll();
  const { choices } = useLook();
  const all = useQ();
  const mine = inScope(all.asks, s, "project");
  const far = all.asks.length - mine.length;
  const by = new Map<string, number>();
  for (const one of mine) { const ws = one.chat === null ? "This project's setup" : s.chats[one.chat]?.ws ?? ""; by.set(ws, (by.get(ws) ?? 0) + 1); }
  const list = [...by].sort(([a, n], [b, m]) => Number(b === wsOf(s)) - Number(a === wsOf(s)) || m - n);
  const n = mine.length;
  const soon = mine.find((one) => urgent(one));
  // Nothing opens by hover (#10903): the hand's tooltip is its name and its key.
  const tip = choices.card === "ask" ? "Asks, ⌘⇧I" : n === 0 ? (far > 0 ? `Nothing here. ${far} in other projects` : "Nothing needs you") : (
    <span className="w-hand-tip">
      {list.map(([ws, many]) => <span key={ws}><span>{ws}</span><span>{many}</span></span>)}
      {soon && <span><span>{soon.short}</span><Left until={soon.until!} /></span>}
      {far > 0 && <span className="w-hand-rest"><span>In other projects</span><span>{far}</span></span>}
      {s.quiet && <span className="w-hand-rest"><span>Quiet is on</span></span>}
    </span>
  );
  const says = n === 0 ? `Nothing needs you here${far > 0 ? `, ${far} in other projects` : ""}, open Asks` : `${n} need you, open Asks${s.quiet ? ". Quiet is on" : ""}`;
  return (
    <Tooltip tip={tip}>
      <HandButton n={n} mode={switches.hand} beat={q().hops} quiet={s.quiet} aria-label={says} onClick={() => openAsks()} nine={choices.count === "nine" || switches.count === "nine"} />
    </Tooltip>
  );
}
