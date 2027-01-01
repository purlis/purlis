// PROTOTYPE (#10909), throwaway: never merged. Tabs that belong to what they open, in three ways:
// `join` the open tab and the frame are one shape, `inside` the tabs are the frame's first line,
// `head` the tab is the pane's own head. `tabs.css` draws them; `Work.tsx` asks `useTabs()` what a pane's
// head still has to say. No name is said twice: one pane's name is in its tab, a split's in its panes.
import { movedJustNow, sized } from "../one/still";
import { Dot, ForWhom, placeOf } from "./place";
import { useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { ShieldOff, ChevronDown, Pin, Plus, X } from "lucide-react";
import { Mark } from "../calm/parts";
import { SAID, Shape } from "../calm/Shape";
import { markOf } from "./finished";
import { called, type Chat } from "./data";
import { factOf, ICONS, kindOf, kindSays, openPage } from "./pages";
import { closeTab, dropTab, get, panesOf, pinnedFirst, saidIn, set, showTab, takeHome, emptyTab, tabOf, tabsOf, wsOf, type Pane, type Tab } from "./store";
import { Icon, More, useAll, useLook } from "./ui";

/** What a tab or a head shows first: a persona's mark, or a page's icon. */
export function Lead({ chat }: { chat: Chat }) {
  const { theme, choices } = useLook();
  const page = kindOf(chat.id);
  if (page === "persona" && choices.persona === "square") return <Mark who={chat.name} theme={theme} />;
  return page ? <span className="w-page-icon">{ICONS[page]}</span> : <Mark who={chat.who} state={markOf(get(), chat)} theme={theme} />;
}

/** `many=20`, `panes=1|2|4`, `pages=1` in the address: what the tabs have to hold. */
export function furnish(asked: URLSearchParams) {
  const s = get();
  const front = tabOf(s);
  if (!front) return;
  const base = { project: s.project, ws: wsOf(s) };
  const chats = { ...s.chats };
  let tabs = [...s.tabs];
  const mine = s.order.filter((id) => s.chats[id].project === s.project && s.chats[id].ws === base.ws && ["working", "needs", "waiting", "idle", "failed"].includes(s.chats[id].state));
  const panes = Number(asked.get("panes"));
  if (panes) {
    const ids = [front.focus, ...mine.filter((id) => id !== front.focus)].slice(0, panes);
    const line = (some: Pane[], dir: "row" | "column"): Pane => (some.length === 1 ? some[0] : { kind: "split", dir, share: 1 / some.length, a: some[0], b: line(some.slice(1), dir) });
    const as = (id: string): Pane => ({ kind: "chat", id });
    const tree = panes === 4 ? line([line([as(ids[0]), as(ids[2])], "column"), line([as(ids[1]), as(ids[3])], "column")], "row") : line(ids.map(as), "row");
    tabs = tabs.map((one) => (one.id === front.id ? { ...one, tree } : one));
  }
  const want = Number(asked.get("many"));
  const here = () => tabs.filter((one) => one.project === base.project && one.ws === base.ws);
  if (want && want < here().length) { const keep = [front.id, ...here().map((one) => one.id).filter((id) => id !== front.id)].slice(0, want); tabs = tabs.filter((one) => !here().includes(one) || keep.includes(one.id)); }
  const held = new Set(here().flatMap((one) => panesOf(one.tree)));
  for (const id of s.order.filter((id) => !held.has(id) && s.chats[id].project === s.project)) {
    if (!want || here().length >= want) break;
    chats[id] = { ...chats[id], ws: base.ws };
    tabs.push({ id: `tab-${id}`, ...base, tree: { kind: "chat", id }, focus: id });
  }
  set({ chats, tabs });
  // `opens=file|diff|note|persona|table|vault|browser|shell|saving|skills`, and `beside=1` for a split.
  const page = asked.get("opens");
  const keys = { file: "src/basket/keep.ts", diff: "basket-survives-a-reload", note: "Baskets are kept for 30 days", persona: "steward", table: "all", saving: "all", skills: "all", vault: "staging-databases", browser: "Your basket", shell: "web-shop" } as const;
  if (page !== null && page in keys) openPage(page as keyof typeof keys, keys[page as keyof typeof keys], undefined, asked.has("beside"));
}

/** Whether the tabs are joined, and what a pane's own head still says: all, what it does, or nothing. */
export function useTabs(tab: Tab | undefined): { way: string; head: "full" | "doing" | "none" } {
  const { choices } = useLook();
  const single = tab?.tree.kind === "chat";
  return { way: choices.tabs, head: single && choices.tabs === "head" ? "none" : "full" };
}

/** Whether the open tab is at the very left, where the frame has a round corner: then both have one edge. */
export function useJoin() {
  useLayoutEffect(() => {
    const look = () => {
      const frame = document.querySelector<HTMLElement>(".w-panes");
      const work = document.querySelector<HTMLElement>(".w-work");
      if (!frame || !work) return;
      const tab = document.querySelector<HTMLElement>(".w-tab[data-on]");
      work.dataset.first = String(tab !== null && Math.abs(tab.getBoundingClientRect().left - frame.getBoundingClientRect().left) < 2);
    };
    look();
    const seen = sized(look);
    for (const one of document.querySelectorAll(".w-panes, .w-tab")) seen.observe(one);
    return () => seen.disconnect();
  });
}

/** A tab taken by the pointer goes along the strip; a line shows where it will stand. */
function useDrag() {
  const [drag, setDrag] = useState<{ id: string; by: number; before: string | null } | null>(null);
  const take = (event: PointerEvent<HTMLElement>, id: string) => {
    if (event.button !== 0 || (event.target as Element).closest(".w-tab-close")) return;
    const from = event.clientX;
    const strip = event.currentTarget.parentElement!;
    let held: { before: string | null } | null = null;
    const mine = get().tabs.find((one) => one.id === id)!;
    const move = (e: globalThis.PointerEvent) => {
      const by = e.clientX - from;
      if (held === null && Math.hypot(by, e.clientY - event.clientY) < 6) return;
      // Over a pane of the tab in front: it would open beside it, on the right or below.
      const pane = mine.tree.kind === "chat" && tabOf(get())?.id !== id ? document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>(".w-pane") : null;
      const box = pane?.getBoundingClientRect();
      const drop = pane && box ? { pane: pane.dataset.pane!, dir: (e.clientY - box.top) / box.height > 0.6 ? "column" as const : "row" as const } : null;
      const was = get().drop;
      if (was?.pane !== drop?.pane || was?.dir !== drop?.dir) set({ drop });
      const others = [...strip.querySelectorAll<HTMLElement>(".w-tab")].filter((one) => one.dataset.tab !== id);
      held = { before: others.find((one) => { const r = one.getBoundingClientRect(); return e.clientX < r.left + r.width / 2; })?.dataset.tab ?? null };
      setDrag({ id, by, before: held.before });
    };
    const end = (e: Event) => {
      removeEventListener("pointermove", move); removeEventListener("pointerup", end, true); removeEventListener("pointercancel", end, true); removeEventListener("keydown", stop, true);
      setDrag(null);
      if (held === null) return;
      const no = (press: Event) => { press.stopPropagation(); press.preventDefault(); };
      addEventListener("click", no, { capture: true, once: true });
      setTimeout(() => removeEventListener("click", no, true));
      if (e.type === "pointerup" && get().drop) dropTab(id);
      else if (e.type === "pointerup") place(id, held.before);
      if (get().drop) set({ drop: null });
    };
    const stop = (e: globalThis.KeyboardEvent) => { if (e.key === "Escape") { e.stopPropagation(); end(e); } };
    addEventListener("pointermove", move); addEventListener("pointerup", end, true); addEventListener("pointercancel", end, true); addEventListener("keydown", stop, true);
  };
  return { drag, take };
}
/** A tab before another, or last. */
function place(id: string, before: string | null) {
  const s = get();
  const one = s.tabs.find((tab) => tab.id === id)!;
  const rest = s.tabs.filter((tab) => tab.id !== id);
  const at = before === null ? rest.length : rest.findIndex((tab) => tab.id === before);
  set({ tabs: [...rest.slice(0, at), one, ...rest.slice(at)] });
}

/** Kept for the pane's buttons, whatever is in front and in a split too, so that a press moves no tab (159, M1). Full; without the two
 *  Split buttons, which stand in ⋯ too; without the ring's figure. It gives way step by step, for all the tabs of a workspace at once. */
const ACTS = [312, 256, 228] as const;
/** And where only one tab would fit: Interrupt and the count of files share one place. */
const FEWEST = 200;
/** The +, and the gaps between the strip's parts. */
const REST = 52;
/** A tab is as wide as its name, at most this, and at least 120 px of the name, or 96 where only one would fit. */
const MOST = 280, SPLIT = 41;
const pen = document.createElement("canvas").getContext("2d")!;
/** The widths of these tabs in this room: each its own, the widest cut first; or none, where they do not fit. */
function share(own: number[], least: number[], room: number) {
  const free = room - 2 * (own.length - 1);
  if (own.reduce((sum, one) => sum + one, 0) <= free) return own;
  if (least.reduce((sum, one, at) => sum + Math.min(one, own[at]), 0) > free) return undefined;
  let low = 0, high = MOST;
  const at = (cap: number) => own.map((one, n) => Math.min(one, Math.max(cap, least[n])));
  for (let n = 0; n < 12; n += 1) { const cap = (low + high) / 2; if (at(cap).reduce((sum, one) => sum + one, 0) <= free) low = cap; else high = cap; }
  return at(low).map(Math.floor);
}
/** A tab that is one pane is its head: the fact, or what was just done; "No sandbox" never gives way. */
function Fact({ chat, on }: { chat: Chat; on: boolean }) {
  const s = useAll();
  const page = kindSays(chat.id) !== undefined, place = placeOf(s, chat);
  return (
    <span className="w-tab-fact">
      {place && <span className="w-in-place" title={`Go to ${place}`}><Dot ws={place} /><span>in {place}</span></span>}
      <span className="w-tab-doing">{on && s.result && !s.result.undo && saidIn(s.result, chat.id) ? s.result.says : page ? factOf(chat.id, s) : chat.doing}</span>
      {!page && chat.open ? <span className="w-tab-open"><ShieldOff aria-hidden="true" />No sandbox</span> : null}
    </span>
  );
}
export function Joined({ actions }: { actions?: ReactNode }) {
  const s = useAll();
  const { choices } = useLook();
  const all = pinnedFirst(tabsOf(s));
  const front = tabOf(s);
  const box = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState(800);
  const { drag, take } = useDrag();
  const two = choices.tabs === "head";
  useLayoutEffect(() => {
    const look = () => setRoom(box.current!.clientWidth);
    look();
    const seen = sized(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, []);
  const split = front !== undefined && front !== null && panesOf(front.tree).length > 1;
  // Measured as the front one is drawn, so that being in front changes no width.
  const [, fonts] = useState(false);
  useLayoutEffect(() => { void document.fonts.ready.then(() => fonts(true)); }, []);
  const family = box.current ? getComputedStyle(box.current).fontFamily : "sans-serif";
  const ownOf = (one: Tab) => { pen.font = `600 13px ${family}`; return Math.min(MOST, Math.max(120, Math.ceil(pen.measureText(called(s.chats[one.focus], s.wrote)).width) + (one.pinned ? 70 : 58) + (panesOf(one.tree).length > 1 ? SPLIT : 0))); };
  const leastOf = (one: Tab, name: number) => name + (one.pinned ? 68 : 56) + (panesOf(one.tree).length > 1 ? SPLIT : 0);
  useJoin();
  // The one in front and those with a hand stay out while they fit, then those that were out: a choice moves none.
  const at = all.findIndex((one) => one.id === front?.id);
  const hand = (one: Tab) => panesOf(one.tree).some((id) => markOf(s, s.chats[id]) === "needs");
  // Each workspace's own: those in sight stay in sight, and one chosen from the menu takes the place of one that does not wait.
  const where = `${s.project}/${front ? s.chats[front.focus]?.ws : ""}`;
  const was = useRef<Record<string, string[]>>({});
  const stays = (one: Tab) => was.current[where]?.includes(one.id);
  const rank = (one: Tab) => (one.id === front?.id ? 0 : stays(one) ? (hand(one) || one.pinned ? 1 : 2) : hand(one) ? 3 : 4);
  const ranked = [...all].sort((one, two) => rank(one) - rank(two) || all.indexOf(one) - all.indexOf(two));
  // All of them with every button; else fewer buttons; then "3 more", and at last only its number.
  const fitting = (some: Tab[], free: number, name: number) => share(some.map(ownOf), some.map((one) => leastOf(one, name)), free);
  let acts: number = ACTS[2], short = false, out: Tab[] = [], widths: number[] = [];
  const whole = ACTS.find((one) => fitting(all, room - REST - one, 144));
  const spare = room - REST - ACTS[2];
  const seek = (free: number, name: number) => { for (let n = all.length - 1; n > 0; n -= 1) { const some = ranked.slice(0, n).sort((a, b) => all.indexOf(a) - all.indexOf(b)), got = fitting(some, free, name); if (got) return { some, got }; } return undefined; };
  if (whole !== undefined) { acts = whole; out = all; widths = fitting(all, room - REST - whole, 144)!; }
  else {
    const wide = seek(spare - 92, 120), tight = (wide?.some.length ?? 0) < 2 ? seek(spare + ACTS[2] - FEWEST - 60, 90) : undefined;
    // One order, once: the buttons, then the word "more", then the tabs. The word never comes back in a narrower window.
    short = (wide?.some.length ?? 0) < 2;
    const now = (short ? tight : wide) ?? { some: ranked.slice(0, 1), got: [Math.max(120, spare + ACTS[2] - FEWEST - 60)] };
    if (short || wide === undefined) acts = FEWEST;
    // The tabs fill what they have, so that "3 more" and + stand where they stood when another comes out of the menu.
    const has = (short || wide === undefined ? spare + ACTS[2] - FEWEST - 60 : spare - 92) - 2 * (now.some.length - 1);
    const left = Math.max(0, has - now.got.reduce((sum, one) => sum + one, 0));
    out = now.some; widths = now.got.map((one, n) => one + Math.floor(left / now.got.length) + (n < left % now.got.length ? 1 : 0));
  }
  const wideOf = new Map(out.map((one, n) => [one.id, widths[n]]));
  const shown = all.filter((one) => wideOf.has(one.id));
  useLayoutEffect(() => { was.current[where] = shown.map((one) => one.id); movedJustNow(box.current!.querySelector<HTMLElement>('[aria-label="New tab"]')); });
  const rest = all.filter((one) => !shown.includes(one));
  const waits = rest.some((one) => panesOf(one.tree).some((id) => ["needs", "stuck", "failed"].includes(s.chats[id].state)));
  const walk = (event: KeyboardEvent) => {
    if (!front) return;
    if (event.key === "Delete" || event.key === "Backspace") return closeTab(front.id);
    const to = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    if (event.altKey) {
      // ⌥ and an arrow move the tab itself, as the pointer does.
      const next = all[at + (to > 0 ? 2 : -1)];
      if (all[at + to]) place(front.id, next?.id ?? null);
    } else showTab(all[(at + to + all.length) % all.length].id, true);
    requestAnimationFrame(() => box.current?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus());
  };
  return (
    <div className="w-strip" ref={box} data-slim={acts <= ACTS[2] || undefined} data-few={acts < ACTS[2] || undefined} data-tight={acts < ACTS[0] || undefined} data-short={short || undefined}>
      <div role="tablist" aria-label="Chats in tabs" onKeyDown={walk}>
        {shown.map((tab) => {
          const chat = s.chats[tab.focus];
          const on = tab.id === front?.id;
          const panes = panesOf(tab.tree);
          const at = placeOf(s, chat);
          const said = panes.length > 1 ? `${chat.name} +${panes.length - 1}, a split of ${panes.length} panes: ${panes.map((id) => s.chats[id].name).join(", ")}` : `${chat.name}${two ? ` ${kindSays(chat.id) ? factOf(chat.id, s) : `${at ? `in ${at}, ` : ""}${chat.doing}`}${chat.open ? ", No sandbox" : ""}` : ""}, ${kindSays(chat.id) ?? SAID[markOf(s, chat)]}`;
          return (
            <span
              className="w-tab" role="presentation" key={tab.id} data-tab={tab.id} data-unsaved={panes.some((id) => s.unsaved.includes(id)) || undefined} data-on={on || undefined} data-split={panes.length > 1 || undefined} data-head={(two && on && panes.length === 1) || undefined} data-quiet={(!on && panes.length === 1 && ["idle", "hibernated"].includes(chat.state)) || undefined}
              data-dragged={drag?.id === tab.id || undefined} data-before={(drag !== null && drag.before === tab.id) || undefined} data-after={(drag !== null && drag.before === null && tab === shown.filter((one) => one.id !== drag.id).at(-1)) || undefined}
              style={{ "--each": `${wideOf.get(tab.id)}px`, ...(drag?.id === tab.id ? { "--by": `${drag.by}px` } : {}) } as CSSProperties} onPointerDown={(event) => take(event, tab.id)}
            >
              <button type="button" role="tab" aria-selected={on} tabIndex={on ? 0 : -1} onClick={(event) => (on && (event.target as Element).closest(".w-in-place") ? takeHome(chat.id) : showTab(tab.id))} onAuxClick={(event) => event.button === 1 && closeTab(tab.id)} aria-label={`${said}${panes.some((id) => s.unsaved.includes(id)) ? ", not saved" : ""}${tab.pinned ? ", pinned" : ""}`}>
                {panes.length > 1
                  // The pane in front, and how many stand beside it: one of them that needs you has its hand here.
                  ? <span className="w-tab-panes"><Lead chat={chat} /><span className="w-tab-words"><span className="w-tab-name" dir="auto">{called(chat, s.wrote)}</span></span>{" "}<small>+{panes.length - 1}{panes.some((id) => id !== tab.focus && s.chats[id].state === "needs") && <Shape state="needs" alone />}</small></span>
                  : <><Lead chat={chat} /><span className="w-tab-words"><span className="w-tab-name" dir="auto">{called(chat, s.wrote)}</span>{two && <>{" "}<Fact chat={chat} on={on} /></>}</span></>}
              </button>
              {tab.pinned ? <span aria-hidden="true" className="w-pin"><Pin /></span> : (on || panes.some((id) => s.unsaved.includes(id))) && <span aria-hidden="true" className="w-tab-close"><Icon size="sm" aria-label={`Close ${chat.name}`} excludeFromTabOrder icon={<X aria-hidden="true" />} onPress={() => closeTab(tab.id)} /></span>}
            </span>
          );
        })}
      </div>
      {rest.length > 0 && (() => {
        const label = `${rest.length} more tabs${waits ? ", one needs you" : ""}`;
        const icon = <><i className="w-rest-hand" aria-hidden="true">{waits && <Shape state="needs" alone />}</i><span>{rest.length}{!short && " more"}</span><ChevronDown aria-hidden="true" /></>;
        // From 12 on a list needs a field: ⌘K has one, and shows the tabs alone.
        if (rest.length >= 12) return <span className="w-rest-tabs"><Icon aria-label={label} aria-haspopup="dialog" icon={icon} onPress={() => set({ palette: true, among: "tabs" })} /></span>;
        const loud = (one: Tab) => (hand(one) ? 0 : 1);
        return <More label={label} className="w-rest-tabs" icon={icon} groups={[{ rows: [...rest].sort((a, b) => loud(a) - loud(b)).map((tab) => ({ id: tab.id, says: called(s.chats[tab.focus], s.wrote), lead: <Lead chat={s.chats[tab.focus]} />, act: () => showTab(tab.id) })) }]} />;
      })()}
      <Icon aria-label="New tab" tooltip="New tab, ⌘T" icon={<Plus aria-hidden="true" />} onPress={() => { if (!movedJustNow(box.current!.querySelector<HTMLElement>('[aria-label="New tab"]'))) emptyTab(); }} />
      {/* The head of a tab with one pane: its asker stands here whole, or not at all. */}
      <Head id={two && !split && front ? front.focus : undefined} />
      {two && <span className="w-tab-acts" style={{ inlineSize: `${acts}px` }}>{!split && actions}</span>}
    </div>
  );
}
/** The free room of the strip: the asker of a tab's one pane, whole; else out of sight and out of the keyboard's way. */
function Head({ id }: { id?: string }) {
  const box = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const look = () => { const one = box.current, name = one?.querySelector<HTMLElement>(".w-for-whom"); if (one) one.toggleAttribute("data-out", name !== null && name !== undefined && name.offsetTop > (one.firstElementChild as HTMLElement).offsetTop + 8); };
    look();
    const seen = sized(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  });
  return <span className="w-space" ref={box}>{id && <><i /><ForWhom id={id} /></>}</span>;
}
