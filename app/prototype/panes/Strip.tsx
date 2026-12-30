// PROTOTYPE (#10909), throwaway: never merged. The tabs, with things among the chats. `../whole/Tabs.tsx`'s own
// strip knows three written pages; this one takes any thing. Its shape and its classes are that one's.
//
// At a glance, without a colour: a chat begins with a filled square, its letters and its sign; a thing begins with a
// bare drawing in one line, and never has a sign. What is not saved has a dot where the cross stands.
import { useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { ChevronDown, FileCode, Globe, KeyRound, Pin, Plus, SquareDashed, SquareTerminal, UserRound, X } from "lucide-react";
import { Mark } from "../calm/parts";
import { SAID, Shape } from "../calm/Shape";
import { closeTab, get, keyTo, panesOf, pinnedFirst, set, showTab, tabOf, tabsOf, wsOf, type Tab } from "../whole/store";
import { useJoin } from "../whole/Tabs";
import { Icon, More, useAll, useLook } from "../whole/ui";
import { kindOf, my, put, SAID_KIND, unsaved, useMine, type Kind } from "./world";

const i = (Drawn: typeof X) => <Drawn aria-hidden="true" />;
const ICONS: Record<Kind, ReactNode> = { file: i(FileCode), persona: i(UserRound), vault: i(KeyRound), browser: i(Globe), shell: i(SquareTerminal), empty: i(SquareDashed) };

/** What a tab or a head begins with. */
export function Lead({ id }: { id: string }) {
  const { theme } = useLook();
  const { persona } = useMine();
  const chat = useAll().chats[id];
  const kind = kindOf(id);
  if (kind === undefined) return <Mark who={chat.who} state={chat.state} theme={theme} />;
  if (kind === "persona" && persona === "b") return <Mark who={chat.name} theme={theme} />;
  return <span className="w-page-icon">{ICONS[kind]}</span>;
}
/** A tab whose file is not saved asks first; every other closes at once. */
export function close(tab: Tab) { if (panesOf(tab.tree).some((id) => unsaved(id, my()))) put({ leaving: tab.id }); else shut(tab); }
/** Closed, it says what closed: only a chat goes on without its tab. */
export function shut(tab: Tab) {
  const things = panesOf(tab.tree).every((id) => kindOf(id) !== undefined);
  const { name } = get().chats[tab.focus];
  closeTab(tab.id);
  if (things) set((s) => ({ result: s.result && { ...s.result, says: `Closed ${name}` } }));
  keyTo(".w-pane[data-front] :is(.p-kept, .cm-content, .n-term textarea)", ".w-pane[data-front] button");
}
/** An empty tab, as the app's + and ⌘T have it. */
export function newTab() {
  const s = get();
  const id = `thing:empty:${Date.now()}`;
  const tab = { id: `p-${id}`, project: s.project, ws: wsOf(s), tree: { kind: "chat", id }, focus: id, pinned: false } as Tab;
  set({ chats: { ...s.chats, [id]: { ...s.chats["thing:empty"], id } }, tabs: [...s.tabs, tab], front: { ...s.front, [`${s.project}/${wsOf(s)}`]: tab.id } });
}

export function Strip() {
  const s = useAll();
  const m = useMine();
  const all = pinnedFirst(tabsOf(s));
  const front = tabOf(s);
  const box = useRef<HTMLDivElement>(null);
  const [fits, setFits] = useState(3);
  useLayoutEffect(() => {
    const look = () => setFits(Math.max(1, Math.floor((box.current!.clientWidth - 112) / 136)));
    look();
    const seen = new ResizeObserver(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, []);
  useJoin();
  const at = all.findIndex((one) => one.id === front?.id);
  const hand = (one: Tab) => panesOf(one.tree).some((id) => s.chats[id].state === "needs");
  const rank = (one: Tab) => (one.id === front?.id ? 0 : hand(one) ? 1 : 2);
  const out = new Set([...all].sort((one, two) => rank(one) - rank(two) || all.indexOf(one) - all.indexOf(two)).slice(0, fits).map((one) => one.id));
  const shown = all.filter((one) => out.has(one.id));
  const rest = all.filter((one) => !out.has(one.id));
  const waits = rest.some((one) => panesOf(one.tree).some((id) => ["needs", "stuck", "failed"].includes(s.chats[id].state)));
  const said = (id: string) => `${s.chats[id].name}, ${kindOf(id) ? SAID_KIND[kindOf(id)!] : m.rest[id] ? s.chats[id].doing.toLowerCase() : SAID[s.chats[id].state]}${unsaved(id, m) ? ", not saved" : ""}`;
  const walk = (event: KeyboardEvent) => {
    if (!front) return;
    if (event.key === "Delete" || event.key === "Backspace") return close(front);
    const to = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    showTab(all[(at + to + all.length) % all.length].id);
    requestAnimationFrame(() => box.current?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus());
  };
  return (
    <div className="w-strip" ref={box}>
      <div role="tablist" aria-label="Tabs" onKeyDown={walk}>
        {shown.map((tab) => {
          const chat = s.chats[tab.focus];
          const on = tab.id === front?.id;
          const panes = panesOf(tab.tree);
          const dirty = panes.some((id) => unsaved(id, m));
          return (
            <span className="w-tab" role="presentation" key={tab.id} data-tab={tab.id} data-on={on || undefined} data-split={panes.length > 1 || undefined} data-unsaved={dirty || undefined}
              data-quiet={(!on && panes.length === 1 && kindOf(tab.focus) === undefined && ["idle", "hibernated"].includes(chat.state)) || undefined}
            >
              <button type="button" role="tab" aria-selected={on} tabIndex={on ? 0 : -1} onClick={() => showTab(tab.id)} onAuxClick={(event) => event.button === 1 && close(tab)} aria-label={panes.length > 1 ? `${chat.name} +${panes.length - 1}, split: ${panes.map(said).join("; ")}` : said(tab.focus)}>
                {panes.length > 1
                  // Decided: the front pane's name has 160 px, the others are a number, and one that needs you shows its hand.
                  ? <><Lead id={tab.focus} /><span className="w-tab-words"><span className="w-tab-name">{chat.name}</span></span>{" "}<span className="p-others">{panes.some((id) => id !== tab.focus && s.chats[id].state === "needs") && <Shape state="needs" alone />}+{panes.length - 1}</span></>
                  : <><Lead id={tab.focus} /><span className="w-tab-words"><span className="w-tab-name">{chat.name}</span></span></>}
              </button>
              {dirty && <i className="p-dot" aria-hidden="true" />}
              {tab.pinned ? <span aria-hidden="true" className="w-pin"><Pin /></span> : on && <span aria-hidden="true" className="w-tab-close"><Icon size="sm" aria-label={`Close ${chat.name}`} excludeFromTabOrder icon={<X aria-hidden="true" />} onPress={() => close(tab)} /></span>}
            </span>
          );
        })}
      </div>
      {rest.length > 0 && <More label={`${rest.length} more tabs${waits ? ", one needs you" : ""}`} className="w-rest-tabs" icon={<>{waits && <Shape state="needs" alone />}<span>{rest.length} more</span><ChevronDown aria-hidden="true" /></>} groups={[{ rows: rest.map((tab) => ({ id: tab.id, says: s.chats[tab.focus].name, act: () => showTab(tab.id) })) }]} />}
      <Icon aria-label="New tab" icon={<Plus aria-hidden="true" />} onPress={newTab} />
      <span className="w-space" />
    </div>
  );
}
