// PROTOTYPE (#10909), throwaway: never merged. Tabs that belong to what they open, in three ways:
// `join` the open tab and the frame are one shape, `inside` the tabs are the frame's first line,
// `head` the tab is the pane's own head. `tabs.css` draws them; `Work.tsx` asks `useTabs()` what a pane's
// head still has to say. No name is said twice: one pane's name is in its tab, a split's in its panes.
import { Dot, placeOf } from "./place";
import { useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { ShieldOff, ChevronDown, Pin, Plus, X } from "lucide-react";
import { Mark } from "../calm/parts";
import { SAID, Shape } from "../calm/Shape";
import { called, type Chat } from "./data";
import { factOf, ICONS, kindOf, kindSays, openPage } from "./pages";
import { closeTab, dropTab, get, panesOf, pinnedFirst, saidIn, set, showTab, takeHome, startChat, tabOf, tabsOf, wsOf, type Pane, type Tab } from "./store";
import { Icon, More, useAll, useLook } from "./ui";

/** What a tab or a head shows first: a persona's mark, or a page's icon. */
export function Lead({ chat }: { chat: Chat }) {
  const { theme, choices } = useLook();
  const page = kindOf(chat.id);
  if (page === "persona" && choices.persona === "square") return <Mark who={chat.name} theme={theme} />;
  return page ? <span className="w-page-icon">{ICONS[page]}</span> : <Mark who={chat.who} state={chat.state} theme={theme} />;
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
  const keys = { file: "src/basket/keep.ts", diff: "basket-survives-a-reload", note: "Baskets are kept for 30 days", persona: "steward", table: "all", saving: "all", skills: "all", vault: "Lantern staging", browser: "Your basket", shell: "web-shop" } as const;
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
    const seen = new ResizeObserver(look);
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

/** Kept for the pane's buttons and one act: a page's act is a word or two, a chat's is Undo or "3 files". */
const actRoom = (tab: Tab | undefined, room: number) => {
  if (!tab) return 224;
  if (kindSays(tab.focus)) return 284;
  // The same for every chat, so that no tab comes or goes with a choice; "cache cold" takes of the free room.
  return room < SLIM ? 244 : 264;
};
/** Below this the ring stands alone, without its figure. */
const SLIM = 620;
/** A tab that is one pane is its head: the fact, or what was just done; "No sandbox" never gives way. */
function Fact({ chat, on }: { chat: Chat; on: boolean }) {
  const s = useAll();
  const page = kindSays(chat.id) !== undefined, place = placeOf(s, chat);
  return (
    <span className="w-tab-fact">
      {place && <span className="w-in-place" title={`Go to ${place}`}><Dot ws={place} /><span>in {place}</span></span>}
      <span className="w-tab-doing">{on && s.result && saidIn(s.result, chat.id) ? s.result.says : page ? factOf(chat.id, s) : chat.doing}</span>
      {!page && chat.open ? <span className="w-tab-open"><ShieldOff aria-hidden="true" />No sandbox</span> : null}
    </span>
  );
}
/** One easing for the window, and how long a shape goes. */
export const EASE = "cubic-bezier(0.2, 0, 0, 1)", MOVES = 160;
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
    const seen = new ResizeObserver(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, []);
  // As many as fit: the open one gives down to its name's 160 px and the others to 96 before another goes. The room of the
  // pane's buttons is kept only where they stand here; a split's stand in its panes.
  const split = front !== undefined && front !== null && panesOf(front.tree).length > 1;
  const free = room - 44 - (split ? 0 : actRoom(front, room)), first = split ? 272 : 240;
  const holds = (more: number) => Math.max(1, 1 + Math.floor((free - more - first) / 154));
  const fits = holds(0) >= all.length ? all.length : holds(100);
  useJoin();
  // The open shape goes from the tab it was on to this one. Only what is painted moves: the tab is open from the press on.
  const stood = useRef<{ id?: string; box?: DOMRect }>({});
  useLayoutEffect(() => {
    const on = box.current?.querySelector<HTMLElement>(".w-tab[data-on]");
    const to = on?.getBoundingClientRect(), { id, box: from } = stood.current;
    stood.current = { id: front?.id, box: to };
    if (!on || !to || !from || id === undefined || id === front?.id || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const left = from.left - to.left, right = to.right - from.right, how = { duration: MOVES, easing: EASE };
    on.dataset.glides = "";
    const shape = on.animate([{ inset: `0px ${right}px 0px ${left}px` }, { inset: "0px" }], { ...how, pseudoElement: "::before" });
    on.animate([{ transform: `translateX(${left}px)` }, { transform: "none" }], { ...how, pseudoElement: "::after" });
    on.querySelector('[role="tab"]')?.animate([{ transform: `translateX(${-right}px)` }, { transform: "none" }], { ...how, pseudoElement: "::before" });
    const done = () => { delete on.dataset.glides; };
    shape.onfinish = done; shape.oncancel = done;
  }, [front?.id]);
  // The one in front and those with a hand stay out while they fit, then those that were out: a choice moves none.
  const at = all.findIndex((one) => one.id === front?.id);
  const hand = (one: Tab) => panesOf(one.tree).some((id) => s.chats[id].state === "needs");
  const was = useRef<string[]>([]);
  const rank = (one: Tab) => (one.id === front?.id ? 0 : hand(one) ? 1 : was.current.includes(one.id) ? 2 : 3);
  const out = new Set([...all].sort((one, two) => rank(one) - rank(two) || all.indexOf(one) - all.indexOf(two)).slice(0, fits).map((one) => one.id));
  const shown = all.filter((one) => out.has(one.id));
  useLayoutEffect(() => { was.current = shown.map((one) => one.id); });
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
    <div className="w-strip" ref={box} data-slim={room < SLIM || undefined} data-mid={room < 900 || undefined}>
      <div role="tablist" aria-label="Chats in tabs" onKeyDown={walk}>
        {shown.map((tab) => {
          const chat = s.chats[tab.focus];
          const on = tab.id === front?.id;
          const panes = panesOf(tab.tree);
          const at = placeOf(s, chat);
          const said = panes.length > 1 ? `${chat.name} +${panes.length - 1}, a split of ${panes.length} panes: ${panes.map((id) => s.chats[id].name).join(", ")}` : `${chat.name}${two ? ` ${kindSays(chat.id) ? factOf(chat.id, s) : `${at ? `in ${at}, ` : ""}${chat.doing}`}${chat.open ? ", No sandbox" : ""}` : ""}, ${kindSays(chat.id) ?? SAID[chat.state]}`;
          return (
            <span
              className="w-tab" role="presentation" key={tab.id} data-tab={tab.id} data-unsaved={panes.some((id) => s.unsaved.includes(id)) || undefined} data-on={on || undefined} data-split={panes.length > 1 || undefined} data-head={(two && on && panes.length === 1) || undefined} data-quiet={(!on && panes.length === 1 && ["idle", "hibernated"].includes(chat.state)) || undefined}
              data-dragged={drag?.id === tab.id || undefined} data-before={(drag !== null && drag.before === tab.id) || undefined} data-after={(drag !== null && drag.before === null && tab === shown.filter((one) => one.id !== drag.id).at(-1)) || undefined}
              style={drag?.id === tab.id ? ({ "--by": `${drag.by}px` } as CSSProperties) : undefined} onPointerDown={(event) => take(event, tab.id)}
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
        const icon = <>{waits && <Shape state="needs" alone />}<span>{rest.length} more</span><ChevronDown aria-hidden="true" /></>;
        // From 12 on a list needs a field: ⌘K has one, and shows the tabs alone.
        if (rest.length >= 12) return <span className="w-rest-tabs"><Icon aria-label={label} aria-haspopup="dialog" icon={icon} onPress={() => set({ palette: true, among: "tabs" })} /></span>;
        const loud = (one: Tab) => (hand(one) ? 0 : 1);
        return <More label={label} className="w-rest-tabs" icon={icon} groups={[{ rows: [...rest].sort((a, b) => loud(a) - loud(b)).map((tab) => ({ id: tab.id, says: called(s.chats[tab.focus], s.wrote), lead: <Lead chat={s.chats[tab.focus]} />, act: () => showTab(tab.id) })) }]} />;
      })()}
      <Icon aria-label="New chat in a tab" icon={<Plus aria-hidden="true" />} onPress={startChat} />
      <span className="w-space" />
      {two && !split && <span className="w-tab-acts" style={{ minInlineSize: `${actRoom(front, room)}px` }}>{actions}</span>}
    </div>
  );
}
