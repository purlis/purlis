// PROTOTYPE (#10905), throwaway: never merged. All of the window's state, in memory: a reload
// starts again.
import { layoutOf, PROJECTS, WORKSPACES, type Size } from "../world";
import type { LaidNode } from "../../src/bindings";
import { asksIn, chatsIn, idOf, type Ask, type Chat } from "./data";

export type Pane = { kind: "chat"; id: string } | { kind: "split"; dir: "row" | "column"; share: number; a: Pane; b: Pane };
export type Tab = { id: string; project: number; ws: string; tree: Pane; focus: string; pinned?: boolean };
export type Side = "left" | "right";
export type SideHas = { top: string | null; low: string | null };
export type Scope = "chat" | "workspace" | "project";
export type Result = { says: string; undo?: Partial<S>; at: number };
export type S = {
  size: Size; project: number; ws: Record<number, string>;
  chats: Record<string, Chat>; order: string[]; tabs: Tab[]; front: Record<string, string>;
  asks: Ask[]; scope: Scope; openAsk: string | null; peeked: string[];
  left: SideHas; right: SideHas; lastTop: Record<Side, string>; lastLow: Record<Side, string>;
  wide: Record<Side, number>; low: Record<Side, number>;
  result: Result | null; typed: Record<string, string>; said: Record<string, string>;
  /** The second round's: finished chats cleared, the projects out of the bar, bells emptied. */
  /** A page lies over the work (#10906): no view of the rail is the one in front. */
  covered: boolean;
  cleared: boolean; noRail: boolean; heard: string[];
  quiet: boolean; stopped: string[] | null; saved: boolean; branch: string | null; palette: boolean; hops: number;
};
let state: S;
const heard = new Set<() => void>();
export const get = () => state;
export function set(next: Partial<S> | ((s: S) => Partial<S>)) {
  state = { ...state, ...(typeof next === "function" ? next(state) : next) };
  heard.forEach((one) => one());
}
export const listen = (one: () => void) => (heard.add(one), () => void heard.delete(one));

export function begin(size: Size) {
  const chats: Record<string, Chat> = {};
  const order: string[] = [];
  const tabs: Tab[] = [];
  const front: Record<string, string> = {};
  const asks: Ask[] = [];
  const ws: Record<number, string> = {};
  for (let p = 0; p < size.projects; p++) {
    ws[p] = WORKSPACES[0];
    for (const one of chatsIn(p, size)) { chats[one.id] = one; order.push(one.id); }
    asks.push(...asksIn(p, size));
    const tree = (node: LaidNode): Pane => node.kind === "chat" ? { kind: "chat", id: idOf(p, node.chat) }
      : { kind: "split", dir: (node as { direction: string }).direction as "row", share: (node as { share: number }).share, a: tree((node as { a: LaidNode }).a), b: tree((node as { b: LaidNode }).b) };
    for (const [at, one] of layoutOf(p, size).tabs.entries()) {
      const made: Tab = { id: `${p}/tab${at}`, project: p, ws: one.workspace ?? WORKSPACES[0], tree: tree(one.tree as LaidNode), focus: "", pinned: one.pinned };
      made.focus = panesOf(made.tree)[0];
      tabs.push(made);
      if (one.front) front[`${p}/${made.ws}`] = made.id;
    }
  }
  state = {
    size, project: 0, ws, chats, order, tabs, front, asks, scope: "chat", openAsk: null, peeked: [],
    left: { top: "chats", low: null }, right: { top: "asks", low: null }, lastTop: { left: "chats", right: "asks" }, lastLow: { left: "repos", right: "memory" },
    wide: { left: 0, right: 0 }, low: { left: 0.34, right: 0.34 }, result: null, typed: {}, said: {}, covered: false, cleared: false, noRail: false, heard: [], quiet: false, stopped: null,
    saved: false, branch: null, palette: false, hops: 0,
  };
  set({ scope: narrowest(state) });
}

