// PROTOTYPE (#10905), throwaway: never merged. All of the window's state, in memory: a reload
// starts again.
import { home } from "../one/wayback";
import type { Holds } from "../one/loss";
import type { Edit, Version } from "./folder";
import type { Fin } from "./finished";
import type { How } from "./cases";
import { FRESH, type It } from "./things";
import { layoutOf, PROJECTS, ROOT, WORKSPACES, type Size } from "../world";
import type { LaidNode } from "../../src/bindings";
import type { State } from "../calm/Shape";
import { type File, type StartsAt, branchOf, isBack, asksIn, rootChats, chatsIn, idOf, wroteFirst, type Ask, type Chat } from "./data";
import { hides, space } from "./fold";
import { shownAWhile } from "../calm/Working";

export type Pane = { kind: "chat"; id: string } | { kind: "split"; dir: "row" | "column"; share: number; a: Pane; b: Pane };
export type Tab = { id: string; project: number; ws: string; tree: Pane; focus: string; pinned?: boolean };
export type Side = "left" | "right";
export type SideHas = { top: string | null; low: string | null };
export type Scope = "chat" | "workspace" | "project";
/** `on`: the list it was done in. It speaks there, or on the window's foot, never in the head of a chat that had no part in it. */
export type Place = "repos" | "explorer" | "skills" | "foot";
export type Result = { says: string; undo?: Partial<S>; at: number; of?: string; on?: Place; /** The chat an answer went to (attack 52): in its own pane, else at the foot, by its name. */ to?: string };
/** A line of Log: what was done here, once the next act has come, or a chat that finished in another workspace. */
export type Past = { says: string; second?: string; at: number; chat?: string; project: number };
/** What an answer did, said in Asks with its chat's name. */
export type Answered = { says: string; name: string; at: number };
/** A split with no room: why, and the other way if that has room. */
export type Refused = { id: string; why: string; offer: "row" | "column" | null; beside?: string };
/** The first chat of a project just opened: what it lacks or where it works. */
export type First = { chat: string; code: "repo" | "none" | "many" | "adding" | "added" | "folder"; repo?: string; repos: string[]; /** A folder without a repo: what is in it, and where it is. */ files?: File[]; folder?: string; /** It was cloned: there was no folder of the person's before. */ cloned?: boolean; /** From where. */ from?: string; harness: "ready" | "missing" | "out" };
/** A view or a page with nothing to show, since when. */
export type Bad = { how: "reading" | "empty" | "failed" | "offline"; at: number };
export type S = {
  size: Size; project: number; ws: Record<number, string>;
  chats: Record<string, Chat>; order: string[]; tabs: Tab[]; front: Record<string, string>;
  /** The workspaces in the title bar, by project, in their order; and whether the list of all is open. */
  pins: Record<number, string[]>; allWs: boolean;
  /** A press on a chat of another workspace: it is shown here, or the person goes there. Rows a scene unfolds. */
  unfold: string[] | null;
  asks: Ask[]; scope: Scope; openAsk: string | null; peeked: string[];
  left: SideHas; right: SideHas; lastTop: Record<Side, string>; lastLow: Record<Side, string>;
  wide: Record<Side, number>; low: Record<Side, number>;
  /** The views whose icon is at the foot, the columns put away, and a lower part folded (false) or opened (true) by hand. */
  lowAt: Record<string, number>; lows: Record<Side, string[]>; shut: Record<Side, boolean>; byHand: Record<Side, boolean | null>;
  result: Result | null; typed: Record<string, string>; said: Record<string, string>;
  /** Which project was stopped; none said, every one. */
  stoppedHere: number | null; stoppedWs: string | null;
  /** Back after half an hour: since when, and which of its lines were opened. */
  away: { from: number; to: number; gone: string[] } | null;
  /** What went wrong and was looked at; what the person wrote last, by chat; what the list is asked to show. */
  looked: string[]; wrote: Record<string, { says: string; when: string }>; find: { ids: string[]; says: string } | null;
  /** The chats whose changed files were looked at. */
  sawFiles: string[];
  /** The second round's: finished chats cleared, the projects out of the bar, bells emptied. */
  /** A page lies over the work (#10906): no view of the rail is the one in front. */
  covered: boolean;
  cleared: boolean; noRail: boolean; heard: string[];
  /** The chat whose bell is open. */
  bell: string | null;
  /** A folder without a repo: its texts, what each chat changed in them, the versions, and whether they are kept (off in Settings). */
  /** Edits that are no longer in the folder, by their moment: somebody went back to before them. */ out: number[]; /** When that was. */ backAt?: string;
  texts: Record<string, string>; edits: Edit[]; versions: Version[]; keeps: boolean;
  /** Finished work, by chat; where the person was before the first piece; whether files have a tick (Try). */
  fin: Record<string, Fin>; walk: string | null; ticks: boolean; /** Under Try: the button says "Read" in place of "Done". */ saysRead: boolean;
  /** The changes of a diff that were thrown away, until Undo. */
  discarded: string[];
  /** What a folder holds beside its files (Try); files of the project that are not saved; the theme draft of a chat, by its id. */ /** Where the project was published, and for whom. */ published: { on: string; open: boolean; at: string } | null; holds: Holds; toSave: string[]; themes: Record<string, string>;
  /** Pages with words that are not saved; what is asked to close with such words in it. */
  unsaved: string[]; leaving: { ids: string[]; go: () => void } | null;
  /** What the file, the vault, the browser and the shell know. */
  it: It;
  /** What was typed on a chat that wakes; a chat that moves at its next pause; a second line in its row; what could not be drawn. */
  words: Record<string, string>; toMove: string | null; second: Record<string, { says: string; act?: string; grave?: boolean }>; broke: "split" | "window" | null;
  /** ⌘K shows the tabs alone. */
  among: "tabs" | "places" | number | null;
  /** Chats that do not run, and why; what the page and two views have in place of their rows; where a dragged tab would open. */
  /** The step of the way in that is up; whether this project is only here; what was kept of the file changed twice. */
  way: "launch" | "reopen" | "welcome" | "create" | "clone" | "signin" | "pick" | "trust" | null; first: First | null; local: boolean; kept: string | null;
  /** The dialog that is up, and the pane whose find bar is out. */
  dialog: { is: "help" } | { is: "versions"; drop?: boolean } | { is: "hand"; id: string } | { is: "start"; harness?: string; at?: StartsAt; picked?: { who: string; harness: string; where: string } } | { is: "end"; id: string } | { is: "leave"; id: string } | { is: "stop"; id: string; ids: string[]; more?: boolean } | { is: "stopping"; ids: string[]; here: boolean | "ws" } | { is: "workspace"; from?: string } | { is: "repo" } | { is: "modal"; row: number; name?: string; chat?: string; ask?: string; at?: number; of?: number } | { is: "discard"; id: string; at: string; file: string } | null; finds: { id: string; asked: number } | null;
  rest: Record<string, How>; bad: Bad | null; drop: { pane: string; dir: "row" | "column" } | null;
  answered: Answered | null; refused: Refused | null;
  past: Past[]; made: Record<number, string[]>; gone: Record<number, string[]>;
  /** Rows taken out of a list, until Undo; whether purlis asks what it may send. */
  hidden: string[]; /** The skill the studio stands on. */ skill?: string; reports: boolean;
  quiet: boolean; stopped: string[] | null; saved: boolean; branch: string | null; palette: boolean; hops: number;
};
let state: S;
/** The second round is shown: what it mends, A, B and C keep as they were. */
let isTwo = false;
const heard = new Set<() => void>();
export const get = () => state;
/** What of the window belongs to the project in front (M, 31 December). */
const LAYOUT = ["left", "right", "lastTop", "lastLow", "wide", "low", "lows", "shut", "byHand"] as const;
const layouts = new Map<number, Partial<S>>();
/** The projects as they came to the front, the last one first. */
export const lately: number[] = [];
/** The tabs and the panes as they came to the front: what closes gives way to the one before it (attack 23). */
const trail: string[] = [], focuses: string[] = [];
export function set(next: Partial<S> | ((s: S) => Partial<S>)) {
  const to = typeof next === "function" ? next(state) : next;
  if (state && to.project !== undefined && to.project !== state.project) {
    lately.unshift(state.project); lately.splice(12);
    layouts.set(state.project, Object.fromEntries(LAYOUT.map((one) => [one, state[one]])) as Partial<S>);
    state = { ...state, ...layouts.get(to.project), ...to };
  } else state = { ...state, ...to };
  const now = state.tabs && tabOf(state);
  if (now && trail.at(-1) !== now.id) { trail.push(now.id); if (trail.length > 200) trail.splice(0, 100); }
  if (now && focuses.at(-1) !== now.focus) { focuses.push(now.focus); if (focuses.length > 200) focuses.splice(0, 100); }
  heard.forEach((one) => one());
}
/** Another project's window, whole (`one/worlds.ts`). */
export const replaceAll = (to: S) => { layouts.clear(); trail.length = 0; focuses.length = 0; state = to; heard.forEach((one) => one()); };
export const listen = (one: () => void) => (heard.add(one), () => void heard.delete(one));

