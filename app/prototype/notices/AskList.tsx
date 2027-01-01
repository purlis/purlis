// PROTOTYPE (#10907), throwaway: never merged. Asks as a list: the few that matter most are open with
// their answers, the rest are rows. While the pointer or the keyboard is in it every ask keeps its
// place: an answered one leaves its room with a word in it, a new one comes last, and the foot says
// what is out of sight.
import { CHANGED } from "./Changed";
import { plain } from "./raw";
import { sized } from "../one/still";
import { Fragment, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Check, ChevronDown, Clock, TriangleAlert, Undo2, X } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { Mark } from "../calm/parts";
import { Shape } from "../calm/Shape";
import { PROJECTS } from "../world";
import { backIn, goAsks, openChat, toTerminal, waitingAway, wsOf } from "../whole/store";
import { placeOf } from "../whole/place";
import { Icon, useAll, useLook } from "../whole/ui";
import { Busy, usePhase, useSign } from "./Act";
import { Alone, AskCard } from "./Ask";
import { Breaks, Command, holdsSays, Left, raw, Rich } from "./Card";
import { harmOf, onOneLine, isSmall, riskOf } from "./face";
import { byKey, goBack, hold, keyTo, pointerAt } from "./place";
import { dismiss, groupOf, holds, put, q, soonAway, twin, urgent, useQ, waited, type Ask, type Ended, type Work, refused, resting } from "./queue";
import { tellWhy } from "../one/leaders";
import { switches } from "./switches";

/** The calm card is short for every kind, so none of the first is a row for its length. */
const folds = (ask: Ask) => switches.look === "last" && ask.long === true && ask.until === undefined && !isSmall(ask);

/** One place in the list. It is the place that is kept, not the ask: what stood in it may be over. */
type Slot = { ask: Ask; /** Another asks the same in the same words: its chat's name stands first. Fixed while the list is held. */ twins?: boolean; open: boolean; gone?: Ended; high?: number; /** The heading above it. */ head?: string };
/** So long a receipt stands when nobody is in the list. */
const RECEIPT = 8000;
/** And at least so long, also when the pointer leaves while the answer is still at work. */
const SEEN = 4000;
/** So long after the hand left, nothing is held for it. */
const LEFT = 400;
/** What needs a second yes is reached on purpose, never by an answer to another one (189). */
const twice = (ask: Ask) => riskOf(ask) !== undefined || ["push", "merge", "tag", "release", "login", "secret", "run"].includes(ask.kind);
/** From this many on the order is said. */
const MANY = 8;
const idOf = (one: Slot) => one.ask.id;
/** A fault that a check plants to see that it finds it. */
const PLANT = new URLSearchParams(location.search).get("plant");