export const panesOf = (tree: Pane): string[] => tree.kind === "chat" ? [tree.id] : [...panesOf(tree.a), ...panesOf(tree.b)];
export const wsOf = (s: S) => s.ws[s.project] ?? WORKSPACES[0];
export const tabsOf = (s: S) => s.tabs.filter((one) => one.project === s.project && one.ws === wsOf(s));
/** Pinned tabs first, as today. */
export const pinnedFirst = (all: Tab[]) => [...all.filter((one) => one.pinned), ...all.filter((one) => !one.pinned)];
export const tabOf = (s: S) => { const all = tabsOf(s); return all.find((one) => one.id === s.front[`${s.project}/${wsOf(s)}`]) ?? all[0]; };
export const frontOf = (s: S): string | undefined => tabOf(s)?.focus;
export const workspacesOf = (s: S) => WORKSPACES.slice(0, s.project === 0 ? s.size.workspaces : Math.min(3, s.size.workspaces));
export const projectsOf = (s: S) => PROJECTS.slice(0, s.size.projects);
export const asksOf = (s: S, scope: Scope): Ask[] => s.asks.filter((one) => one.project === s.project && (
  scope === "project" || one.draw !== undefined || (scope === "workspace" ? s.chats[one.chat]?.ws === wsOf(s) : one.chat === frontOf(s) || (tabOf(s) !== undefined && panesOf(tabOf(s)!.tree).includes(one.chat)))));
export const narrowest = (s: S): Scope => (["chat", "workspace"] as const).find((one) => asksOf(s, one).length > 0) ?? "project";

/** One line, where the person acted or on the foot of the pane in front, for 8 s. */
export function say(says: string, undo?: Partial<S>) {
  const at = Date.now();
  set({ result: { says, undo, at } });
  setTimeout(() => state.result?.at === at && set({ result: null }), 8000);
}
const change = (id: string, to: Partial<Chat>) => ({ chats: { ...state.chats, [id]: { ...state.chats[id], ...to } } });
const putTab = (id: string, to: Partial<Tab>) => state.tabs.map((one) => (one.id === id ? { ...one, ...to } : one));

