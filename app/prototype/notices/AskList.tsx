// PROTOTYPE (#10907), throwaway: never merged. Asks as a list: the few that matter most are open with
// their answers, the rest are rows. While the pointer or the keyboard is in it every ask keeps its
// place: an answered one leaves its room with a word in it, a new one comes last, and the foot says
// what is out of sight.
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Check, ChevronDown, Clock, TriangleAlert, X } from "lucide-react";
import { Mark } from "../calm/parts";
import { Shape } from "../calm/Shape";
import { PROJECTS } from "../world";
import { goAsks, waitingAway } from "../whole/store";
import { Icon, useAll, useLook } from "../whole/ui";
import { Busy, usePhase } from "./Act";
import { AskCard, isSmall, Left, Rich } from "./Card";
import { byKey, firstOf, goBack, keyTo } from "./place";
import { dismiss, hold, put, q, tooSoon, urgent, useQ, type Ask, type Ended, type Work } from "./queue";
import { switches } from "./switches";

const folds = (ask: Ask) => ask.long === true && ask.until === undefined && !isSmall(ask);
const ago = (since: number) => { const m = Math.round((Date.now() - since) / 60_000); return m < 1 ? "now" : m < 60 ? `${m} min` : `${Math.floor(m / 60)} h`; };

/** One place in the list. It is the place that is kept, not the ask: what stood in it may be over. */
type Slot = { ask: Ask; open: boolean; gone?: Ended; high?: number };
const idOf = (one: Slot) => one.ask.id;