/** Above, what is looked at to choose what to do next; below, what stays in sight beside it. */
const LOWS: Record<Side, string[]> = { left: ["repos", "skills"], right: ["memory", "todos", "personas", "sessions", "vaults"] };
const remembered = (): Record<Side, string[]> => { try { return { ...LOWS, ...JSON.parse(localStorage.getItem("proto-lows") ?? "{}") }; } catch { return LOWS; } };
export function begin(size: Size) {
  layouts.clear();
  trail.length = 0; focuses.length = 0;
  const chats: Record<string, Chat> = {};
  const order: string[] = [];
  const tabs: Tab[] = [];
  const front: Record<string, string> = {};
  const asks: Ask[] = [];
  const ws: Record<number, string> = {};
  for (let p = 0; p < size.projects; p++) {
    ws[p] = WORKSPACES[0];
    for (const one of chatsIn(p, size)) { chats[one.id] = one; order.push(one.id); }
    if (p === 0 && order.length > 0) {
      for (const one of rootChats()) { chats[one.id] = one; order.push(one.id); }
      tabs.push({ id: "0/root", project: 0, ws: ROOT, tree: { kind: "chat", id: "0:8001" }, focus: "0:8001" }); front[`0/${ROOT}`] = "0/root";
    }
    asks.push(...asksIn(p, size));
    const tree = (node: LaidNode): Pane => node.kind === "chat" ? { kind: "chat", id: idOf(p, node.chat) }
      : { kind: "split", dir: (node as { direction: string }).direction as "row", share: (node as { share: number }).share / 1000, a: tree((node as { a: LaidNode }).a), b: tree((node as { b: LaidNode }).b) };
    for (const [at, one] of layoutOf(p, size).tabs.entries()) {
      const made: Tab = { id: `${p}/tab${at}`, project: p, ws: one.workspace ?? WORKSPACES[0], tree: tree(one.tree as LaidNode), focus: "", pinned: one.pinned };
      made.focus = panesOf(made.tree)[0];
      tabs.push(made);
      if (one.front) front[`${p}/${made.ws}`] = made.id;
    }
  }
  state = {
    unfold: null, pins: {}, allWs: false, past: [], made: {}, gone: {}, hidden: [], reports: false, size, project: 0, ws, chats, order, tabs, front, asks, scope: "chat", openAsk: null, peeked: [],
    left: { top: "chats", low: null }, right: { top: "asks", low: null }, lastTop: { left: "chats", right: "asks" }, lastLow: { left: "repos", right: "memory" },
    wide: { left: 0, right: 0 }, low: { left: 0.34, right: 0.34 }, lowAt: {}, lows: remembered(), shut: { left: false, right: false }, byHand: { left: null, right: null }, result: null, typed: {}, said: {}, covered: false, cleared: false, noRail: false, heard: [], bell: null, answered: null, refused: null, quiet: false, stopped: null,
    saved: false, published: null, holds: (new URLSearchParams(location.search).get("holds") ?? "sample") as Holds, toSave: [], themes: {}, branch: null, palette: false, hops: 0, stoppedHere: null, stoppedWs: null, away: null, looked: [], wrote: {}, find: null, sawFiles: [], fin: {}, walk: null, ticks: false, saysRead: false, texts: {}, edits: [], out: [], versions: [], keeps: true, discarded: [], unsaved: [], leaving: null, it: FRESH, words: {}, toMove: null, second: {}, broke: null, among: null, rest: {}, bad: null, drop: null, dialog: null, finds: null, way: null, first: null, local: false, kept: null,
  };
  set({ scope: narrowest(state) });
}