export function openChat(id: string) {
  const chat = state.chats[id];
  if (chat === undefined) return;
  const read = chat.news ? change(id, { news: false }) : {};
  const at = `${chat.project}/${chat.ws}`;
  const had = state.tabs.find((one) => one.project === chat.project && one.ws === chat.ws && panesOf(one.tree).includes(id));
  const tabs = had ? putTab(had.id, { focus: id }) : [...state.tabs, { id: `tab-${id}`, project: chat.project, ws: chat.ws, tree: { kind: "chat", id }, focus: id } as Tab];
  set({ ...read, project: chat.project, ws: { ...state.ws, [chat.project]: chat.ws }, tabs, front: { ...state.front, [at]: had?.id ?? `tab-${id}` } });
}
export const focusPane = (id: string) => { const tab = tabOf(state); if (tab && tab.focus !== id) set({ tabs: putTab(tab.id, { focus: id }), ...(state.chats[id]?.news ? change(id, { news: false }) : {}) }); };
export const showTab = (id: string) => set((s) => ({ front: { ...s.front, [`${s.project}/${wsOf(s)}`]: id } }));
export function closeTab(id: string) {
  const all = tabsOf(state);
  const at = all.findIndex((one) => one.id === id);
  const next = all[at + 1] ?? all[at - 1];
  const before = { tabs: state.tabs, front: state.front };
  set((s) => ({ tabs: s.tabs.filter((one) => one.id !== id), front: tabOf(s)?.id === id && next ? { ...s.front, [`${s.project}/${wsOf(s)}`]: next.id } : s.front }));
  say("Tab closed. Its chats go on.", before);
}
/** To type in at once: the terminal of the pane in front. */
const toTerminal = () => requestAnimationFrame(() => document.querySelector<HTMLElement>(".w-pane[data-front] .w-term")?.focus());
let made = 0;
function newChat(name = "New chat"): Chat {
  made += 1;
  return { id: `${state.project}:new${made}`, project: state.project, name, who: "steward", ws: wsOf(state), state: "idle", news: false, doing: "Idle", context: 2 };
}
export function startChat() {
  const chat = newChat();
  set((s) => ({ chats: { ...s.chats, [chat.id]: chat }, order: [chat.id, ...s.order] }));
  openChat(chat.id);
  toTerminal();
}
const swap = (tree: Pane, id: string, to: (was: Pane) => Pane | null): Pane | null => {
  if (tree.kind === "chat") return tree.id === id ? to(tree) : tree;
  const a = swap(tree.a, id, to), b = swap(tree.b, id, to);
  return a && b ? (a === tree.a && b === tree.b ? tree : { ...tree, a, b }) : a ?? b;
};
export function split(id: string, dir: "row" | "column", beside?: string) {
  const tab = tabOf(state);
  if (!tab) return;
  const chat = beside === undefined ? newChat() : state.chats[beside];
  if (panesOf(tab.tree).includes(chat.id)) return focusPane(chat.id);
  const tree = swap(tab.tree, id, (was) => ({ kind: "split", dir, share: 0.5, a: was, b: { kind: "chat", id: chat.id } }))!;
  set((s) => ({ chats: { ...s.chats, [chat.id]: chat }, order: s.order.includes(chat.id) ? s.order : [chat.id, ...s.order], tabs: putTab(tab.id, { tree, focus: chat.id }) }));
  toTerminal();
}
export function closePane(id: string) {
  const tab = tabOf(state);
  if (!tab) return;
  const tree = swap(tab.tree, id, () => null);
  if (tree === null) return closeTab(tab.id);
  const before = { tabs: state.tabs };
  set({ tabs: putTab(tab.id, { tree, focus: panesOf(tree).includes(tab.focus) ? tab.focus : panesOf(tree)[0] }) });
  say("Pane closed. Its chat goes on.", before);
}
/** A split's share, by the first chat on each side of it. */
export function setShare(node: Pane, share: number) {
  const tab = tabOf(state);
  const walk = (one: Pane): Pane => one === node && one.kind === "split" ? { ...one, share: Math.min(0.85, Math.max(0.15, share)) }
    : one.kind === "split" ? { ...one, a: walk(one.a), b: walk(one.b) } : one;
  if (tab) set({ tabs: putTab(tab.id, { tree: walk(tab.tree) }) });
}
export function stopChat(id: string) {
  const before = { chats: state.chats };
  set(change(id, { state: "idle", doing: "Stopped by you" }));
  say(`Stopped: ${state.chats[id].name}`, before);
}
export const hibernate = (id: string) => set(change(id, { state: "hibernated", doing: "Hibernated", news: false }));
export function stopAll() {
  if (state.stopped !== null) {
    const chats = { ...state.chats };
    for (const id of state.stopped) chats[id] = { ...chats[id], state: "working", doing: "Thinking" };
    return set({ chats, stopped: null });
  }
  const ids = Object.values(state.chats).filter((one) => one.state === "working").map((one) => one.id);
  const chats = { ...state.chats };
  for (const id of ids) chats[id] = { ...chats[id], state: "idle", doing: "Stopped by you" };
  set({ chats, stopped: ids });
}
/** An answer: the ask goes, its chat works on, and the next ask of the scope opens. */
export function answer(ask: Ask, says: string) {
  const left = state.asks.filter((one) => one.id !== ask.id);
  const next = asksOf({ ...state, asks: left }, state.scope)[0];
  const still = left.some((one) => one.chat === ask.chat);
  set({ asks: left, openAsk: next?.id ?? null, ...(still ? {} : change(ask.chat, { state: "working", doing: "Thinking" })) });
  say(says);
}
export function arrive() {
  const id = frontOf(state);
  const chat = id === undefined ? undefined : state.chats[id];
  if (!chat) return;
  const ask: Ask = { id: `now${Date.now()}`, project: state.project, chat: chat.id, kind: "reply", asks: "Keep baskets older than 30 days?", age: "now" };
  set({ asks: [ask, ...state.asks], ...change(chat.id, { state: "needs", doing: "Needs you" }), scope: "chat", openAsk: ask.id, hops: state.hops + 1 });
}
export function typeInto(id: string, key: string) {
  const now = state.typed[id] ?? "";
  if (key === "Backspace") return set({ typed: { ...state.typed, [id]: now.slice(0, -1) } });
  if (key.length === 1) return set({ typed: { ...state.typed, [id]: now + key } });
  if (key !== "Enter" || now.trim() === "") return;
  const chat = state.chats[id];
  set({
    typed: { ...state.typed, [id]: "" }, said: { ...state.said, [id]: `${state.said[id] ?? ""}${now}\n\n` },
    ...change(id, { state: "working", doing: "Thinking", name: chat.name === "New chat" ? now.slice(0, 60) : chat.name }),
  });
  setTimeout(() => state.chats[id]?.state === "working" && set({
    said: { ...state.said, [id]: `${state.said[id] ?? ""}● Done. This is a prototype, so nothing was run.\n\n> ` },
    ...change(id, { state: "ended", doing: "Done just now", news: frontOf(state) !== id }),
  }), 2600);
}