export function AskList({ asks, overs, label = "Asks", from, few = 3, rest = 0, onRest, onEmpty, shut }: {
  asks: readonly Ask[]; /** Those whose time ran out here. */ overs: readonly Ended[]; label?: string;
  from: "asks" | "pane"; /** So many stand open. */ few?: number; rest?: number; onRest?: () => void;
  /** Nothing is left in it, and nobody is in it. */ onEmpty?: () => void;
  /** The first card's × closes the whole of it. */ shut?: () => void;
}) {
  const s = useAll();
  const all = useQ();
  const [, again] = useState(0);
  const redraw = useCallback(() => again((n) => n + 1), []);
  const box = useRef<HTMLDivElement>(null);
  const slots = useRef<Slot[]>([]);
  const heights = useRef(new Map<string, number>());
  const inside = useRef(false);
  const focused = useRef<string | null>(null);

  // ---- The places
  const held = slots.current.length > 0 && (inside.current || (box.current?.contains(document.activeElement) ?? false) || focused.current !== null);
  const was = slots.current;
  const next: Slot[] = [];
  if (held) {
    const live = new Map(asks.map((one) => [one.id, one]));
    for (const one of was) {
      const now = live.get(idOf(one));
      live.delete(idOf(one));
      if (now) { next.push({ ...one, ask: now, gone: undefined }); continue; }
      const gone = one.gone ?? all.ended.find((two) => two.ask.id === idOf(one));
      // Dismissed, it goes: that press was its own.
      if (gone && (gone.how === "answered" || all.ended.includes(gone))) next.push({ ...one, gone, high: one.high ?? heights.current.get(idOf(one)) });
    }
    for (const one of asks) if (live.has(one.id)) next.push({ ask: one, open: false });
  } else {
    asks.forEach((ask, at) => next.push({ ask, open: urgent(ask) || (switches.rest === "all" ? !folds(ask) : at === 0 || (at < few && !folds(ask))) }));
    for (const gone of overs) next.splice(Math.min(next.length, Math.max(0, was.findIndex((one) => idOf(one) === gone.ask.id))), 0, { ask: gone.ask, open: false, gone });
  }
  slots.current = next;
  const isOpen = (one: Slot) => all.turned[idOf(one)] ?? one.open;
  useLayoutEffect(() => {
    for (const el of box.current!.querySelectorAll<HTMLElement>("[data-ask]")) heights.current.set(el.dataset.ask!, el.offsetHeight);
  });
  // Left by both the pointer and the keyboard, it puts itself in order.
  useEffect(() => {
    const el = box.current!;
    let timer = 0;
    const settle = () => { clearTimeout(timer); timer = window.setTimeout(redraw, 120); };
    const enter = () => { inside.current = true; clearTimeout(timer); };
    const leave = () => { inside.current = false; settle(); };
    el.addEventListener("pointerenter", enter); el.addEventListener("pointerleave", leave); el.addEventListener("focusout", settle);
    if (el.matches(":hover")) inside.current = true;
    return () => { clearTimeout(timer); el.removeEventListener("pointerenter", enter); el.removeEventListener("pointerleave", leave); el.removeEventListener("focusout", settle); };
  }, [redraw]);
  const empty = asks.length === 0 && next.every((one) => one.gone?.how !== "over");
  useEffect(() => { if (empty && !inside.current) onEmpty?.(); });

  // ---- The keyboard
  useEffect(() => {
    const el = box.current!;
    const inn = (event: FocusEvent) => { focused.current = (event.target as Element).closest<HTMLElement>("[data-ask]")?.dataset.ask ?? null; };
    const out = (event: FocusEvent) => { if (event.relatedTarget && !el.contains(event.relatedTarget as Node)) focused.current = null; };
    const press = (event: PointerEvent) => { if (!el.contains(event.target as Node)) focused.current = null; };
    el.addEventListener("focusin", inn); el.addEventListener("focusout", out); addEventListener("pointerdown", press, true);
    return () => { el.removeEventListener("focusin", inn); el.removeEventListener("focusout", out); removeEventListener("pointerdown", press, true); };
  }, []);
  useLayoutEffect(() => {
    if (focused.current === null || document.activeElement !== document.body) return;
    const at = next.findIndex((one) => idOf(one) === focused.current);
    const gone = next[at]?.gone;
    if (at >= 0 && !gone) return;
    focused.current = null;
    // On to the next one's refusal, never to an Allow. A time that ran out was no answer, and a
    // pointer needs no place in the list: then the keyboard is back where it was.
    const to = byKey && gone?.how === "answered" ? [...next.slice(at + 1), ...next.slice(0, at).reverse()].find((one) => !one.gone) : undefined;
    if (to) keyTo(() => firstOf(box.current?.querySelector(`[data-ask="${idOf(to)}"]`)));
    else goBack();
  });

  // ---- What is out of sight
  const [out, setOut] = useState<{ below: number; soon: string | null }>({ below: 0, soon: null });
  const look = useCallback(() => {
    const el = box.current;
    if (!el) return;
    const view = el.getBoundingClientRect();
    const mine = slots.current.filter((one) => !one.gone);
    let below = 0;
    const seen: string[] = [];
    for (const one of mine) {
      const at = el.querySelector(`[data-ask="${idOf(one)}"]`)?.getBoundingClientRect();
      if (!at) continue;
      if (at.top > view.bottom - 20) below += 1;
      if (at.top >= view.top - 12 && Math.min(at.bottom, view.bottom) - at.top > Math.min(at.height, view.height) * 0.6) seen.push(idOf(one));
    }
    const soon = mine.filter((one) => urgent(one.ask)).sort((a, b) => a.ask.until! - b.ask.until!)[0];
    const now = { below, soon: soon && !seen.includes(idOf(soon)) ? idOf(soon) : null };
    setOut((had) => (had.below === now.below && had.soon === now.soon ? had : now));
    if (from === "asks" && q().inSight.join() !== seen.join()) put({ inSight: seen });
  }, [from]);
  useLayoutEffect(look);
  useEffect(() => {
    const el = box.current!;
    el.addEventListener("scroll", look);
    const seen = new ResizeObserver(look);
    seen.observe(el);
    return () => { el.removeEventListener("scroll", look); seen.disconnect(); if (from === "asks") put({ inSight: [] }); };
  }, [look, from]);
  const turn = (id: string, on: boolean) => {
    if (tooSoon()) return;
    hold();
    put((now) => ({ turned: { ...now.turned, [id]: on } }));
    keyTo(() => firstOf(box.current?.querySelector(`[data-ask="${id}"]`)));
  };
  const soon = out.soon === null ? undefined : next.find((one) => idOf(one) === out.soon)?.ask;
  const showSoon = () => {
    const id = out.soon!;
    put((now) => ({ turned: { ...now.turned, [id]: true } }));
    hold();
    keyTo(() => { const card = box.current?.querySelector<HTMLElement>(`[data-ask="${id}"]`); card?.scrollIntoView({ block: "nearest" }); return firstOf(card); });
  };
  return (
    <>
      <div
        ref={box} className="w-scroll w-cards n-asks" data-from={from} role="group" aria-label={label}
        onKeyDown={(event) => { if (event.key === "Escape" && !event.defaultPrevented && from === "asks") { event.stopPropagation(); focused.current = null; goBack(); } }}
      >
        {next.length === 0 && from === "asks" && <NoAsk every={rest} />}
        {next.map((one, at) => one.gone ? <Over key={idOf(one)} slot={one} who={from === "asks" ? s.chats[one.ask.chat ?? ""]?.name : undefined} />
          : isOpen(one) ? <AskCard key={idOf(one)} ask={one.ask} from={from} last={shut !== undefined && at === 0} close={shut && at === 0 ? shut : !one.open || (at > 0 && from === "pane") ? () => turn(idOf(one), false) : undefined} />
          : <Row key={idOf(one)} ask={one.ask} work={all.works[idOf(one)]} trouble={all.troubles[idOf(one)]} here={from === "pane"} open={() => turn(idOf(one), true)} />)}
        {rest > 0 && <button type="button" className="w-rest" onClick={() => { hold(); onRest?.(); }}>{rest} more in this project<span aria-hidden="true">›</span></button>}
      </div>
      {/* Always this high, so what it says moves nothing. */}
      <div className="n-below" data-from={from}>
        {soon ? <button type="button" data-soon="" onClick={showSoon}><Left until={soon.until!} /><span>{soon.short}</span><b>Show</b></button>
          : out.below > 0 && <button type="button" onClick={() => box.current?.scrollBy({ top: box.current.clientHeight - 60 })}><span>{out.below} more below</span><ChevronDown aria-hidden="true" /></button>}
      </div>
    </>
  );
}
/** Where an ask stood: its whole room while somebody is there, with what became of it. */
function Over({ slot: { ask, gone, high }, who }: { slot: Slot; who?: string }) {
  const over = gone!.how === "over";
  return (
    <div className="n-ghost" data-over={over || undefined} data-ghost={ask.id} style={high ? { blockSize: high } : undefined}>
      {over ? <Clock aria-hidden="true" /> : <Check aria-hidden="true" />}
      <span><b>{over ? ask.short : gone!.says}</b>{over ? <span>{gone!.says}</span> : who && <span>{who}</span>}</span>
      {over && <Icon size="sm" aria-label={`Dismiss: ${ask.short}`} icon={<X aria-hidden="true" />} onPress={() => { dismiss(ask.id); goBack(); }} />}
    </div>
  );
}
/** One closed ask: what it asks is whole, who asks may be cut. */
function Row({ ask, work, trouble, open, here }: { ask: Ask; work?: Work; trouble?: string; open: () => void; here: boolean }) {
  const s = useAll();
  const { theme } = useLook();
  const phase = usePhase(work?.since);
  const chat = ask.chat === null ? undefined : s.chats[ask.chat];
  const who = here ? "" : chat?.name ?? "This project";
  return (
    <button type="button" className="w-row n-row" data-ask={ask.id} aria-expanded="false" onClick={open}>
      <span className="n-row-mark">{phase === "marked" ? <Busy /> : trouble ? <Shape state="failed" alone /> : here ? <Shape state="needs" alone /> : chat ? <Mark who={chat.who} state="needs" theme={theme} /> : <TriangleAlert aria-hidden="true" />}</span>
      <span className="w-two">
        <span className="w-first">{ask.short}</span>
        {(work || trouble || ask.heavy || who) && <span className="w-second">{work ? `${work.working}…` : trouble ? <Rich text={trouble} /> : <>{ask.heavy && <b>{ask.heavy}</b>}{ask.heavy && who && ", "}{who}</>}</span>}
      </span>
      <span className="w-fact">{ask.until ? <Left until={ask.until} /> : ago(ask.since)}</span>
    </button>
  );
}
/** An empty scope never says that nothing waits while something does. */
function NoAsk({ every }: { every: number }) {
  const s = useAll();
  const away = waitingAway(s);
  if (every > 0) return <div className="w-empty"><p>Nothing here needs you.</p></div>;
  return (
    <>
      <div className="w-empty"><p>{away.length === 0 ? "Nothing needs you." : `Nothing in ${PROJECTS[s.project]} needs you.`}</p></div>
      {away.map(([project, n]) => <button key={project} type="button" className="w-rest" onClick={() => { goAsks(project); put({ scope: "project" }); }}>{n} in {PROJECTS[project]}<span aria-hidden="true">›</span></button>)}
    </>
  );
}