const lastAt = (all: readonly Slot[], is: (one: Slot) => boolean) => all.reduce((at, one, nth) => (is(one) ? nth : at), -1);
export function AskList({ asks, overs, label = "Asks", from, few = 3, rest = 0, restSays, onRest, onEmpty, shut }: {
  asks: readonly Ask[]; /** Those whose time ran out here. */ overs: readonly Ended[]; label?: string;
  from: "asks" | "pane"; /** So many stand open. */ few?: number; rest?: number; restSays?: string; onRest?: () => void;
  /** Nothing is left in it, and nobody is in it. */ onEmpty?: () => void;
  /** The first card's × closes the whole of it. */ shut?: () => void;
}) {
  const s = useAll();
  const all = useQ();
  const [, again] = useState(0);
  const redraw = useCallback(() => again((n) => n + 1), []);
  const box = useRef<HTMLDivElement>(null);
  /** The list and its foot: both are "in it". */
  const area = useRef<HTMLDivElement>(null);
  const slots = useRef<Slot[]>([]);
  const heights = useRef(new Map<string, number>());
  /** Until when it stays as it is, a second after the pointer or the keyboard left it. */
  const still = useRef(0);
  /** What came while somebody was here, and was not in sight yet: said on the head's line. */
  const came = useRef<string[]>([]);
  /** Answered ones whose room was given back, once they had gone out of sight above. */
  const slim = useRef(new Set<string>());
  const inside = useRef(false);
  /** Receipts that had their time, or were left by the pointer. */
  const read = useRef(new Set<string>());
  const focused = useRef<string | null>(null);
  /** The pointer left the list: the room of what was answered closes, also while the keyboard rests in it. */
  const close = useRef(false);
  /** The hand has left, 400 ms ago: nothing is held any more, and no room is kept for what was answered (70.3). */
  const letGo = useRef(false);
  /** The next ask would stand below the edge: the room goes now, also under the hand. */
  const full = useRef(false);

  /** Headings or none: decided as the list opens, kept until it is empty. A number never changes the shape of an open list (attack 29). */
  const parted = useRef<boolean | null>(null);
  if (asks.length === 0) parted.current = null; else if (parted.current === null || PLANT === "heads") parted.current = asks.length > MANY;
  const headed = parted.current === true;

  /** Where an ask with a time comes in while somebody is here: the first below the hand, so it never ends at the bottom edge (70.3). */
  const belowHand = (all_: readonly Slot[]): number => {
    const hand = inside.current ? pointerAt().y : undefined, el = box.current;
    const under = hand === undefined || !el ? -1 : lastAt(all_, (one) => { const at = el.querySelector(`[data-ask="${idOf(one)}"], [data-ghost="${idOf(one)}"]`)?.getBoundingClientRect(); return at !== undefined && at.top <= hand; });
    const on = under >= 0 ? under : all_.findIndex((one) => idOf(one) === focused.current);
    return on >= 0 ? on + 1 : lastAt(all_, (one) => one.open && !one.gone) + 1;
  };

  // ---- The places
  // Scrolled, somebody reads here: what is in sight stays as it is, card or row, until the list is opened again or stands at its top (attack 55).
  const reading = (box.current?.scrollTop ?? 0) > 0 && slots.current.some((one) => !one.gone && asks.some((two) => two.id === idOf(one)));
  const held = slots.current.length > 0 && !letGo.current && (reading || inside.current || performance.now() < still.current || (area.current?.contains(document.activeElement) ?? false) || focused.current !== null);
  const was = slots.current;
  const next: Slot[] = [];
  if (held) {
    const live = new Map(asks.map((one) => [one.id, one]));
    // The answer just given stays under the hand that gave it; only older ones make room (70.3).
    const newest = PLANT === "slidesunder" ? undefined : all.ended.filter((two) => two.how === "answered" && was.some((one) => idOf(one) === two.ask.id)).sort((a, b) => b.at - a.at)[0]?.ask.id;
    for (const one of was) {
      const now = live.get(idOf(one));
      live.delete(idOf(one));
      if (now) { next.push({ ...one, ask: now, gone: undefined }); continue; }
      const gone = all.ended.find((two) => two.ask.id === idOf(one)) ?? (one.gone && { ...one.gone, says: "Dismissed", how: "answered" as const });
      // However it went, also dismissed: its room stays while the hand is here.
      if (full.current && gone?.how === "answered" && idOf(one) !== newest && !box.current?.querySelector(`[data-ghost="${idOf(one)}"]`)?.contains(document.activeElement)) continue;
      const shuts = close.current && gone?.how === "answered" && Date.now() - gone.at > SEEN && !box.current?.querySelector(`[data-ghost="${idOf(one)}"]`)?.contains(document.activeElement);
      if (gone && !shuts) next.push({ ...one, gone, high: one.high ?? heights.current.get(idOf(one)) });
    }
    // What ran out in another project is said at the end, where it moves nothing.
    for (const gone of overs) if (gone.ask.project !== s.project && !next.some((one) => idOf(one) === gone.ask.id)) next.push({ ask: gone.ask, open: false, gone });
    let first = headed;
    for (const one of asks) if (live.has(one.id)) { if (urgent(one)) { next.splice(belowHand(next), 0, { ask: one, twins: twin(one), open: false }); came.current.push(one.id); continue; } next.push({ ask: one, twins: twin(one), open: false, head: first && !was.some((two) => two.head === "Came just now") ? "Came just now" : undefined }); first = false; came.current.push(one.id); }
  } else {
    // What the person opened keeps its ×: a title that wraps again would move what is under it.
    const mine = (id: string) => all.turned[id] === true && was.some((one) => idOf(one) === id && !one.open);
    // A card in sight stays a card, whatever comes in: it lost its button as ten asks came at once (attack 55). Scrolled, all of it is held.
    const stays = (id: string) => was.some((one) => idOf(one) === id && one.open && !one.gone);
    asks.forEach((ask, at) => next.push({ ask, twins: twin(ask), open: !mine(ask.id) && (stays(ask.id) || urgent(ask) || (switches.rest === "all" ? !folds(ask) : at === 0 || (at < few && !folds(ask)))) }));
    if (headed) for (const [at, one] of next.entries()) if (at === 0 || groupOf(one.ask) !== groupOf(next[at - 1].ask)) one.head = groupOf(one.ask);
    else { const first = next.find((one) => resting(one.ask)); if (first) first.head = "Stopped"; }
    // Every answer leaves the same receipt where its ask stood, also one that was given on the page of its changes (attack 23).
    if (close.current || letGo.current) for (const one of all.ended) if (letGo.current || Date.now() - one.at > SEEN) read.current.add(one.ask.id);
    if (from === "asks") for (const [at, one] of was.entries()) {
      const gone = all.ended.find((two) => two.ask.id === idOf(one) && two.how === "answered");
      if (gone && !read.current.has(idOf(one)) && Date.now() - gone.at < RECEIPT) next.splice(Math.min(at, next.length), 0, { ask: one.ask, open: false, gone });
    }
    if (from === "asks") for (const gone of all.ended) if (gone.ask.id.startsWith("own-") && gone.ask.project === s.project && !read.current.has(gone.ask.id) && Date.now() - gone.at < RECEIPT && !next.some((one) => idOf(one) === gone.ask.id)) next.push({ ask: gone.ask, open: false, gone });
    for (const gone of overs) if (gone.ask.project !== s.project) next.push({ ask: gone.ask, open: false, gone }); else next.splice(0, 0, { ask: gone.ask, open: false, gone }); // Nobody is at the list: what ran out meanwhile stands on top.
  }
  if (!held) came.current = [];
  close.current = false; full.current = false;
  slots.current = next;
  const receipt = held ? undefined : next.find((one) => one.gone?.how === "answered")?.gone;
  useEffect(() => { if (!receipt) return undefined; const timer = setTimeout(redraw, Math.max(50, RECEIPT - (Date.now() - receipt.at) + 30)); return () => clearTimeout(timer); }, [receipt, redraw]);
  const isOpen = (one: Slot) => all.turned[idOf(one)] ?? one.open;
  useLayoutEffect(() => {
    for (const el of box.current!.querySelectorAll<HTMLElement>("[data-ask]")) heights.current.set(el.dataset.ask!, el.offsetHeight);
  });
  // One was answered. By key the next row below it opens at once. By the pointer it stays a row while the hand is in the list: every
  // row under it would drop away from the hand, and "Deny" would stand where a row stood (attack 55). It opens when the hand has left.
  const went = useRef(new Set<string>()), later = useRef<string | null>(null), left = useRef(false);
  useLayoutEffect(() => {
    const at = next.findIndex((one) => one.gone?.how === "answered" && !went.current.has(idOf(one)));
    for (const one of next) if (one.gone) went.current.add(idOf(one)); else went.current.delete(idOf(one));
    if (at < 0) {
      const waits = left.current && !inside.current ? next.find((one) => idOf(one) === later.current && !one.gone) : undefined;
      if (!waits) return;
      later.current = null;
      if (isOpen(waits) || all.turned[idOf(waits)] !== undefined) return;
      waits.open = true;
      return redraw();
    }
    const to = next.slice(at + 1).find((one) => !one.gone && !isOpen(one) && all.turned[idOf(one)] === undefined);
    const row = to && box.current!.querySelector(`[data-ask="${idOf(to)}"]`)?.getBoundingClientRect();
    if (to && inside.current && !byKey && PLANT !== "opens") { later.current = idOf(to); return; }
    if (!to || !row || (inside.current && !byKey && pointerAt().y >= row.top)) return;
    to.open = true;
    redraw();
  });
  // Answered one after another, the kept rooms fill the column: the next ask never ends up below the edge for them (70.3).
  useLayoutEffect(() => {
    const at = PLANT === "keepsroom" ? -1 : lastAt(next, (one) => one.gone?.how === "answered") >= 0 ? next.findIndex((one) => !one.gone) : -1, to = at < 0 ? undefined : next.slice(lastAt(next, (one) => one.gone?.how === "answered") + 1).find((one) => !one.gone) ?? next[at];
    const row = to && box.current!.querySelector(`[data-ask="${idOf(to)}"]`)?.getBoundingClientRect(), view = box.current!.getBoundingClientRect();
    const rooms = next.filter((one) => one.gone?.how === "answered"), newest = PLANT === "slidesunder" ? undefined : rooms.reduce<Slot | undefined>((last, one) => !last || (one.gone as { at: number }).at > (last.gone as { at: number }).at ? one : last, undefined);
    const room = rooms.filter((one) => one !== newest && !slim.current.has(idOf(one)) && !box.current!.querySelector(`[data-ghost="${idOf(one)}"]`)?.contains(document.activeElement)).length;
    if (!row || room === 0 || row.top < view.bottom - 72) return;
    full.current = true;
    redraw();
  });
  // Left by both the pointer and the keyboard, it puts itself in order.
  useEffect(() => {
    const el = area.current!;
    let timer = 0;
    const typing = () => document.activeElement?.matches("textarea, input") === true && el.contains(document.activeElement);
    /** Nobody is in it: the pointer is out, and the keyboard is out too, or only rests where an answer by the pointer left it. */
    const free = () => !inside.current && !typing() && (!byKey || !el.contains(document.activeElement));
    const settle = () => {
      clearTimeout(timer); still.current = performance.now() + LEFT;
      timer = window.setTimeout(() => { if (free() && PLANT !== "keepsroom") { letGo.current = true; left.current = true; still.current = 0; } redraw(); }, LEFT + 20);
    };
    const back = () => { letGo.current = false; };
    const enter = () => { inside.current = true; left.current = false; back(); clearTimeout(timer); };
    const leave = () => { inside.current = false; settle(); };
    el.addEventListener("pointerenter", enter); el.addEventListener("pointerleave", leave); el.addEventListener("focusout", settle); el.addEventListener("keydown", back);
    if (el.matches(":hover")) inside.current = true;
    return () => { clearTimeout(timer); el.removeEventListener("pointerenter", enter); el.removeEventListener("pointerleave", leave); el.removeEventListener("focusout", settle); el.removeEventListener("keydown", back); };
  }, [redraw]);
  const empty = asks.length === 0 && next.every((one) => !one.gone || one.gone.how === "answered");
  useEffect(() => { if (empty && !inside.current) onEmpty?.(); });

  // ---- The keyboard
  useLayoutEffect(() => {
    const el = area.current!;
    // The card may have taken the keyboard before this listens for it.
    if (el.contains(document.activeElement)) focused.current = document.activeElement!.closest<HTMLElement>("[data-ask]")?.dataset.ask ?? null;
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
    // Not by an answer, or by a no: it stays on the word that says how it ended.
    if (at >= 0 && (gone!.how !== "answered" || (from === "asks" && refused(gone!)))) return keyTo(() => box.current?.querySelector<HTMLElement>(`[data-ghost="${idOf(next[at])}"]`));
    // Answered, by key or pointer: on to the next ask itself, never to one of its answers.
    const to = [...next.slice(at + 1), ...next.slice(0, Math.max(0, at)).reverse()].find((one) => !one.gone && !twice(one.ask));
    if (to) keyTo(() => box.current?.querySelector<HTMLElement>(`[data-ask="${idOf(to)}"]`));
    else goBack(true, from === "asks");
  });
  // The last answer hands the keyboard back as it is pressed, so what is typed right after it is the
  // terminal's from its first letter. What can be stopped keeps it, for Stop.
  const handed = useRef(0);
  useLayoutEffect(() => {
    const id = area.current!.contains(document.activeElement) ? document.activeElement!.closest<HTMLElement>("[data-ask]")?.dataset.ask : undefined;
    const work = id === undefined ? undefined : all.works[id];
    if (!work?.ends || handed.current === work.since) return;
    handed.current = work.since;
    if (work.stop || next.some((one) => !one.gone && idOf(one) !== id)) return;
    focused.current = null;
    goBack(true, from === "asks");
  });

  // ---- What is out of sight
  const [out, setOut] = useState<{ below: number; soon: string | null }>({ below: 0, soon: null });
  const look = useCallback(() => {
    const el = box.current;
    if (!el) return;
    const view = el.getBoundingClientRect();
    // The room of an answered one goes when it is out of sight above, and what is in sight stays where it is.
    const holes = [...el.querySelectorAll<HTMLElement>("[data-ghost]")].filter((one) => !slim.current.has(one.dataset.ghost!) && one.offsetHeight > 60 && one.getBoundingClientRect().bottom < view.top);
    if (holes.length > 0) {
      const high = el.scrollHeight;
      for (const one of holes) { slim.current.add(one.dataset.ghost!); one.style.blockSize = ""; }
      el.scrollTop -= high - el.scrollHeight;
    }
    const mine = slots.current.filter((one) => !one.gone);
    let below = 0;
    const seen: string[] = [];
    for (const one of mine) {
      const at = el.querySelector(`[data-ask="${idOf(one)}"]`)?.getBoundingClientRect();
      if (!at) continue;
      if (at.top > view.bottom - 20) below += 1;
      if (at.top >= view.top - 12 && Math.min(at.bottom, view.bottom) - at.top > Math.min(at.height, view.height) * 0.6) seen.push(idOf(one));
    }
    // The row that says how many wait elsewhere is under the edge too.
    const others = el.querySelector(".w-rest");
    if (rest > 0 && others && others.getBoundingClientRect().top > view.bottom - 20) below += rest;
    const soon = mine.filter((one) => urgent(one.ask)).sort((a, b) => a.ask.until! - b.ask.until!)[0];
    const now = { below, soon: soon && !seen.includes(idOf(soon)) ? idOf(soon) : null };
    setOut((had) => (had.below === now.below && had.soon === now.soon ? had : now));
    if (from === "asks" && q().inSight.join() !== seen.join()) put({ inSight: seen });
    came.current = came.current.filter((id) => !seen.includes(id) && mine.some((one) => idOf(one) === id));
    if (from === "asks" && q().came.join() !== came.current.join()) put({ came: [...came.current] });
  }, [from, rest]);
  // The list was scrolled and something came in above: the card that stood first in sight stands where it stood.
  const first = useRef<{ id: string; top: number } | null>(null), ids = useRef("");
  useLayoutEffect(() => {
    const el = box.current!, now = next.map(idOf).join("\n"), came_ = ids.current !== "" && ids.current !== now, had = first.current;
    ids.current = now;
    const row = came_ && had && el.scrollTop > 0 && el.querySelector(`[data-ask="${had.id}"]`);
    if (row) el.scrollTop += row.getBoundingClientRect().top - el.getBoundingClientRect().top - had.top;
  });
  const mark = () => { const el = box.current; if (!el) return; const top = el.getBoundingClientRect().top, one = [...el.querySelectorAll<HTMLElement>("[data-ask]")].find((two) => two.getBoundingClientRect().top >= top - 1); first.current = one ? { id: one.dataset.ask!, top: one.getBoundingClientRect().top - top } : null; };
  useEffect(() => { const el = box.current!; el.addEventListener("scroll", mark); return () => el.removeEventListener("scroll", mark); }, []);
  useLayoutEffect(mark);
  // The part below took room and gave it back: the list stands again where the hand had put it, not where it was cut off (attack 45, 5).
  useEffect(() => {
    const el = box.current!; let wanted = el.scrollTop, cut = -1;
    let high = el.clientHeight;
    // Another size cut it off, not the hand: also where the browser says so before the size is known here (attack 55).
    const on = () => { if (el.clientHeight !== high) { high = el.clientHeight; if (el.scrollTop < wanted) { cut = el.scrollTop; return; } } if (el.scrollTop !== cut) { wanted = el.scrollTop; cut = -1; } };
    const seen = new ResizeObserver(() => { high = el.clientHeight; if (el.scrollTop < wanted) { el.scrollTop = wanted; cut = el.scrollTop < wanted ? el.scrollTop : -1; } });
    el.addEventListener("scroll", on); seen.observe(el);
    return () => { el.removeEventListener("scroll", on); seen.disconnect(); };
  }, []);
  useLayoutEffect(look);
  useEffect(() => {
    const el = box.current!;
    el.addEventListener("scroll", look);
    const seen = sized(look);
    seen.observe(el);
    return () => { el.removeEventListener("scroll", look); seen.disconnect(); if (from === "asks") put({ inSight: [], came: [] }); };
  }, [look, from]);
  const turn = (id: string, on: boolean) => {
    hold();
    put((now) => ({ turned: { ...now.turned, [id]: on } }));
    keyTo(() => box.current?.querySelector<HTMLElement>(`[data-ask="${id}"]`));
    if (!on) return;
    // Opened, it stands wholly in view: the list scrolls by what is missing and no more, so its row goes no further than it must.
    const until = performance.now() + 300;
    const show = () => {
      const list = box.current, card = list?.querySelector(`[data-ask="${id}"]`);
      if (!list || !card) return;
      const view = list.getBoundingClientRect(), at = card.getBoundingClientRect(), low = Math.min(at.bottom + 8 - view.bottom, at.top - view.top - 8);
      if (low > 0) list.scrollTop += low;
      if (performance.now() < until) requestAnimationFrame(show);
    };
    requestAnimationFrame(show);
  };
  // What the foot says as the pointer or the keyboard comes to it is what a press does, until it is left.
  const [kept, setKept] = useState<{ soon: string | null } | null>(null);
  const keep = () => setKept((was) => was ?? (out.soon || out.below ? { soon: out.soon } : null));
  // One ask alone in a pane's card has no bar: it would lie over its own answers.
  const footSoon = from === "pane" && next.length < 2 ? null : kept ? kept.soon : out.soon !== null && came.current.includes(out.soon) ? null : out.soon;
  const backs = from === "asks" ? backIn(s, s.project) : [];
  const away = from === "asks" ? soonAway(all.asks, s) : [];
  const soon = footSoon === null ? undefined : next.find((one) => idOf(one) === footSoon)?.ask;
  const showSoon = () => {
    const id = footSoon!;
    put((now) => ({ turned: { ...now.turned, [id]: true } }));
    keyTo(() => { const card = box.current?.querySelector<HTMLElement>(`[data-ask="${id}"], [data-ghost="${id}"]`); card?.scrollIntoView({ block: "nearest" }); return card; });
  };
  return (
    <div ref={area} className="n-area">
      <div
        ref={box} className="w-scroll w-cards n-asks" data-from={from} data-many={next.length > 1 || undefined} role="group" aria-label={label} tabIndex={-1}
        onKeyDown={(event) => { if (event.key === "Escape" && !event.defaultPrevented && from === "asks") { event.stopPropagation(); focused.current = null; goBack(); } }}
      >
        {next.length === 0 && from === "asks" && !(rest === 0 && backs.length > 0) && <NoAsk every={rest} />}
        {next.map((one, at) => <Fragment key={idOf(one)}>{one.head && <h3 className="n-head">{one.head}</h3>}{one.gone ? <Over slot={slim.current.has(idOf(one)) ? { ...one, high: undefined } : one} who={from === "asks" ? s.chats[one.ask.chat ?? ""]?.name : undefined} />
          : isOpen(one) ? <AskCard ask={one.ask} from={from} last={shut !== undefined && at === 0} close={shut && at === 0 ? shut : !one.open || (at > 0 && from === "pane") ? () => turn(idOf(one), false) : undefined} />
          : <Alone instead={<AskCard ask={{ ...one.ask, lost: true }} from={from} />}><Row ask={one.ask} twins={one.twins} work={all.works[idOf(one)]} trouble={all.troubles[idOf(one)] ?? all.stops[idOf(one)]?.says} here={from === "pane"} open={() => turn(idOf(one), true)} /></Alone>}</Fragment>)}
        {backs.map((one) => <button key={one.id} type="button" className="w-rest" data-back={one.id} onClick={() => { hold(); openChat(one.id); toTerminal(); }}><Shape state="needs" alone /> {one.name}: {one.doing}<span aria-hidden="true">›</span></button>)}
        {rest > 0 && <button type="button" className="w-rest" onClick={() => { hold(); onRest?.(); }}>{restSays ?? `${rest} waiting in this project`}<span aria-hidden="true">›</span></button>}
      </div>
      {/* Always this high, so what it says moves nothing. */}
      <div className="n-below" data-from={from} onPointerEnter={keep} onPointerLeave={() => setKept(null)} onFocus={keep} onBlur={(event) => { if (!event.currentTarget.matches(":hover")) setKept(null); }}>
        {!soon && away.length > 0 ? <button type="button" data-soon="" onClick={() => { goAsks(away[0].project); put({ scope: "project" }); }}><Left until={away[0].until!} /><span>{away.length} in {PROJECTS[away[0].project]}</span><b>Show</b></button>
          : soon ? <button type="button" data-soon="" onClick={showSoon}><Left until={soon.until!} /><span><Breaks text={soon.short} /></span><b>Show</b></button>
          : (from === "asks" || next.length > 1) && (out.below > 0 || kept) && <button type="button" onClick={() => box.current?.scrollBy({ top: box.current.clientHeight - 60 })}><span>{out.below > 0 ? `${out.below} more below` : "The end of the list"}</span><ChevronDown aria-hidden="true" /></button>}
      </div>
    </div>
  );
}
/** Where an ask stood: its whole room while somebody is there, with what became of it. */
function Over({ slot: { ask, gone, high }, who }: { slot: Slot; who?: string }) {
  const all_ = useAll(), far = ask.project !== all_.project;
  // Told why already: the way to tell it goes.
  const wroteNow = all_.wrote[ask.chat ?? ""], wroteThen = useRef(wroteNow);
  const { how, says } = gone!;
  const answered = how === "answered";
  const sign = useSign(ask.id);
  return (
    <div className="n-ghost" data-over={how === "over" || undefined} data-ghost={ask.id} data-rest="" tabIndex={-1} role="group" aria-label={`${ask.short}: ${says.replaceAll("`", "")}`} style={high ? { blockSize: high } : undefined}>
      {how === "over" ? <Clock aria-hidden="true" /> : sign ? <Busy /> : answered ? <Check aria-hidden="true" /> : <Undo2 aria-hidden="true" />}
      <span><b>{answered ? says.startsWith("Answered: ") ? <span className="n-gave"><span>Answered:</span><span dir="auto"><Rich text={says.slice(10)} /></span></span> : <Rich text={says} /> : <Breaks text={raw(ask.short)} />}</b>{answered ? <span>{["push", "merge", "tag", "release"].includes(ask.kind) ? who ?? ask.where : <><Breaks text={raw(ask.short)} />{who && `, ${who}`}</>}{gone!.draft && ". Your draft is kept in Log"}</span> : <span>{far && `In ${PROJECTS[ask.project]}. `}{says}</span>}</span>
      {who !== undefined && refused(gone!) && wroteThen.current === wroteNow && <Button size="sm" variant="ghost" onPress={() => { hold(); tellWhy(ask.chat!); }}>Tell it why</Button>}
      {how === "over" && <Icon size="sm" aria-label={`Dismiss: ${ask.short}`} icon={<X aria-hidden="true" />} onPress={(event) => { const inList = event.target.closest('[data-view="asks"]') !== null; hold(); dismiss(ask.id); goBack(true, inList); }} />}
    </div>
  );
}
/** One closed ask: what it asks is whole, who asks may be cut. */
function Row({ ask, twins, work, trouble, open, here }: { ask: Ask; twins?: boolean; work?: Work; trouble?: string; open: () => void; here: boolean }) {
  const s = useAll();
  const { theme } = useLook();
  const phase = usePhase(work?.since);
  const sign = useSign(ask.id);
  const chat = ask.chat === null ? undefined : s.chats[ask.chat];
  const alike = !here && twins === true, who = here || alike ? "" : chat?.name ?? (ask.chat === null ? "This project" : "Its chat is gone");
  const draft = useQ().drafts[ask.id]?.trim(), changed = useQ().changed[ask.id] !== undefined;
  const held = holds(ask), harm = harmOf(ask)?.replace(": ", " ");
  return (
    <button type="button" className="w-row n-row" data-ask={ask.id} aria-expanded="false" onClick={open}>
      <span className="n-row-mark">{phase === "marked" || sign ? <Busy /> : trouble ? <Shape state="failed" alone /> : here ? <Shape state="needs" alone /> : chat ? <Mark who={chat.who} state="needs" theme={theme} /> : <TriangleAlert aria-hidden="true" />}</span>
      <span className="w-two">
        <span className="w-first">{alike && `${chat?.name ?? "A chat that is gone"}: `}{ask.command ? <Command text={raw(onOneLine(ask))} /> : <Breaks text={raw(ask.short)} />}</span>
        {(work || trouble || changed || resting(ask) || ask.heavy || harm || who || draft || held > 0) && <span className="w-second n-row-who"><span>{work ? `${work.working}…` : trouble ? <Rich text={trouble} /> : <>{[resting(ask) && "Stopped by you", changed && <b key="changed">{CHANGED}</b>, (ask.heavy || harm) && <b key="heavy" className="n-row-harm">{plain((ask.heavy ?? harm!).replaceAll("`", "")).replaceAll("\uE000", "`")}</b>, draft && <b key="draft">Draft</b>, held > 0 && holdsSays(held), who].filter(Boolean).map((one, at) => <Fragment key={at}>{at > 0 && ", "}{one}</Fragment>)}</>}</span>{!here && chat && placeOf(s, chat) && <span className="n-row-ws">in {chat.ws}</span>}</span>}
      </span>
      <span className="w-fact">{ask.until ? <Left until={ask.until} /> : ask.late ? "Timed out" : waited(ask.since)}</span>
    </button>
  );
}
/** An empty scope never says that nothing waits while something does. */
function NoAsk({ every }: { every: number }) {
  const s = useAll();
  const away = waitingAway(s);
  const all = useQ();
  if (every > 0) return <div className="w-empty"><p>{all.scope === "chat" ? "Nothing in view." : `Nothing in ${wsOf(s)}.`}</p></div>;
  return (
    <>
      <div className="w-empty"><p>{away.length === 0 ? "Nothing needs you." : `Nothing in ${PROJECTS[s.project]} needs you.`}</p></div>
      {away.map(([project, n]) => <button key={project} type="button" className="w-rest" onClick={() => { goAsks(project); put({ scope: "project" }); }}>{n} in {PROJECTS[project]}{soonAway(all.asks, s).filter((one) => one.project === project).slice(0, 1).map((one) => <Left key={one.id} until={one.until!} />)}<span aria-hidden="true">›</span></button>)}
    </>
  );
}