// ---- The side columns ------------------------------------------------------------------------
export function pressView(side: Side, view: string) {
  const has = state[side];
  if (has.low === view) return set({ [side]: { ...has, low: null } } as Partial<S>);
  if (has.top === view) return set({ [side]: { top: null, low: null }, lastTop: { ...state.lastTop, [side]: view } } as Partial<S>);
  set({ [side]: { ...has, top: view }, lastTop: { ...state.lastTop, [side]: view }, ...(view === "explorer" ? {} : { branch: null }) } as Partial<S>);
}
export function moveView(side: Side, view: string, to: "top" | "low" | "gone") {
  const has = state[side];
  const other = side === "left" ? "chats" : "asks";
  const next: SideHas = to === "low" ? { top: has.top === view ? (has.low ?? other) : has.top ?? other, low: view }
    : to === "top" ? { top: view, low: has.top } : has.low === view ? { ...has, low: null } : { top: has.low, low: null };
  if (side === "right" && next.low === "asks") next.low = null;
  set({ [side]: next, ...(next.low ? { lastLow: { ...state.lastLow, [side]: next.low } } : {}) } as Partial<S>);
}
/** ⌘J: the lower part away, or back. */
export const toggleLow = (side: Side) => state[side].low ? moveView(side, state[side].low!, "gone") : moveView(side, state.lastLow[side], "low");
export function showAsks() {
  const scope = narrowest(state);
  set({ scope, openAsk: asksOf(state, scope)[0]?.id ?? null, right: { ...state.right, top: "asks" } });
  requestAnimationFrame(() => (document.querySelector<HTMLElement>('[aria-label="Attention"] .w-answers button') ?? document.querySelector<HTMLElement>('[aria-label="Attention"] button'))?.focus());
}

// ---- The second round --------------------------------------------------------------------------
/** The save the forge refused: stopped until you act, so it is an ask, and the hand counts it. */
const REFUSED: Ask = { id: "save", project: 0, chat: "", kind: "save", asks: "The project could not be saved", more: "The forge refused the push. Your changes are kept on this machine.", age: "5 h" };
export function second(on: boolean) {
  const has = state.asks.some((one) => one.id === "save");
  if (on && !has && state.size.noise && !state.saved) set({ asks: [REFUSED, ...state.asks] });
  if (!on && has) set({ asks: state.asks.filter((one) => one.id !== "save") });
}
/** Resolves when it is done, so the button that asked shows its own work. */
export const saveAgain = () => new Promise<void>((done) => setTimeout(() => {
  const asks = state.asks.filter((one) => one.id !== "save");
  set({ saved: true, asks, openAsk: asksOf({ ...state, asks }, state.scope)[0]?.id ?? null });
  say("Saved the project");
  done();
}, 1400));
export function showSave() {
  set({ scope: "project", openAsk: "save", right: { ...state.right, top: "asks" } });
  requestAnimationFrame(() => document.querySelector<HTMLElement>('[aria-label="Attention"] .w-answers button')?.focus());
}
/** How many wait in each workspace, the one in front first. */
export function waitingIn(s: S): [string, number][] {
  const by = new Map<string, number>();
  for (const one of asksOf(s, "project")) { const ws = s.chats[one.chat]?.ws; if (ws) by.set(ws, (by.get(ws) ?? 0) + 1); }
  return [...by].sort(([a, n], [b, m]) => Number(b === wsOf(s)) - Number(a === wsOf(s)) || m - n);
}
export function clearFinished() {
  set({ cleared: true });
  say("Finished chats cleared from the list", { cleared: false });
}
export const pinTab = (id: string) => set({ tabs: putTab(id, { pinned: !state.tabs.find((one) => one.id === id)?.pinned }) });
/** Every open chat of this workspace in one tab, in as many columns as have room. */
export function tileAll(columns: number) {
  const mine = tabsOf(state);
  const ids = [...new Set(mine.flatMap((one) => panesOf(one.tree)))];
  if (ids.length < 2) return;
  const before = { tabs: state.tabs, front: state.front };
  const line = (some: Pane[], dir: "row" | "column"): Pane => some.length === 1 ? some[0]
    : { kind: "split", dir, share: 1 / some.length, a: some[0], b: line(some.slice(1), dir) };
  const wide = Math.max(1, Math.min(columns, Math.ceil(Math.sqrt(ids.length))));
  const stacks = Array.from({ length: wide }, (_, at) => ids.filter((_one, n) => n % wide === at).map((id): Pane => ({ kind: "chat", id })));
  const tab: Tab = { id: `tiled${Date.now()}`, project: state.project, ws: wsOf(state), tree: line(stacks.map((one) => line(one, "column")), "row"), focus: frontOf(state) ?? ids[0] };
  set({ tabs: [...state.tabs.filter((one) => !mine.includes(one)), tab], front: { ...state.front, [`${state.project}/${wsOf(state)}`]: tab.id } });
  say(`${ids.length} chats side by side`, before);
}
