// PROTOTYPE (#10909), throwaway: never merged. Tabs that belong to what they open, in three ways:
// `join` the open tab and the frame are one shape, `inside` the tabs are the frame's first line,
// `head` the tab is the pane's own head. `tabs.css` draws them; `Work.tsx` asks `useTabs()` what a pane's
// head still has to say. No name is said twice: one pane's name is in its tab, a split's in its panes.
import { useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { ChevronDown, FileText, GitCompare, NotebookPen, Pin, Plus, X } from "lucide-react";
import { Mark } from "../calm/parts";
import { SAID, Shape } from "../calm/Shape";
import type { Chat } from "./data";
import { closeTab, get, panesOf, pinnedFirst, set, showTab, startChat, tabOf, tabsOf, wsOf, type Pane, type Tab } from "./store";
import { Icon, More, useAll, useLook } from "./ui";

export type Page = "file" | "note" | "diff";
const PAGES: Record<Page, { name: string; doing: string; icon: ReactNode }> = {
  file: { name: "keep-on-this-device.ts", doing: "src/basket, saved", icon: <FileText aria-hidden="true" /> },
  note: { name: "What the basket has to survive", doing: "Note, edited 5 min ago", icon: <NotebookPen aria-hidden="true" /> },
  diff: { name: "Basket survives a reload", doing: "3 files, 41 added, 12 removed", icon: <GitCompare aria-hidden="true" /> },
};
export const pageOf = (chat: Chat): Page | undefined => (chat.id.startsWith("page:") ? (chat.id.slice(5) as Page) : undefined);
/** What a tab or a head shows first: a persona's mark, or a page's icon. */
export function Lead({ chat }: { chat: Chat }) {
  const { theme } = useLook();
  const page = pageOf(chat);
  return page ? <span className="w-page-icon">{PAGES[page].icon}</span> : <Mark who={chat.who} state={chat.state} theme={theme} />;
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
  if (asked.has("pages")) for (const page of ["file", "note", "diff"] as const) {
    const id = `page:${page}`;
    chats[id] = { id, ...base, name: PAGES[page].name, who: "steward", state: "idle", news: false, doing: PAGES[page].doing, context: 0 };
    tabs.push({ id: `tab-${id}`, ...base, tree: { kind: "chat", id }, focus: id });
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
}

/** Whether the tabs are joined, and what a pane's own head still says: all, what it does, or nothing. */
export function useTabs(tab: Tab | undefined): { way: string; head: "full" | "doing" | "none" } {
  const { choices } = useLook();
  const single = tab?.tree.kind === "chat";
  return { way: choices.tabs, head: choices.tabs === "as" || !single ? "full" : choices.tabs === "head" ? "none" : "doing" };
}

/** Which pane the open tab stands on, so that both have one ground and one line, and which of the
 *  frame's edges the front pane meets. Measured, since a split may be anywhere. */
export function useJoin(on: boolean) {
  useLayoutEffect(() => {
    if (!on) return undefined;
    const look = () => {
      const frame = document.querySelector<HTMLElement>(".w-panes");
      const tab = document.querySelector<HTMLElement>(".w-tab[data-on]");
      const work = document.querySelector<HTMLElement>(".w-work");
      if (!frame || !work) return;
      const f = frame.getBoundingClientRect();
      const near = (a: number, b: number) => Math.abs(a - b) < 2;
      const front = document.querySelector<HTMLElement>(".w-pane[data-front]");
      const p = front?.getBoundingClientRect();
      if (front && p) front.dataset.edges = [near(p.top, f.top) && "top", near(p.right, f.right) && "right", near(p.bottom, f.bottom) && "bottom", near(p.left, f.left) && "left"].filter(Boolean).join(" ");
      const t = tab?.getBoundingClientRect();
      if (tab && t) {
        const over = p !== undefined && near(p.top, f.top) && t.left >= p.left - 2 && t.right <= p.right + 2;
        tab.dataset.over = over ? "front" : "rest";
        work.dataset.first = String(near(t.left, f.left));
      } else delete work.dataset.first;
    };
    look();
    const seen = new ResizeObserver(look);
    for (const one of document.querySelectorAll(".w-panes, .w-pane, .w-tab")) seen.observe(one);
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
    const move = (e: globalThis.PointerEvent) => {
      const by = e.clientX - from;
      if (held === null && Math.abs(by) < 6) return;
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
      if (e.type === "pointerup") place(id, held.before);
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

export function Joined({ actions }: { actions?: ReactNode }) {
  const s = useAll();
  const { choices } = useLook();
  const all = pinnedFirst(tabsOf(s));
  const front = tabOf(s);
  const box = useRef<HTMLDivElement>(null);
  const [fits, setFits] = useState(3);
  const { drag, take } = useDrag();
  const two = choices.tabs === "head";
  useLayoutEffect(() => {
    const look = () => setFits(Math.max(1, Math.floor((box.current!.clientWidth - 112 - (two ? 184 : 0)) / (two ? 164 : 136))));
    look();
    const seen = new ResizeObserver(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, [two]);
  useJoin(true);
  // The one in front is always among those shown, and none changes its place for it.
  const at = all.findIndex((one) => one.id === front?.id);
  const shown = all.length <= fits ? all : at < fits ? all.slice(0, fits) : [...all.slice(0, fits - 1), all[at]];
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
    } else showTab(all[(at + to + all.length) % all.length].id);
    requestAnimationFrame(() => box.current?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus());
  };
  return (
    <div className="w-strip" ref={box}>
      <div role="tablist" aria-label="Chats in tabs" onKeyDown={walk}>
        {shown.map((tab) => {
          const chat = s.chats[tab.focus];
          const on = tab.id === front?.id;
          const panes = panesOf(tab.tree);
          const said = panes.length > 1 ? `split, ${panes.length} panes: ${panes.map((id) => s.chats[id].name).join(", ")}` : `${chat.name}${two ? ` ${chat.doing}` : ""}, ${pageOf(chat) ?? SAID[chat.state]}`;
          return (
            <span
              className="w-tab" role="presentation" key={tab.id} data-tab={tab.id} data-on={on || undefined} data-split={panes.length > 1 || undefined} data-quiet={(!on && panes.length === 1 && ["idle", "hibernated"].includes(chat.state)) || undefined}
              data-dragged={drag?.id === tab.id || undefined} data-before={(drag !== null && drag.before === tab.id) || undefined} data-after={(drag !== null && drag.before === null && tab === shown.filter((one) => one.id !== drag.id).at(-1)) || undefined}
              style={drag?.id === tab.id ? ({ "--by": `${drag.by}px` } as CSSProperties) : undefined} onPointerDown={(event) => take(event, tab.id)}
            >
              <button type="button" role="tab" aria-selected={on} tabIndex={on ? 0 : -1} onClick={() => showTab(tab.id)} onAuxClick={(event) => event.button === 1 && closeTab(tab.id)} aria-label={`${said}${tab.pinned ? ", pinned" : ""}`}>
                {panes.length > 1
                  // Which panes it holds: their marks, in the panes' order, the front one ringed. Their names stand on them.
                  ? <span className="w-tab-panes">{panes.slice(0, 4).map((id) => <span key={id} data-on={id === tab.focus || undefined}><Lead chat={s.chats[id]} /></span>)}{panes.length > 4 && <small>+{panes.length - 4}</small>}</span>
                  : <><Lead chat={chat} /><span className="w-tab-words"><span className="w-tab-name">{chat.name}</span>{two && <>{" "}<span className="w-tab-doing">{chat.doing}</span></>}</span></>}
              </button>
              {tab.pinned ? <span aria-hidden="true" className="w-pin"><Pin /></span> : <span aria-hidden="true" className="w-tab-close"><Icon size="sm" aria-label={`Close ${chat.name}`} excludeFromTabOrder icon={<X aria-hidden="true" />} onPress={() => closeTab(tab.id)} /></span>}
            </span>
          );
        })}
      </div>
      {rest.length > 0 && (
        <More label={`${rest.length} more tabs${waits ? ", one needs you" : ""}`} className="w-rest-tabs" icon={<>{waits && <Shape state="needs" alone />}<span>{rest.length} more</span><ChevronDown aria-hidden="true" /></>} groups={[{ rows: rest.map((tab) => ({ id: tab.id, says: s.chats[tab.focus].name, act: () => showTab(tab.id) })) }]} />
      )}
      <Icon aria-label="New chat in a tab" icon={<Plus aria-hidden="true" />} onPress={startChat} />
      <span className="w-space" />
      {two && <span className="w-tab-acts">{actions}</span>}
    </div>
  );
}

const CODE = ["export const VERSION = 3;", "", "/** Reads what this device kept, whatever version wrote it. */", "export function read(device: Device): Basket {", "  const kept = device.get(\"basket\");", "  if (kept === undefined) return empty();", "  if (kept.version < VERSION) return moved(kept);", "  return kept;", "}"];
const DIFF = ["  const kept = device.get(\"basket\");", "- if (!kept) return empty();", "+ if (kept === undefined) return empty();", "+ if (kept.version < VERSION) return moved(kept);", "  return kept;"];
/** A page in a pane: a file, a note, a diff. */
export function PageIn({ page }: { page: Page }) {
  if (page === "note") return <div className="w-page" data-page="note"><p>A reload, a closed tab, and a new version of the shop.</p><p>Not a different person on the same machine: their basket is their own.</p></div>;
  return (
    <div className="w-page" data-page={page}><ol>{(page === "file" ? CODE : DIFF).map((line, at) => <li key={at} data-is={page === "diff" ? ({ "+": "added", "-": "gone" }[line[0]]) : undefined}><i>{at + (page === "file" ? 1 : 41)}</i><code>{line || " "}</code></li>)}</ol></div>
  );
}