export const panesOf = (tree: Pane): string[] => tree.kind === "chat" ? [tree.id] : [...panesOf(tree.a), ...panesOf(tree.b)];
export const pinsOf = (s: S) => (s.pins[s.project] ?? workspacesOf(s).slice(0, 4)).filter((one) => workspacesOf(s).includes(one));
export const goWs = (one: string) => { set((now) => ({ ws: { ...now.ws, [now.project]: one }, openAsk: null, allWs: false })); if (isTwo) toTerminal(); };
/** It is empty, it is in the list, and one is in it. */
export const makeWs = (one: string) => { set((now) => ({ made: { ...now.made, [now.project]: [...(now.made[now.project] ?? []), one] }, gone: { ...now.gone, [now.project]: (now.gone[now.project] ?? []).filter((is) => is !== one) } })); goWs(one); };
/** A fork has the repos of the one it came from, and none of its chats. */
const forked = new Set<string>();
export const forkWs = (one: string) => { forked.add(one); makeWs(one); };
export const isFork = (s: S) => forked.has(wsOf(s));
export const isMade = (s: S) => s.made[s.project]?.includes(wsOf(s)) === true;
export function deleteWs(one: string) {
  const { project } = state, inIt = (id: string) => state.chats[id]?.project === project && state.chats[id].ws === one;
  if (wsOf(state) === one) goWs(workspacesOf(state).find((is) => is !== one)!);
  set((now) => ({ gone: { ...now.gone, [project]: [...(now.gone[project] ?? []), one] }, order: now.order.filter((id) => !inIt(id)), asks: now.asks.filter((ask) => !inIt(ask.chat)), tabs: now.tabs.filter((tab) => tab.project !== project || (tab.ws !== one && !panesOf(tab.tree).some(inIt))) }));
}
export const pinWs = (one: string) => set((now) => ({ pins: { ...now.pins, [now.project]: pinsOf(now).includes(one) ? pinsOf(now).filter((is) => is !== one) : [...pinsOf(now), one] } }));
export const movePin = (one: string, by: number) => set((now) => {
  const all = pinsOf(now), next = all.filter((is) => is !== one);
  next.splice(all.indexOf(one) + by, 0, one);
  return { pins: { ...now.pins, [now.project]: next } };
});
export const wsOf = (s: S) => s.ws[s.project] ?? WORKSPACES[0];
export const atRoot = (s: S) => wsOf(s) === ROOT;
export const tabsOf = (s: S) => s.tabs.filter((one) => one.project === s.project && one.ws === wsOf(s));
/** One place on in the strip, for whoever does not drag. A pinned tab stays among the pinned ones. */
export const besideTab = (id: string, by: -1 | 1) => { const all = pinnedFirst(tabsOf(state)), at = all.findIndex((one) => one.id === id), to = all[at + by]; return to && Boolean(to.pinned) === Boolean(all[at]?.pinned) ? to : undefined; };
export function moveTab(id: string, by: -1 | 1) {
  const to = besideTab(id, by);
  if (!to) return;
  set((s) => { const a = s.tabs.findIndex((one) => one.id === id), b = s.tabs.findIndex((one) => one.id === to.id), tabs = [...s.tabs]; [tabs[a], tabs[b]] = [tabs[b], tabs[a]]; return { tabs }; });
}
/** Pinned tabs first, as today. */
export const pinnedFirst = (all: Tab[]) => [...all.filter((one) => one.pinned), ...all.filter((one) => !one.pinned)];
export const tabOf = (s: S) => { const all = tabsOf(s); return all.find((one) => one.id === s.front[`${s.project}/${wsOf(s)}`]) ?? all[0]; };
export const frontOf = (s: S): string | undefined => tabOf(s)?.focus;
export const workspacesOf = (s: S) => [...WORKSPACES.slice(0, s.project === 0 ? s.size.workspaces : Math.min(3, s.size.workspaces)), ...(s.made[s.project] ?? [])].filter((one) => !s.gone[s.project]?.includes(one));
export const projectsOf = (s: S) => PROJECTS.slice(0, s.size.projects);
/** A workspace's list holds what works there, and everything below that, wherever it works. */
export function listedIn(s: S, ws: string, id: string): boolean {
  let one: Chat | undefined = s.chats[id];
  for (let up = 0; one !== undefined && up < 40; up++) {
    if (one.ws === ws) return true;
    one = one.from !== undefined && s.order.includes(one.from) ? s.chats[one.from] : undefined;
  }
  return false;
}
/** The workspace a chat is on screen in, if it is. */
export const openIn = (s: S, id: string) => s.tabs.find((one) => one.project === s.chats[id]?.project && panesOf(one.tree).includes(id))?.ws;
export const asksOf = (s: S, scope: Scope): Ask[] => s.asks.filter((one) => one.project === s.project && (
  scope === "project" || one.draw !== undefined || (scope === "workspace" ? listedIn(s, wsOf(s), one.chat) : one.chat === frontOf(s) || (tabOf(s) !== undefined && panesOf(tabOf(s)!.tree).includes(one.chat)))));
export const narrowest = (s: S): Scope => (["chat", "workspace"] as const).find((one) => asksOf(s, one).length > 0) ?? "project";

/** One line, where the person acted or on the foot of the pane in front, for 8 s. */
export const saidIn = (result: Result, id: string) => !onFoot(state, result) && listOf(state, result) === null && (result.of === undefined || result.of === id);
/** The list it was done in, while that list is in sight. */
export function listOf(s: S, result: Result | null): Place | null {
  const on = result?.on;
  if (!on || on === "foot" || s.covered || s.shut.left) return null;
  return s.left.top === on || (s.left.low === on && lowOpen(s, "left")) ? on : null;
}
/** One function says every line about an answer, and it takes the chat that asked, never "the chat in front". */
export const saidTo = (s: S, { says, to }: Result) => {
  const name = to === undefined || to === frontOf(s) || PLANT_FRONT ? undefined : s.chats[to]?.name;
  return name === undefined ? says : /\b(this|the) chat\b/i.test(says) ? says.replace(/\b(this|the) chat\b/i, name) : `${says}: ${name}`;
};
/** The old way, for one/asks52.mjs: the chat in front is said to have got it. */
const PLANT_FRONT = new URLSearchParams(location.search).get("plant") === "front";
/** The window's foot has room for a whole line; a pane's head and a tab have not. */
const HEAD_HOLDS = 26;
export const onFoot = (s: S, result: Result | null) => {
  if (result === null || listOf(s, result) !== null) return false;
  const tab = tabOf(s);
  if (result.to !== undefined && result.to !== frontOf(s)) return true;
  return result.on !== undefined || result.says.length > HEAD_HOLDS || tab === undefined || (result.undo !== undefined && panesOf(tab.tree).length === 1);
};
/** What could be undone, or was said of a list, goes into Log when the next act takes its place. */
const passed = (next: string): Past[] => {
  const was = state.result;
  return was && was.says !== next && (was.undo || was.on) ? [{ says: was.says, at: was.at > 0 ? was.at : Date.now(), project: state.project }, ...state.past].slice(0, 60) : state.past;
};
const UNDO_FOR = 60_000, SAID_FOR = 8000;
export function say(says: string, undo?: Partial<S>, on?: Place, to?: string) {
  const at = Date.now();
  set({ result: { says, undo, at, on, to }, past: passed(says) });
  // It is said in the pane it was done in: another one has done nothing. What is said may bring a pane to the front itself.
  setTimeout(() => state.result?.at === at && set({ result: { ...state.result, of: to ?? frontOf(state) } }));
  // With an Undo it stands for a minute, or until the next act, wherever the person goes: as long as it can be undone. Without
  // one it stands for 8 s, and goes at once when the person goes to another page (151). Then it is a line in Log.
  const over = () => { if (state.result?.at === at) set({ result: null, past: passed("") }); };
  const held = () => document.querySelector(".w-result:hover, .w-result:focus-within") !== null;
  const place = () => `${state.project} ${state.covered} ${frontOf(state) ?? ""} ${document.querySelector(".sf-page h1")?.textContent ?? ""}`;
  let was = "";
  const timer = setInterval(() => {
    if (state.result?.at !== at) return clearInterval(timer);
    const age = Date.now() - at;
    // The act itself may lead somewhere: where it was said is where the person is half a second later.
    if (age > 500) was ||= place();
    if (undo ? age > UNDO_FOR && !held() : age > SAID_FOR || (was !== "" && was !== place())) { clearInterval(timer); over(); }
  }, 250);
}
const change = (id: string, to: Partial<Chat>) => ({ chats: { ...state.chats, [id]: { ...state.chats[id], ...to } } });
const putTab = (id: string, to: Partial<Tab>) => state.tabs.map((one) => (one.id === id ? { ...one, ...to } : one));

const WRONG: readonly State[] = ["failed", "stuck"];
const lookedAt = (id: string) => (WRONG.includes(state.chats[id]?.state) && !state.looked.includes(id) ? { looked: [...state.looked, id] } : {});
export const wentWrong = (s: S, chat: Chat) => WRONG.includes(chat.state) && !s.looked.includes(chat.id);
/** Done with what a chat brought. The chat stays where it is. */
export function handled(id: string) {
  const chat = state.chats[id];
  if (!chat?.news) return;
  // Read, and its program is there: it is idle.
  set(change(id, { news: false, ...(chat.state === "ended" ? { state: "idle" as const, doing: "Idle" } : {}) }));
  say(`Done: ${chat.name}`, { chats: { ...state.chats, [id]: { ...state.chats[id], news: true } } });
}
/** What the person wrote to it last. A task was given its words by a chat, so it has none of theirs. */
export const askedOf = (chat: Chat | undefined): { says: string; when: string } | null =>
  chat === undefined ? null : state.wrote[chat.id] ?? wroteFirst(chat);
/** Written to: it is read, and it works for a moment. `own`: what it answers is scripted, and ends it. A chat takes its name from
 *  its first words; its workspace never does. */
export function wrote(id: string, says: string, own = false) {
  const chat = state.chats[id];
  if (!chat || says.trim() === "" || heldBack(state, chat)) return;
  const goes = ["idle", "ended", "hibernated", "failed"].includes(chat.state);
  set({ wrote: { ...state.wrote, [id]: { says: says.trim(), when: new Date().toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" }) } }, ...change(id, { news: false, ...(chat.name === "New chat" ? { name: says.trim().slice(0, 60) } : {}), ...(goes ? { state: "working" as const, doing: "Thinking" } : {}) }) });
  if (goes && !own) setTimeout(() => state.chats[id]?.state === "working" && set({ ...change(id, { state: "ended", doing: "Finished just now", news: chat.from === undefined }), sawFiles: state.sawFiles.filter((one) => one !== id) }), 4000);
}

export function openChat(id: string) {
  const chat = state.chats[id];
  if (chat === undefined) return;
  // Opening is not handling: a finished chat stays to read until Done, or until it is written to.
  const read = lookedAt(id);
  // On screen somewhere: there, for a chat is never shown twice. Else in the workspace in front, if its list holds it; else at home.
  const page = id.startsWith("page:"), front = state.ws[chat.project] ?? WORKSPACES[0];
  const had = state.tabs.find((one) => one.project === chat.project && (!page || one.ws === chat.ws) && panesOf(one.tree).includes(id));
  const ws = had?.ws ?? (!page && state.project === chat.project && listedIn(state, front, id) ? front : chat.ws);
  // A chat that was closed stands in Chats again (8).
  if (!page && !state.order.includes(id)) set({ order: [id, ...state.order] });
  const at = `${chat.project}/${ws}`, name = state.tabs.some((one) => one.id === `tab-${id}`) ? `tab-${id}-${++made}` : `tab-${id}`;
  const tabs = had ? putTab(had.id, { focus: id }) : [...state.tabs, { id: name, project: chat.project, ws, tree: { kind: "chat", id }, focus: id } as Tab];
  set({ ...read, project: chat.project, ws: { ...state.ws, [chat.project]: ws }, tabs, front: { ...state.front, [at]: had?.id ?? name } });
  // Whatever brings a chat to the front brings the keyboard into its terminal.
  if (isTwo) toTerminal();
}
/** A press in the list: the chat stands in the tab in front (M, 31 December). One that is in sight somewhere is gone to; a split, a
 *  pinned tab and a page are never taken away for it: then it has a tab of its own. */
export function pickChat(id: string) {
  const chat = state.chats[id], tab = tabOf(state), tree = tab?.tree;
  const shown = state.tabs.some((one) => one.project === chat?.project && panesOf(one.tree).includes(id));
  const page = tree?.kind === "chat" && tree.id.startsWith("page:") && !tree.id.startsWith("page:empty:");
  if (!chat || !tab || shown || tab.pinned || tree?.kind !== "chat" || page || chat.project !== state.project || !listedIn(state, wsOf(state), id)) return openChat(id);
  set({ ...lookedAt(id), tabs: putTab(tab.id, { tree: { kind: "chat", id }, focus: id }) });
  toTerminal();
}
/** "Done, next": the next piece stands where this one stood, also in a split. */
export const replacePane = (id: string, to: string) => { const tab = tabOf(state); if (!tab) return; set({ ...lookedAt(to), tabs: putTab(tab.id, { tree: swap(tab.tree, id, () => ({ kind: "chat", id: to })) ?? tab.tree, focus: to }) }); };
/** To the workspace it works in: its pane goes along, for it is never shown twice. */
export function takeHome(id: string) {
  const chat = state.chats[id], tab = state.tabs.find((one) => one.project === chat.project && panesOf(one.tree).includes(id));
  if (tab && tab.ws !== chat.ws) {
    const left = swap(tab.tree, id, () => null);
    set({ tabs: left === null ? state.tabs.filter((one) => one.id !== tab.id) : putTab(tab.id, { tree: left, focus: panesOf(left).includes(tab.focus) ? tab.focus : panesOf(left)[0] }) });
  }
  goWs(chat.ws);
  openChat(id);
}
export const focusPane = (id: string) => { const tab = tabOf(state); if (tab && tab.focus !== id) set({ tabs: putTab(tab.id, { focus: id }), ...lookedAt(id) }); };
/** `stay`: the arrows on the strip, which keep the keyboard there. */
export const showTab = (id: string, stay = false) => { set((s) => ({ front: { ...s.front, [`${s.project}/${wsOf(s)}`]: id } })); if (isTwo && !stay) toTerminal(); };
/** What is not saved is asked about before it goes. */
function asksFirst(ids: string[], go: () => void) {
  const mine = ids.filter((one) => state.unsaved.includes(one));
  if (mine.length > 0) set({ leaving: { ids: mine, go } });
  return mine.length > 0;
}
/** What a chat's branch has that main has not, set by one/real.ts: this file imports no part that knows. */
export const left: { in?: (s: S, id: string) => string | undefined; send?: (id: string, says: string) => void } = {};
const leftSays = (ids: string[]) => ids.flatMap((id) => { const says = left.in?.(state, id); return says ? [` ${says}.`] : []; }).join("");
export function closeTab(id: string) {
  const whole = state.tabs.find((one) => one.id === id);
  if (whole && asksFirst(panesOf(whole.tree), () => closeTab(id))) return;
  const all = tabsOf(state);
  const at = all.findIndex((one) => one.id === id);
  const next = [...trail].reverse().map((one) => all.find((two) => two.id === one && one !== id)).find(Boolean) ?? all[at + 1] ?? all[at - 1];
  const before = { tabs: state.tabs, front: state.front };
  set((s) => ({ tabs: s.tabs.filter((one) => one.id !== id), front: tabOf(s)?.id === id && next ? { ...s.front, [`${s.project}/${wsOf(s)}`]: next.id } : s.front }));
  say(all[at] && panesOf(all[at].tree).every((one) => one.startsWith("page:")) ? "Closed" : `Tab closed. Its chats go on${whole && panesOf(whole.tree).some((one) => state.words[one]?.trim() || state.fin[one]?.words?.trim() || state.fin[one]?.comments.length) ? ", and what you wrote is kept" : ""}.${leftSays(whole ? panesOf(whole.tree) : [])}`, before);
  back();
}
/** The keyboard to the first of these places that is there. What just closed (a menu, ⌘K) hands
 *  the keyboard back a moment later, so it is asked for again until the person presses anything. */
let seeking = 0;
/** When an act last said where the keyboard goes: the rule "never to nothing" does not decide over it. */
let soughtAt = -Infinity;
export function keyTo(...places: (string | (() => HTMLElement | null))[]) {
  const mine = ++seeking;
  let found = false;
  soughtAt = performance.now();
  const go = () => {
    if (mine !== seeking) return;
    const to = places.map((css) => (typeof css === "string" ? document.querySelector<HTMLElement>(css) : css())).find(Boolean);
    // What opened since (⌘K, a dialog, a name being typed) keeps the keyboard.
    if ((to?.closest(".w-pane, .w-start") || places[0] === home) && (state.palette || state.dialog || state.way || document.activeElement?.closest(".hm-typed"))) return;
    if (to) found = true;
    if (to && document.activeElement !== to) to.focus();
  };
  for (const at of [0, 50, 150, 300]) setTimeout(() => requestAnimationFrame(go), at);
  // On a busy Mac the place itself comes later: a new chat's terminal. It is waited for, as long as the keyboard stands nowhere.
  for (const at of [500, 800, 1200, 1700]) setTimeout(() => { if (!found && (document.activeElement ?? document.body) === document.body) requestAnimationFrame(go); }, at);
  setTimeout(() => {
    const end = () => { if (mine === seeking) seeking += 1; };
    addEventListener("keydown", end, { once: true, capture: true });
    addEventListener("pointerdown", end, { once: true, capture: true });
  });
}
const FRONT = [/* A remark that was being written has the keyboard before the page it stands on (61.2). */ '.w-pane[data-front] .fw-write textarea', ".w-pane[data-front] :is(.w-term, .n-term textarea, .pg[tabindex], .pg .cm-content, .pg .pg-web, .fw)", ".w-start button"];
/** To type in at once: the terminal of the pane in front. */
export const toTerminal = () => keyTo(...FRONT);
/** The one way back after an act, a menu or a dialog: where the keyboard came from (one/wayback.ts). Never by itself to a prompt. */
export const back = () => keyTo(home);
/** The same, where no one asked for it: something closed, or took its own place away. An act that said where the keyboard goes, shortly before or since, is
 *  never overruled: its place may still be on its way. */
export const actSaid = (since: number) => soughtAt > since - 400;
const toAsk = () => keyTo('[data-view="asks"] .w-ask :is(.w-answers button, .w-reply input)', '[data-view="asks"] .w-rest', ...FRONT);
/** While everything is stopped no chat starts, as in the app (ADR 0071). */
export const isStopped = (s: S) => s.stopped !== null && (s.stoppedHere === null || (s.stoppedHere === s.project && (s.stoppedWs === null || s.stoppedWs === wsOf(s))));
/** Who a new chat starts as: the project's default persona. */
export const starts = { who: () => "steward" };
/** Whether a stop holds this chat back: every way to start, resume, wake or write to it asks here (180). */
export const heldBack = (s: S, chat: Pick<Chat, "project" | "ws"> | undefined) => s.stopped !== null && chat !== undefined && (s.stoppedHere === null || (s.stoppedHere === chat.project && (s.stoppedWs === null || s.stoppedWs === chat.ws)));
export const HELD = "Chats are stopped. Press Let chats start first, at the foot of the window";
const halted = () => {
  if (!isTwo || !isStopped(state)) return false;
  say(HELD);
  return true;
};
let made = 0;
function newChat(name = "New chat", who = starts.who()): Chat {
  made += 1;
  return { id: `${state.project}:new${made}`, project: state.project, name, who, ws: wsOf(state), state: "idle", news: false, doing: "Idle", context: 2 };
}
export const startAs = (who: string) => startChat(who);
/** While chats are stopped it is made all the same, and waits. Whoever wants to write in it takes the id from here, never the chat in front. */
export const WAITS = "Starts when you let chats start";
export function startChat(who?: unknown): string {
  const chat = { ...newChat("New chat", typeof who === "string" ? who : undefined), ...(isTwo && isStopped(state) ? { doing: WAITS, starts: "" } : {}) };
  set((s) => ({ chats: { ...s.chats, [chat.id]: chat }, order: [chat.id, ...s.order] }));
  if (!inPlace(chat.id)) openChat(chat.id);
  toTerminal();
  return chat.id;
}
/** In an empty tab what is chosen takes its place. */
export function inPlace(id: string) {
  const tab = tabOf(state), was = tab?.focus;
  if (!tab || !was?.startsWith("page:empty:") || panesOf(tab.tree).includes(id)) return false;
  set({ tabs: putTab(tab.id, { tree: swap(tab.tree, was, () => ({ kind: "chat", id }))!, focus: id }) });
  return true;
}
/** `+` and ⌘T: a tab with nothing in it. It starts nothing by itself; one that is empty already comes to the front. */
export function emptyTab() {
  const had = tabsOf(state).find((one) => one.tree.kind === "chat" && one.tree.id.startsWith("page:empty:"));
  made += 1;
  const id = had?.focus ?? `page:empty:${made}`;
  if (!had) set((s) => ({ chats: { ...s.chats, [id]: { ...newChat("New tab"), id, doing: "" } } }));
  openChat(id);
  keyTo(`[data-kind="empty"] input`);
}
const swap = (tree: Pane, id: string, to: (was: Pane) => Pane | null): Pane | null => {
  if (tree.kind === "chat") return tree.id === id ? to(tree) : tree;
  const a = swap(tree.a, id, to), b = swap(tree.b, id, to);
  return a && b ? (a === tree.a && b === tree.b ? tree : { ...tree, a, b }) : a ?? b;
};
const splitIn = (tree: Pane, id: string, dir: "row" | "column", made: string) => swap(tree, id, (was) => ({ kind: "split", dir, share: 0.5, a: was, b: { kind: "chat", id: made } }))!;
/** Why this pane cannot be split that way: a pane in view would have to go. Else nothing. */
export function splitRefused(s: S, id: string, dir: "row" | "column"): Refused | null {
  const tab = tabOf(s);
  if (!tab || space.least === null) return null;
  const no = (way: "row" | "column") => hides(tab.tree, tab.focus, splitIn(tab.tree, id, way, "made"), "made");
  if (!no(dir)) return null;
  const other = dir === "row" ? "column" : "row";
  const offer = no(other) ? null : other;
  const why = dir === "row" ? `Too narrow to split: a pane would have under ${Math.round((space.least.width - 34) / 7.8)} columns.` : "Too short to split: a pane would have under 8 rows.";
  return { id, why: offer ? why : `${why} Close a pane or make the window larger.`, offer };
}
export function split(id: string, dir: "row" | "column", beside?: string) {
  const tab = tabOf(state);
  if (!tab) return;
  if (beside !== undefined && panesOf(tab.tree).includes(beside)) return focusPane(beside);
  if (beside === undefined && halted()) return;
  const refused = splitRefused(state, id, dir);
  if (refused) {
    set({ refused: { ...refused, beside } });
    return keyTo(".w-refused button");
  }
  const chat = beside === undefined ? newChat() : state.chats[beside];
  const tree = splitIn(tab.tree, id, dir, chat.id);
  set((s) => ({ refused: null, chats: { ...s.chats, [chat.id]: chat }, order: s.order.includes(chat.id) || chat.id.startsWith("page:") ? s.order : [chat.id, ...s.order], tabs: putTab(tab.id, { tree, focus: chat.id }).filter((one) => one.id === tab.id || one.tree.kind !== "chat" || one.tree.id !== chat.id) }));
  toTerminal();
}
export function closePane(id: string) {
  const tab = tabOf(state);
  if (!tab) return;
  const tree = swap(tab.tree, id, () => null);
  if (tree === null) return closeTab(tab.id);
  if (asksFirst([id], () => closePane(id))) return;
  const before = { tabs: state.tabs };
  set({ tabs: putTab(tab.id, { tree, focus: panesOf(tree).includes(tab.focus) ? tab.focus : [...focuses].reverse().find((one) => panesOf(tree).includes(one)) ?? panesOf(tree)[0] }) });
  say(id.startsWith("page:") ? "Closed" : `Pane closed. ${state.chats[id]?.state === "ended" ? "Its chat stays in Chats." : "Its chat goes on."}${leftSays([id])}`, before);
  back();
}
/** A split's share, by the first chat on each side of it. */
export function setShare(node: Pane, share: number) {
  const tab = tabOf(state);
  const walk = (one: Pane): Pane => one === node && one.kind === "split" ? { ...one, share: Math.min(0.85, Math.max(0.15, share)) }
    : one.kind === "split" ? { ...one, a: walk(one.a), b: walk(one.b) } : one;
  if (tab) set({ tabs: putTab(tab.id, { tree: walk(tab.tree) }) });
}
/** What stays done after a stop. Nothing is put back, so nothing offers to. */
export const stopSays = (chat: Chat) => {
  const branch = branchOf(chat);
  return `Stopped. ${branch?.changed ? `${branch.changed} ${branch.changed === 1 ? "file" : "files"} changed` : "No files changed"}.${branch?.pushed ? ` ${branch.pushed}.` : branch?.changed ? " Nothing pushed." : ""}`;
};
export function stopChat(id: string) {
  set(change(id, { state: "idle", doing: "Stopped by you" }));
  say(id === frontOf(state) ? stopSays(state.chats[id]) : `${state.chats[id].name}: ${stopSays(state.chats[id])}`);
  back();
}
/** Every chat under this one, however deep. */
export const under = (s: S, id: string): string[] => Object.values(s.chats).filter((one) => one.from === id).flatMap((one) => [one.id, ...under(s, one.id)]);
/** A chat and everything under it: those that work, and those that wait for an answer. */
/** `only`: those that were shown, when they were asked about. */
export function stopTree(id: string, only?: string[]) {
  const ids = (only ?? [id, ...under(state, id)]).filter((one) => [...(only ? ["waiting"] : []), "working", "needs", "stuck"].includes(state.chats[one].state));
  const chats = { ...state.chats };
  for (const one of ids) chats[one] = { ...chats[one], state: "idle", doing: "Stopped by you" };
  set({ chats, asks: state.asks.filter((one) => !ids.includes(one.chat)) });
  if (ids.length === 0) say("None of them was at work");
  else say(ids.length === 1 ? "Stopped 1 chat. What it changed stays" : `Stopped ${ids.length} chats. What they changed stays`);
  back();
}
export const hibernate = (id: string) => set(change(id, { state: "hibernated", doing: "Hibernated", news: false }));
/** The chats a press would stop: this project's, or every one. */
export const running = (s: S, here: boolean) => Object.values(s.chats).filter((one) => one.state === "working" && (!here || one.project === s.project));
/** In its turn: at work, or held up in it by an ask. A chat that needs the person is stopped as one that works is, so the number does not change when it asks (70.1). */
const IN_TURN = new URLSearchParams(location.search).get("plant") === "onlyworks" ? ["working"] : ["working", "needs", "stuck"];
/** All that a press stops: those in their turn, and those that wait on them. The foot, the question, its button and ⌘K say this one number (173). */
export const wouldStop = (s: S, here: boolean | "ws") => {
  const ids = Object.values(s.chats).filter((one) => IN_TURN.includes(one.state) && (here === false || one.project === s.project) && (here !== "ws" || one.ws === wsOf(s))).map((one) => one.id);
  return [...ids, ...stopsToo(s, ids)];
};
/** Those that wait on a chat, where every chat they wait on is stopped. */
export const stopsToo = (s: S, ids: readonly string[]) => {
  const out = new Set(ids);
  const under = (id: string): string[] => Object.values(s.chats).filter((one) => one.from === id).flatMap((one) => [one.id, ...under(one.id)]);
  return Object.values(s.chats).filter((one) => one.state === "waiting" && !out.has(one.id) && (under(one.id).some((id) => out.has(id)) || ids.some((id) => s.chats[id].ws === one.ws && s.chats[id].project === one.project))).map((one) => one.id);
};
export function stopAll(here: boolean | "ws" = false) {
  if (state.stopped !== null) {
    // It only lets them start: none goes back to work by it (ADR 0071).
    set((s) => ({ stopped: null, stoppedHere: null, stoppedWs: null, result: s.result?.says === HELD ? null : s.result }));
    // What was asked for while they were stopped begins now, each with its own words.
    for (const one of Object.values(state.chats)) if (one.starts !== undefined) { const says = one.starts; set((s) => ({ chats: { ...s.chats, [one.id]: { ...s.chats[one.id], starts: undefined, doing: "Idle" } } })); if (says) left.send?.(one.id, says); }
    return;
  }
  const ids = wouldStop(state, here);
  const chats = { ...state.chats };
  // One that waits on another is stopped too: no ring and no "Waiting" stays behind (170).
  for (const id of ids) chats[id] = { ...chats[id], state: "idle", doing: "Stopped by you" };
  set({ chats, stopped: ids, stoppedHere: here ? state.project : null, stoppedWs: here === "ws" ? wsOf(state) : null });
}
/** For a moment after an answer nothing is answered: the next ask stands where the last one did,
 *  so the second press of two would answer a question nobody has read. */
let heldUntil = 0;
export const hold = () => { heldUntil = performance.now() + 400; };
const SCOPES: Scope[] = ["chat", "workspace", "project"];
/** What Asks shows once `id` has gone: the ask that took its place, or the next scope that has one. */
function nextAsk(id: string, asks: Ask[]): Partial<S> {
  const after = { ...state, asks };
  const at = asksOf(state, state.scope).findIndex((one) => one.id === id);
  const here = asksOf(after, state.scope);
  if (here.length > 0) return { openAsk: (here[Math.max(0, at)] ?? here[0]).id };
  const scope = SCOPES.slice(SCOPES.indexOf(state.scope) + 1).find((one) => asksOf(after, one).length > 0);
  return scope === undefined ? { openAsk: null } : { scope, openAsk: asksOf(after, scope)[0].id };
}
function tell(says: string, name: string) {
  const at = Date.now();
  set({ answered: { says, name, at } });
  setTimeout(() => state.answered?.at === at && set({ answered: null }), 8000);
}
/** An answer: the ask goes, its chat works on, and the next ask of the scope opens. */
export function answer(ask: Ask, says: string, { inPane = false, stop = false } = {}) {
  if (isTwo) {
    if (performance.now() < heldUntil) return;
    hold();
    const asks = state.asks.filter((one) => one.id !== ask.id);
    const more = asks.some((one) => one.chat === ask.chat);
    const now: Partial<Chat> = stop || state.stopped !== null ? { state: "idle", doing: "Stopped by you" } : { state: "working", doing: "Thinking" };
    set({ ...nextAsk(ask.id, asks), asks, ...(more && !stop ? {} : change(ask.chat, now)), ...(state.stopped !== null && !stop ? { stopped: [...state.stopped, ask.chat] } : {}) });
    // Said where it was answered: on the chat's own pane, or in Asks.
    if (inPane) { say(says); toTerminal(); }
    else { tell(says, state.chats[ask.chat].name); toAsk(); }
    return;
  }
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
  if (key !== "Enter" || now.trim() === "" || halted()) return;
  const chat = state.chats[id];
  set({
    typed: { ...state.typed, [id]: "" }, said: { ...state.said, [id]: `${state.said[id] ?? ""}${now}\n\n` },
    ...change(id, { state: "working", doing: "Thinking", name: chat.name === "New chat" ? now.slice(0, 60) : chat.name }),
  });
  setTimeout(() => state.chats[id]?.state === "working" && set({
    said: { ...state.said, [id]: `${state.said[id] ?? ""}● Done. This is a prototype, so nothing was run.\n\n> ` },
    ...change(id, { state: "ended", doing: "Finished just now", news: frontOf(state) !== id }),
  }), 2600);
}

// ---- The side columns ------------------------------------------------------------------------
/** The rail has icons at both ends (`ends.tsx`), and whether the window has room for two parts. */
export const ends = { on: false, tall: true };
export const lowsOf = (s: S, side: Side) => s.lows[side];
/** Open while there is room, unless the person said otherwise. */
export const lowOpen = (s: S, side: Side, tall = ends.tall) => s.byHand[side] ?? (tall && side === "left");
const setHand = (side: Side, open: boolean) => ({ byHand: { ...state.byHand, [side]: open === (ends.tall && side === "left") ? null : open } });
const lowKey = (s: S, side: Side) => `${s.project}/${side}`;
/** The lower part's share of its column: this project's own, in every workspace, else the first one. */
export const lowShare = (s: S, side: Side) => s.lowAt[lowKey(s, side)] ?? s.low[side];
/** Its title and two rows; above it a title and three rows. Pulled well under the least, it folds. */
export const LOW_LEAST = 112, UP_LEAST = 152, LOW_FOLDS = 72;
export const pullLow = (side: Side, px: number, column: number) => {
  const open = px >= LOW_FOLDS;
  const most = Math.max(LOW_LEAST, column - UP_LEAST);
  set({ ...(open ? { lowAt: { ...state.lowAt, [lowKey(state, side)]: Math.min(most, Math.max(LOW_LEAST, px)) / column } } : {}), ...setHand(side, open) });
};
export const keepLow = (side: Side, share: number) => set({ lowAt: { ...state.lowAt, [lowKey(state, side)]: share } });
export const firstLow = (side: Side) => { const { [lowKey(state, side)]: _, ...rest } = state.lowAt; set({ lowAt: rest, ...setHand(side, true) }); };
export const toggleEnd = (side: Side) => {
  if (state.shut[side]) return set({ shut: { ...state.shut, [side]: false }, ...setHand(side, true) });
  if (state[side].low !== null) set(setHand(side, !lowOpen(state, side)));
};
/** A view in its own part, open. */
export function showEnd(side: Side, id: string) {
  const low = state.lows[side].includes(id);
  set({ covered: false, [side]: { ...state[side], [low ? "low" : "top"]: id }, shut: { ...state.shut, [side]: false }, ...(low ? setHand(side, true) : {}), ...(side === "left" && id !== "explorer" && !low ? { branch: null } : {}) } as Partial<S>);
}
/** A press on an icon: its part shows it. On the lit one: the lower part folds, the upper takes the column away. */
export function pressEnd(side: Side, id: string) {
  const low = state.lows[side].includes(id);
  // Under a page that covers the work a press brings the view back, and never puts it away.
  if (state.covered) return showEnd(side, id);
  if (!state.shut[side] && !low && state[side].top === id) return set({ shut: { ...state.shut, [side]: true } });
  if (!state.shut[side] && low && state[side].low === id && lowOpen(state, side)) return set(setHand(side, false));
  showEnd(side, id);
}
export function moveEnd(side: Side, id: string, to: "up" | "low") {
  const was = state.lows[side];
  const lows = { ...state.lows, [side]: to === "low" ? [id, ...was] : was.filter((one) => one !== id) };
  const has = state[side];
  const first = side === "left" ? ["chats", "explorer", "search", "repos", "skills"] : ["asks", "updates", "notices", "memory", "todos", "personas"];
  // The upper part always has one to show.
  if (to === "low" && first.every((one) => lows[side].includes(one))) return say("One view stays in the upper part");
  const next: SideHas = to === "low"
    ? { top: has.top === id ? first.find((one) => !lows[side].includes(one))! : has.top, low: id }
    : { top: id, low: has.low === id ? (lows[side][0] ?? null) : has.low };
  localStorage.setItem("proto-lows", JSON.stringify(lows));
  set({ lows, [side]: next, shut: { ...state.shut, [side]: false }, ...(to === "low" ? setHand(side, true) : {}) } as Partial<S>);
}
export function pressView(side: Side, view: string) {
  if (ends.on) return pressEnd(side, view);
  const has = state[side];
  if (has.low === view) return set({ [side]: { ...has, low: null } } as Partial<S>);
  if (has.top === view && isTwo) return set({ [side]: { ...has, top: null }, lastTop: { ...state.lastTop, [side]: view } } as Partial<S>);
  if (has.top === view) return set({ [side]: { top: null, low: null }, lastTop: { ...state.lastTop, [side]: view } } as Partial<S>);
  set({ [side]: { ...has, top: view }, lastTop: { ...state.lastTop, [side]: view }, ...(view === "explorer" ? {} : { branch: null }) } as Partial<S>);
}
export function moveView(side: Side, view: string, to: "top" | "low" | "gone") {
  if (ends.on) {
    if (to !== "gone") return moveEnd(side, view, to === "low" ? "low" : "up");
    if (state.lows[side].includes(view)) return set(setHand(side, false));
    set({ shut: { ...state.shut, [side]: true } });
    return void setTimeout(() => document.activeElement === document.body && back(), 200);
  }
  const has = state[side];
  const other = side === "left" ? "chats" : "asks";
  const next: SideHas = to === "low" ? { top: has.top === view ? (has.low ?? other) : has.top ?? other, low: view }
    : to === "top" ? { top: view, low: has.top } : has.low === view ? { ...has, low: null } : isTwo ? { ...has, top: null } : { top: has.low, low: null };
  if (side === "right" && next.low === "asks") next.low = null;
  set({ [side]: next, ...(next.low ? { lastLow: { ...state.lastLow, [side]: next.low } } : {}) } as Partial<S>);
  // Closed from its own menu, the keyboard would be on nothing.
  if (to === "gone") setTimeout(() => document.activeElement === document.body && back(), 200);
}
/** ⌘J: the lower part away, or back. */
export const toggleLow = (side: Side) => ends.on ? toggleEnd(side) : state[side].low ? moveView(side, state[side].low!, "gone") : moveView(side, state.lastLow[side], "low");
export function showAsks() {
  const scope = narrowest(state);
  set({ scope, openAsk: asksOf(state, scope)[0]?.id ?? null, ...(ends.on ? {} : { right: { ...state.right, top: "asks" } }) });
  if (ends.on) showEnd("right", "asks");
  if (isTwo) return toAsk();
  requestAnimationFrame(() => (document.querySelector<HTMLElement>('[aria-label="Attention"] .w-answers button') ?? document.querySelector<HTMLElement>('[aria-label="Attention"] button'))?.focus());
}

// ---- The second round --------------------------------------------------------------------------
/** The save GitHub refused: stopped until you act, so it is an ask, and the hand counts it. */
const REFUSED: Ask = { id: "save", project: 0, chat: "", kind: "save", asks: "The project could not be saved", more: "GitHub refused the push. Your changes are kept on this machine.", age: "5 h" };
export function second(on: boolean) {
  isTwo = on;
  const has = state.asks.some((one) => one.id === "save");
  if (on && !has && state.size.noise && !state.saved) set({ asks: [REFUSED, ...state.asks] });
  if (!on && has) set({ asks: state.asks.filter((one) => one.id !== "save") });
}
/** Resolves when it is done, so the button that asked shows its own work. */
export const saveAgain = () => shownAWhile(new Promise<void>((done) => setTimeout(() => {
  const asks = state.asks.filter((one) => one.id !== "save");
  set({ saved: true, ...nextAsk("save", asks), asks });
  tell("Saved", "The project");
  toAsk();
  done();
}, 1400)));
export function showSave() {
  set({ scope: "project", openAsk: "save", ...(ends.on ? {} : { right: { ...state.right, top: "asks" } }) });
  if (ends.on) showEnd("right", "asks");
  requestAnimationFrame(() => document.querySelector<HTMLElement>('[aria-label="Attention"] .w-answers button')?.focus());
}
/** Another ask of the list, or a wider scope, with the keyboard on it. */
export const showAsk = (id: string | null, scope: Scope = state.scope) => { set({ scope, openAsk: id }); if (isTwo) toAsk(); };
/** The other projects where something waits. */
export const waitingAway = (s: S): [number, number][] => projectsOf(s).map((_, at): [number, number] => [at, s.asks.filter((one) => one.project === at).length + backIn(s, at).length]).filter(([at, n]) => at !== s.project && n > 0);
export const goAsks = (project: number) => { set({ project }); showAsks(); };
/** Chats that are back after a stop and wait for a word: counted wherever asks are. */
export const backIn = (s: S, project: number): Chat[] => Object.values(s.chats).filter((one) => one.project === project && isBack(one));
/** How many wait in each workspace, the one in front first. */
export function waitingIn(s: S): [string, number][] {
  const by = new Map<string, number>();
  for (const ws of [...asksOf(s, "project").map((one) => s.chats[one.chat]?.ws), ...backIn(s, s.project).map((one) => one.ws)]) if (ws) by.set(ws, (by.get(ws) ?? 0) + 1);
  return [...by].sort(([a, n], [b, m]) => Number(b === wsOf(s)) - Number(a === wsOf(s)) || m - n);
}
export function clearFinished() {
  set({ cleared: true });
  say("Finished chats cleared from the list", { cleared: false });
}
/** A tab dropped on a pane opens beside it, and is no tab any more. With no room the pane says so and the tab stays. */
export function dropTab(id: string) {
  const to = state.drop;
  const tab = state.tabs.find((one) => one.id === id);
  set({ drop: null });
  if (!to || tab?.tree.kind !== "chat") return;
  const refused = splitRefused(state, to.pane, to.dir);
  if (!refused) set({ tabs: state.tabs.filter((one) => one.id !== id) });
  split(to.pane, to.dir, tab.tree.id);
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

/** A column that lies over the work folds when a page to be read opens: nothing is read through it. */
export const foldOver = () => { const over = [...document.querySelectorAll<HTMLElement>(".w-side[data-over]")].map((one) => one.dataset.side!); if (over.length) set((now) => ({ shut: { ...now.shut, ...Object.fromEntries(over.map((one) => [one, true])) } })); };
