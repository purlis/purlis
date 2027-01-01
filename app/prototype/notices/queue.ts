// PROTOTYPE (#10907), throwaway: never merged. What waits for the person, in memory: the order, the
// work under way, what is half written, how each ended, and when the one signal moves. All of it is
// here and not in a card, so every place that shows an ask shows the same.
import { asksAre, viewTurned } from "../one/turned";
import { newIn } from "./differs";
import { STILL } from "../one/times";
import { faceOf, onOneLine, riskOf, withheldOf } from "./face";
import { harmOf } from "./face";
import { keyOf } from "./sight";
import { useSyncExternalStore } from "react";
import { backIn, foldOver, get, listen as onWindow, say as tellFoot, panesOf, set as setWindow, tabOf, wsOf, frontOf, type S, type Scope, heldBack } from "../whole/store";
import type { Ask as InD } from "../whole/data";
import { CARDS, CI_MOVED, min, SENDING, type Ask } from "./cards";
import { here, hold, STEP } from "./place";
import { PROJECTS } from "../world";
import { switches } from "./switches";
import { put as putSettings } from "../settings/state";
import { CASES } from "../whole/cases";
export { CARDS, CI_MOVED, type Ask, type FileChange } from "./cards";

export const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
let made = 0;
export function make(card: string, chat: string | null, project = 0, since = Date.now()): Ask {
  const { ask } = CARDS[card];
  made += 1;
  return { ...ask, id: `${card}-${made}`, chat, project, since, until: ask.until && Date.now() + ask.until };
}

// ---- The queue ---------------------------------------------------------------------------------
/** A press under way. It belongs to the ask, so it outlives the place it was made in. */
export type Work = { act: string; working: string; since: number; steps?: [number, string][]; stop?: () => void; /** It ends the ask. */ ends?: boolean };
/** How one ended: answered, its time ran out, or it was taken back by something else. Each leaves a
 *  word where it stood. */
export type Ended = { ask: Ask; says: string; how: "answered" | "over" | "gone"; at: number; /** A rule that lasts, until it is undone. */ lasts?: boolean; /** So many others the rule answered with it. */ also?: number; /** What was being written when something else was chosen. */ draft?: string; /** What it led to. */ result?: { says: string; wrong: boolean } };
/** A no to a chat, which may want to know why. */
export const refused = (one: Ended) => one.how === "answered" && one.ask.chat !== null && !["stopped", "settings"].includes(one.ask.kind) && one.ask.no?.done === one.says;
/** What is known after a Stop: the forge is read before the same act is offered again. */
export type Stopped = { says: string; state: "reading" | "known" | "unknown" };
export type Q = {
  asks: Ask[]; scope: Scope;
  /** Rows the person opened, and cards they folded. */
  turned: Record<string, boolean>;
  works: Record<string, Work>;
  troubles: Record<string, string>;
  stops: Record<string, Stopped>;
  /** Lines that are new since the person read them, and whether they still have to be in view. */
  fresh: Record<string, { path: string; lines: string[]; waits: boolean }>;
  ended: Ended[];
  /** What ran out, for the Log: neither a dismissal nor a new ask of its chat takes it away. */
  ranOut: Ended[];
  /** The busy mark of a press that is over: it stays a second once it was shown. */
  signs: Record<string, { act: string; until: number }>;
  /** What is half written, by ask, and whose field is open. Closing the field keeps the words. */
  drafts: Record<string, string>; writing: Record<string, boolean>; /** The ask "Open chat" was pressed in: the line over that chat's pane names it. */ askedFrom: { chat: string; ask: string } | null;
  /** When each push or brief was opened, and at which lines; and which files have been in view. */
  opened: Record<string, { at: string; lines: number }>;
  seen: Record<string, string[]>;
  /** What the forge has: `lines` moves with the changed lines; `moved` is told at the next read. */
  forge: { lines: number; moved: "same" | "other" | null };
  /** What fills the main area: an ask's changes. */
  shows: { ask: string; from: "asks" | "pane" } | null;
  /** The panes' asks that stand in sight in the Asks view, so no line says them again. */
  inSight: string[];
  /** What came to the list while somebody was in it, and is not in sight. */
  came: string[];
  /** What is new in an ask since a person had it open: it says so until it is answered (59.1). */ changed: Record<string, string[]>;
  hops: number; folded: string[]; presses: number; settings: false | "page" | "row"; said: string;
};
const NONE = { changed: {} as Record<string, string[]>, works: {}, troubles: {}, stops: {}, signs: {}, fresh: {}, ended: [], ranOut: [], drafts: {}, writing: {}, askedFrom: null, opened: {}, seen: {}, turned: {}, shows: null, folded: [], forge: { lines: 1, moved: null } };
let state: Q = { ...NONE, asks: [], scope: "project", inSight: [], came: [], hops: 0, presses: 0, settings: false, said: "" };
const heard = new Set<() => void>();
export const q = () => state;
/** D's own parts (the rail, the workspaces, "Stop everything under it") read their asks from the
 *  window's state, so it holds the same ones. */
let mirrored: InD[] = [];
/** ONE STATE OF A CHAT (199): what it is, read from the chat. Its program is gone: it is at rest, whatever became of its ask.
 *  Chats are stopped: so is this one. Only a chat whose program runs goes on after an answer. */
const PLANT = new URLSearchParams(location.search).get("plant") === "goeson";
function agreed(ids: readonly (string | null)[]) {
  const { chats = {}, stopped = null, rest = {} } = get() ?? {};
  const now = { ...chats };
  for (const id of new Set(ids)) {
    const chat = id === null ? undefined : now[id];
    if (!chat) continue;
    // Stopped, its question may still be answered: it stays stopped until somebody does.
    if (chat.doing === "Stopped by you" && chat.state === "idle" && state.asks.some((one) => one.chat === id)) continue;
    if (state.asks.some((one) => one.chat === id)) now[chat.id] = { ...chat, state: "needs", doing: rest[chat.id] ? CASES[rest[chat.id]].head : "Needs you" };
    else if (chat.state === "needs") now[chat.id] = { ...chat, ...(rest[chat.id] && !PLANT ? { state: CASES[rest[chat.id]].state, doing: CASES[rest[chat.id]].head } : stopped !== null && heldBack(get(), chat) ? { state: "idle", doing: "Stopped by you" } : { state: "working", doing: "Thinking" }) };
  }
  return now;
}
/** The chats over it that can't go on until it is answered. */
export function holds(ask: Ask) {
  const { chats = {} } = get() ?? {};
  let n = 0;
  for (let at = chats[ask.chat ?? ""]?.from; at !== undefined && chats[at]; at = chats[at].from) n += Number(chats[at].state === "waiting");
  return n;
}
/** How long it has waited, from two minutes on. */
export const waited = (since: number) => { const m = Math.floor((Date.now() - since) / min); return m < 2 ? "" : m < 60 ? `${m} min` : `${Math.floor(m / 60)} h`; };
/** ONE DOOR: every part that reads an ask gets one it can read. What can't be read comes in as a row that says so, with a No (attack 43). */
function sound(ask: Ask): Ask {
  try { titleOf(ask); riskOf(ask); harmOf(ask); withheldOf(ask); onOneLine(ask).replaceAll("`", ""); return ask; }
  catch { return { id: ask.id, kind: "question", project: ask.project ?? get().project, chat: ask.chat ?? null, since: ask.since ?? Date.now(), short: "An ask that can't be shown", q: "An ask that can't be shown", lost: true, no: ask.no } as Ask; }
}
/** The words an ask had when a person first had it open. */
const met = new Map<string, Ask>(), SILENT = new URLSearchParams(location.search).get("plant") === "silent";
export const metWith = (ask: Ask) => { if (!met.has(ask.id)) met.set(ask.id, state.asks.find((one) => one.id === ask.id) ?? ask); };
/** Every way an ask can change comes through `put`, so none of them is silent. What was read before counts as not read. */
function changedIn(given: Partial<Q>, was: readonly Ask[]) {
  const had = new Set(was);
  for (const one of given.asks!) {
    const old = had.has(one) ? undefined : met.get(one.id);
    if (!old || SILENT) continue;
    const fresh = newIn(old, one), before = (given.changed ?? state.changed)[one.id];
    if (fresh.join("\n") === (before ?? []).join("\n")) continue;
    given.changed = { ...(given.changed ?? state.changed) };
    if (fresh.length === 0) { delete given.changed[one.id]; continue; }
    given.changed[one.id] = fresh;
    const opened = { ...(given.opened ?? state.opened) }, seen = { ...(given.seen ?? state.seen) };
    delete opened[one.id]; delete seen[one.id];
    given.opened = opened; given.seen = seen;
    given.said = `${one.short.replaceAll("`", "")}. Changed since you opened it: ${fresh[0]}`;
  }
}
export function put(next: Partial<Q> | ((s: Q) => Partial<Q>)) {
  const was = state.asks;
  const given = typeof next === "function" ? next(state) : next;
  // The same words twice are said twice: a screen reader hears only what changed.
  if (given.said && given.said === state.said) given.said += "\u00a0";
  if (given.asks && given.asks !== was) { const had = new Set(was); given.asks = given.asks.map((one) => (had.has(one) ? one : sound(one))); changedIn(given, was); }
  if (given.scope !== undefined && given.scope !== state.scope) viewTurned();
  state = { ...state, ...given };
  if (state.asks !== was) {
    asksAre(state.asks.map((one) => one.id));
    mirrored = state.asks.filter((one) => !resting(one)).map((one) => ({ id: one.id, project: one.project, chat: one.chat ?? "", kind: "permission", asks: one.short, age: "now" }));
    setWindow({ asks: mirrored, chats: agreed([...was, ...state.asks].map((one) => one.chat)) });
  }
  heard.forEach((one) => one());
}
let rests = "";
/** A chat was stopped, or goes on: what it asked for a right is over, and its question is counted no more, or again. */
function afterStops() {
  if (!get()?.chats) return;
  const over = PLANT_ASKS ? [] : state.asks.filter(halted);
  if (over.length) withdraw(over.map((one) => one.id), "stopped");
  const key = state.asks.filter((one) => resting(one)).map((one) => one.id).join(" ");
  if (key === rests) return;
  rests = key;
  put((was) => ({ asks: [...was.asks] }));
}
const PLANT_ASKS = new URLSearchParams(location.search).get("plant") === "stillasks";
let stood = "";
onWindow(() => {
  const now = get().asks, all = get(), view = all.ws && all.chats && all.right && all.shut ? `${all.project} ${wsOf(all)} ${frontOf(all)} ${all.right.top} ${all.right.low} ${all.shut.right}` : "";
  if (view !== stood) { stood = view; viewTurned(); }
  if (now !== mirrored) fromWindow(now);
  afterStops();
});
function fromWindow(now: InD[]) {
  mirrored = now;
  const left = new Set(now.map((one) => one.id));
  const lost = state.asks.filter((one) => !left.has(one.id) && !resting(one));
  if (lost.length) withdraw(lost.map((one) => one.id), (one) => (get().chats[one.chat ?? ""]?.doing === "Stopped by you" ? "stopped" : "ended"));
  // An Undo of the window brings them back to the same place.
  const back = state.ended.filter((one) => one.how === "gone" && left.has(one.ask.id) && !state.asks.some((two) => two.id === one.ask.id));
  if (back.length) put((was) => ({ asks: [...was.asks, ...back.map((one) => one.ask)], ended: was.ended.filter((one) => !back.includes(one)) }));
}
const GONE = { elsewhere: "Answered elsewhere", ended: "Its chat ended", stopped: "Its chat was stopped", closed: "Its workspace was closed" };
/** Taken back by something else than an answer here: it keeps its room, and the room says why. */
export function withdraw(which: readonly string[], how: keyof typeof GONE | ((ask: Ask) => keyof typeof GONE)) {
  const gone = state.asks.filter((one) => which.includes(one.id));
  if (gone.length === 0) return;
  // Stopped while its yes was on its way: whether it went is said, as after a Stop.
  const went = (ask: Ask) => { const work = state.works[ask.id]; return work?.act !== "yes" || !ask.yes?.steps ? "" : (performance.now() - work.since) / 1000 >= SENDING[2][0] ? `. Its ${ask.kind} was sent before that` : `. Its ${ask.kind} was not sent`; };
  const over = gone.map((ask): Ended => ({ ask, says: `${GONE[typeof how === "string" ? how : how(ask)]}${went(ask)}`, how: "gone", at: Date.now() }));
  put((was) => ({
    asks: was.asks.filter((one) => !which.includes(one.id)), shows: was.shows && which.includes(was.shows.ask) ? null : was.shows,
    ended: [...was.ended, ...over].slice(-40), said: gone.length === 1 ? `${gone[0].short}: ${over[0].says}` : `${gone.length} asks are over: ${over[0].says}`,
  }));
  if (how === "elsewhere") for (const one of gone) marked(one.chat);
}
export const clear = () => put({ ...NONE, asks: [] });
export const listen = (one: () => void) => (heard.add(one), () => void heard.delete(one));
export const useQ = () => useSyncExternalStore(listen, q);

/** Under five minutes: it stands on top, whatever scope is open. */
export const urgent = (ask: Ask, now = Date.now()) => ask.until !== undefined && ask.until - now < 5 * min;
/** It carries a heavy word, or loosens rules: before what does not, and after what runs out within five minutes (143). */
export const grave = (ask: Ask) => ask.heavy !== undefined || ask.kind === "policy" || ask.kind === "loosen" || harmOf(ask) !== undefined;
/** What is grave, then what runs out first, then what holds the most, then the longest wait. */
const WEIGHT: Record<string, number> = { runner: 0, save: 0, stopped: 1 };
/** Another chat's ask here is called the same: then the chat's name comes first. */
const titleOf = (ask: Ask) => { const face = faceOf(ask); return `${face.code && face.what ? face.title : face.line}`; };
export const twin = (ask: Ask) => { const own = titleOf(ask); return ask.chat !== null && state.asks.some((one) => one.id !== ask.id && one.project === ask.project && one.chat !== ask.chat && titleOf(one) === own); };
export const inOrder = (asks: readonly Ask[]) => [...asks].sort((a, b) => Number(resting(a)) - Number(resting(b)) || Number(urgent(b)) - Number(urgent(a)) || (urgent(a) ? 0 : Number(grave(b)) - Number(grave(a))) || (a.until ?? Infinity) - (b.until ?? Infinity) || (WEIGHT[a.kind] ?? 2) - (WEIGHT[b.kind] ?? 2) || holds(b) - holds(a) || a.since - b.since);
/** What a chat's terminal asks: its own oldest question, as a terminal asks one after another; else the first that waits. The ONE source for the terminal, and for the line over its pane (59.5). */
export const askedIn = (id: string): Ask | undefined => { const mine = state.asks.filter((one) => one.chat === id && one.kind !== "stopped"); return mine.filter((one) => one.inTerminal).sort((a, b) => a.since - b.since)[0] ?? mine[0]; };
/** How long a wider yes holds: said in the menu, in the second question and after it (59.6). "For this chat" says it itself. */
export const holdsFor = (says: string) => (/this chat/i.test(says) ? "" : /task/i.test(says) ? "until the task ends" : "until you take it back in Settings");
/** The heading an ask stands under when many wait: the order, said. */
export const groupOf = (ask: Ask) => resting(ask) ? "Stopped" : urgent(ask) ? "Runs out soon" : grave(ask) ? "Cannot be undone" : ask.until !== undefined ? "Runs out" : (WEIGHT[ask.kind] ?? 2) < 2 ? "Not working" : holds(ask) > 0 ? "Holds a chat" : "The rest";
export const belongs = (ask: Ask, s: S, scope: Scope) => {
  if (ask.project !== s.project) return false;
  if (scope === "project") return true;
  const tab = tabOf(s);
  return ask.chat !== null && (scope === "chat" ? tab !== undefined && panesOf(tab.tree).includes(ask.chat) : s.chats[ask.chat]?.ws === wsOf(s));
};
/** Its chat was stopped and asks a question: nothing waits on it, so nothing counts it. It can still be read and answered, which starts the chat (70.4). */
export const resting = (ask: Ask, s: S | undefined = get()): boolean => { const chat = ask.kind === "question" && ask.chat !== null ? s?.chats?.[ask.chat] : undefined; return chat?.state === "idle" && chat.doing === "Stopped by you"; };
/** What asks for a right ends with its chat: nothing is left to give it to. */
const KEEPS = ["question", "stopped", "save", "runner"];
const halted = (ask: Ask): boolean => { const chat = ask.chat === null ? undefined : get().chats?.[ask.chat]; return !KEEPS.includes(ask.kind) && chat?.state === "idle" && chat.doing === "Stopped by you"; };
/** What a scope shows: its own, and above them whatever in the project is about to run out. That one names its workspace and is not counted here (70.2). */
const PLANT_ELSEWHERE = new URLSearchParams(location.search).get("plant") === "elsewhere";
export const inScope = (asks: readonly Ask[], s: S, scope: Scope): Ask[] => inOrder(asks.filter((one) => belongs(one, s, scope) || (one.project === s.project && !resting(one, s) && (urgent(one) || (PLANT_ELSEWHERE && grave(one))))));
/** How many asks BELONG to a scope: its number in the switch, also while another one is chosen. The chip of a workspace says the same one. */
const PLANT_CHOSEN = new URLSearchParams(location.search).get("plant") === "chosen";
export const shownIn = (asks: readonly Ask[], s: S, scope: Scope) => (PLANT_ELSEWHERE ? inScope(asks, s, scope) : asks.filter((one) => belongs(one, s, PLANT_CHOSEN ? state.scope : scope) && !resting(one, s))).length
  + backIn(s, s.project).filter((one) => scope === "project" || (scope === "workspace" ? one.ws === wsOf(s) : tabOf(s) !== undefined && panesOf(tabOf(s)!.tree).includes(one.id))).length;
/** What runs out soon in the other projects: the hand counts it, wherever the person is (attack 26). */
/** ONE COUNT: what needs the person, for the hand, Asks and its heading. */
export const needsYou = (asks: readonly Ask[], s: S, project = s.project) => asks.filter((one) => one.project === project && !resting(one, s)).length + soonAway(asks, s).length + backIn(s, project).length;
export const soonAway = (asks: readonly Ask[], s: S): Ask[] => asks.filter((one) => one.project !== s.project && urgent(one)).sort((a, b) => a.until! - b.until!);
/** The narrowest view that holds all the hand counted here: a press on the hand opens it (189). */
export const narrowest = (): Scope => (["chat", "workspace"] as const).find((one) => state.asks.some((ask) => belongs(ask, get(), one)) && shownIn(state.asks, get(), one) === shownIn(state.asks, get(), "project")) ?? "project";

const MANY = [
  "stopped", "permission", "ci2", "question", "save", "same", "merge", "reach", "dispatch", "risky", "login", "ci6", "permission", "question", "run",
  "permission", "stopped", "small", "permission", "question", "permission", "permission", "question", "policy", "permission", "question", "permission", "permission", "question", "permission",
];
/** 0, 1, 5 or 30 waiting, always the same ones. */
export function fill(n: number) {
  const s = get();
  const tab = tabOf(s);
  const seen = tab ? panesOf(tab.tree) : [];
  const mine = Object.values(s.chats).filter((one) => one.project === 0 && !seen.includes(one.id));
  const ids = [...mine.filter((one) => one.state === "needs"), ...mine.filter((one) => one.state !== "needs")].map((one) => one.id);
  const asks = (n === 1 ? ["question"] : MANY.slice(0, n)).map((card, at) => {
    const one = make(card, card === "save" || card === "policy" ? null : ids[at % ids.length], 0, Date.now() - (at * 9 + 2) * min);
    // In a long list nothing runs out while you look round.
    return one.until ? { ...one, until: Date.now() + (18 + at) * min } : one;
  });
  // Another project always has two, so an empty hand can say so.
  const far = Object.values(s.chats).filter((one) => one.project === 1).slice(0, 2).map((one) => make("question", one.id, 1));
  put({ ...NONE, asks: [...asks, ...far] });
  put({ scope: narrowest() });
}

// ---- A press -----------------------------------------------------------------------------------
const without = <T,>(all: Record<string, T>, id: string) => Object.fromEntries(Object.entries(all).filter(([key]) => key !== id));

/** When the mark of a work was drawn: its second starts then, also where a frame came late. */
export const drawnAt: Record<string, number> = {};
/** Chats are stopped: a yes would say that something goes on, and nothing does. */
export const isHeld = (ask: Ask) => ask.chat !== null && heldBack(get(), get().chats[ask.chat]);
/** One press of one ask. `job` resolves with why it was refused, or nothing. */
export async function act(ask: Ask, name: string, working: string, done: string | null, job: () => Promise<string | void>, more: Pick<Work, "steps" | "stop"> = {}) {
  const at = here();
  if (state.works[ask.id] || !state.asks.some((one) => one.id === ask.id)) return;
  if (isHeld(ask) && (/^(yes|more|send)$/.test(name) || ask.choices?.includes(name))) return;
  const since = performance.now();
  delete drawnAt[ask.id];
  put((was) => ({ presses: was.presses + 1, works: { ...was.works, [ask.id]: { act: name, working, since, ends: done !== null, ...more } }, troubles: without(was.troubles, ask.id), stops: without(was.stops, ask.id) }));
  let why: string | void;
  try { why = await job(); } catch (error) { why = String(error); }
  // A mark that came ends its second by itself; what came back is said now.
  const from = drawnAt[ask.id] ?? since + Number(switches.after);
  if (performance.now() > from && performance.now() < from + 1000) put((was) => ({ signs: { ...was.signs, [ask.id]: { act: name, until: from + 1000 } } }));
  // Under a press that was refused or stopped stands the same act again: it takes no second press.
  if (state.stops[ask.id]) { hold(at, "Not counted. Move the pointer away, then press", STEP); return put((was) => ({ works: without(was.works, ask.id) })); }
  if (why) {
    const says = why;
    hold(at, "Not counted. Move the pointer away, then press", STEP);
    return put((was) => ({ works: without(was.works, ask.id), troubles: { ...was.troubles, [ask.id]: says }, said: `${ask.short}: ${says.replaceAll("`", "")}` }));
  }
  put((was) => ({ works: without(was.works, ask.id) }));
  if (done === null) hold(at, "Not counted. Move the pointer away, then press", STEP); else finish(ask.id, done, "answered", at);
}
/** Its yes: read again, then sent. A Stop reads what the forge has now, and only then is the same
 *  act offered again. */
export function yes(ask: Ask) {
  // Held here too, so that no way in, by pointer, key or menu, can give it (179).
  if (withheldOf(ask)) return Promise.resolve();
  const { ms, steps, working } = ask.yes!, done = ask.late ? `${ask.yes!.done}. The chat was told to try again` : ask.yes!.done;
  let stop = () => undefined as void;
  let stopped = false;
  const halt = new Promise<void>((end) => { stop = () => { if (stopped) return; stopped = true; hold(here(), "Not counted. Move the pointer away, then press", STEP); end(); }; });
  return act(ask, "yes", working, done, async () => {
    await Promise.race([wait(ms), halt]);
    if (stopped) return afterStop(ask);
    const moved = readAgain(ask);
    if (moved) return moved;
    // A profile's command, approved: it stands with the others that purlis may start.
    if (/^Approve /.test(ask.short)) putSettings((was) => ({ allowed: [{ id: ask.id, kind: "command" as const, name: ask.short.replace("Approve ", ""), what: ask.command ?? "" }, ...was.allowed.filter((one) => one.name !== ask.short.replace("Approve ", ""))] }));
    if (!ask.refuses) return undefined;
    put((was) => ({ asks: was.asks.map((one) => (one.id === ask.id ? { ...one, refuses: undefined } : one)) }));
    return ask.refuses;
  }, { steps, stop: steps && stop });
}
/** The branch a push goes to. */
export const branchOf = (ask: Ask) => ask.q.split("`").at(-2) ?? "";
const HAD = "7c2e91a";
async function afterStop(ask: Ask) {
  const s = (performance.now() - state.works[ask.id].since) / 1000;
  const to = branchOf(ask);
  const say = (one: Stopped) => put((was) => ({ stops: { ...was.stops, [ask.id]: one }, said: one.says.replaceAll("`", "") }));
  say({ says: `Stopped. Reading what \`${to}\` has now…`, state: "reading" });
  put((was) => ({ works: { ...was.works, [ask.id]: { act: "stop", working: "Stopping", since: performance.now() } } }));
  await wait(1200);
  if (switches.halt === "lost") return say({ says: `Stopped, but GitHub does not answer. Push may have been sent, so it stays off.`, state: "unknown" });
  if (s >= SENDING[2][0]) { finish(ask.id, `Sent before the Stop: \`${to}\` has your push now`); return undefined; }
  return say({ says: `Stopped. Nothing was sent: \`${to}\` still has \`${HAD}\`.`, state: "known" });
}
/** After a Stop with no answer: asked once more, this time it answers. */
export const askForge = (ask: Ask) => {
  const to = branchOf(ask);
  put((was) => ({ stops: { ...was.stops, [ask.id]: { says: `Reading what \`${to}\` has now…`, state: "reading" } } }));
  void wait(1200).then(() => { hold(); put((was) => (was.stops[ask.id] ? { stops: { ...was.stops, [ask.id]: { says: `Nothing was sent: \`${to}\` still has \`${HAD}\`.`, state: "known" } } } : {})); });
};
/** Whether its yes is off until the forge was read. */
export const unsure = (id: string) => { const one = state.stops[id]; return one !== undefined && one.state !== "known"; };
export const no = (ask: Ask) => act(ask, "no", ask.no!.says, ask.no!.done, () => wait(60)).then(() => {
  // Dismissed, the chat stays stopped, and that can be taken back.
  if (ask.kind !== "stopped" || !state.ended.some((one) => one.ask.id === ask.id && one.how === "answered")) return;
  put((was) => ({ ended: was.ended.map((one) => (one.ask.id === ask.id ? { ...one, lasts: true } : one)) }));
  const undo = {};
  undoes.set(undo, () => takeBack(ask.id));
  tellFoot("Dismissed. The chat stays stopped", undo, undefined, ask.chat ?? undefined);
});

/** What the forge says as a press reads it again: nothing when all is as it was shown. */
export function readAgain(ask: Ask): string | undefined {
  const { moved, lines } = state.forge;
  if (moved !== null && ask.commit !== undefined) {
    const now = ask.commit === "9d21f0a" ? "c07b3e5" : "9d21f0a", had = ask.commit;
    put((was) => ({ forge: { lines, moved: null }, asks: was.asks.map((one) => (one.id === ask.id ? JSON.parse(JSON.stringify(one).replaceAll(had, now)) as Ask : one)) }));
    return `It moved: it is at \`${now}\` now, not \`${had}\`. Nothing was sent.`;
  }
  if (moved === null || ask.kind !== "push") return undefined;
  if (moved === "same") {
    put({ forge: { lines, moved: null } });
    return "main moved. The changed lines are the same as you opened. Nothing was pushed yet.";
  }
  put((was) => ({
    forge: { lines: lines + 1, moved: null }, opened: without(was.opened, ask.id),
    // Read before, and not as it is now.
    seen: { ...was.seen, [ask.id]: (was.seen[ask.id] ?? []).filter((one) => !one.startsWith(`${CI_MOVED.path}\n`)) },
    fresh: { ...was.fresh, [ask.id]: { path: CI_MOVED.path, waits: true, lines: CI_MOVED.lines.filter((one) => !ask.files?.find((file) => file.path === CI_MOVED.path)?.lines.includes(one)) } },
    asks: was.asks.map((one) => (one.id === ask.id ? { ...one, files: one.files?.map((file) => (file.path === CI_MOVED.path ? CI_MOVED : file)) } : one)),
  }));
  return "The branch moved, and `ci.yml` has other lines now. Nothing was pushed. Read it again.";
}
/** Opening the changes is the first press, and reads the forge again too: what moved is said there. */
export const openView = (ask: Ask, from: "asks" | "pane") => act(ask, "view", "Reading", null, async () => {
  await wait(420);
  // Its card was closed in the meantime: then nothing opens over the terminal.
  if (from === "pane" && !document.querySelector(".n-over")) return;
  const other = state.forge.moved === "other";
  const moved = readAgain(ask);
  opened(ask.id);
  foldOver();
  put((was) => ({ shows: { ask: ask.id, from }, troubles: moved === undefined ? was.troubles : { ...was.troubles, [ask.id]: other ? "The branch moved since you were asked. `ci.yml` has other lines now: they are the ones below." : "main moved since you were asked. The changed lines are the same." } }));
});
const clock = () => new Date().toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
export const opened = (id: string) => put((was) => ({ opened: { ...was.opened, [id]: { at: clock(), lines: was.forge.lines } } }));
/** The CI files that nobody had in view yet. */
export const unseen = (ask: Ask) => (ask.files ?? []).filter((one) => !(state.seen[ask.id] ?? []).includes(keyOf(one)) || (state.fresh[ask.id]?.waits && state.fresh[ask.id].path === one.path));
/** Whether its brief's end was never in view. */
/** What a card shows in full before its yes: a long command, rules, a few lines. Other words are not read yet. */
export const readKey = (ask: Ask) => `first\n${ask.command ?? ""}\n${(ask.rules ?? []).flat().join("\n")}\n${(ask.files ?? []).flatMap((one) => one.lines).join("\n")}`;
export const readFirst = (ask: Ask) => (state.seen[ask.id] ?? []).includes(readKey(ask));
export const unread = (ask: Ask) => ask.brief !== undefined && !(state.seen[ask.id] ?? []).includes("brief");

// ---- The signal --------------------------------------------------------------------------------
let typedAt = 0;
let lastHop = 0;
let lastTimed = 0;
let owed = 0;
export const typed = () => { typedAt = Date.now(); };
const still = () => Date.now() - typedAt > STILL;
function hop() { lastHop = Date.now(); put((was) => ({ hops: was.hops + 1 })); }
/** At once for what is lost when its time runs out, also while you type; the rest wait for a
 *  pause in the typing. */
function call(ask: Ask) {
  const every = switches.again === "each";
  if (urgent(ask)) {
    if (every || Date.now() - lastTimed > min) { lastTimed = Date.now(); hop(); }
    return;
  }
  if (Date.now() - lastHop < (every ? 1000 : 5 * min)) return;
  if (still()) return hop();
  clearInterval(owed);
  owed = window.setInterval(() => {
    if (!still()) return;
    clearInterval(owed);
    if (state.asks.some((one) => one.id === ask.id)) hop();
  }, 200);
}
/** Nobody answered: it hops again when the oldest ask here has waited 5, 10, 20 and 40 minutes, then each hour. */
export const STEPS = [5, 10, 20, 40];
const stepOf = (since: number) => { const m = (Date.now() - since) / min; return m < 40 ? STEPS.filter((one) => m >= one).length : 4 + Math.floor((m - 40) / 60); };
let oldest: { id: string; step: number } | null = null;
export function remind() {
  const first = state.asks.filter((one) => one.project === get().project && !state.works[one.id]).sort((a, b) => a.since - b.since)[0];
  if (!first) { oldest = null; return; }
  const step = stepOf(first.since);
  // Another one is the oldest now: it is counted from where it stands, and does not hop for that.
  if (oldest?.id !== first.id) { oldest = { id: first.id, step }; return; }
  if (step <= oldest.step || !still()) return;
  oldest.step = step;
  hop();
}
setInterval(remind, 5000);
/** Its chat's mark says so in every list. */
export function marked(id: string | null) {
  if (id !== null && get().chats[id]) setWindow({ chats: agreed([id]) });
}
let sayAt = 0;
let recent: { says: string; left: number }[] = [];
/** Said once to a screen reader; several within a moment are one sentence. */
export function add(ask: Ask) {
  // A chat that asks again has moved on from what ran out.
  put((was) => ({ asks: [...was.asks, ask], ended: was.ended.filter((one) => one.how !== "over" || ask.chat === null || one.ask.chat !== ask.chat) }));
  marked(ask.chat);
  const away = ask.project !== get().project;
  // In another project it is a number at that icon and once aloud; the hand does not hop for it.
  if (!away || urgent(ask)) call(ask);
  const who = ask.chat === null ? undefined : get().chats[ask.chat]?.name;
  const left = ask.until === undefined ? 0 : Math.round((ask.until - Date.now()) / 1000);
  recent.push({ left, says: `${ask.short}${who ? `, asked by ${who}` : ""}${away ? ` in ${PROJECTS[ask.project]}` : ""}${left > 0 ? `. It runs out in ${left >= 120 ? `${Math.round(left / 60)} minutes` : `${left} seconds`}` : ""}` });
  clearTimeout(sayAt);
  sayAt = window.setTimeout(() => {
    const soon = recent.map((one) => one.left).filter((one) => one > 0 && one <= 300).sort((a, b) => a - b);
    put({ said: recent.length > 1 ? `${recent.length} more need you${soon.length ? `, ${soon.length === 1 ? "one" : soon.length} within ${soon[0] >= 120 ? `${Math.ceil(soon[0] / 60)} minutes` : `${soon[0]} seconds`}` : ""}` : `Needs you: ${recent[0].says}` });
    recent = [];
  }, 800);
}
/** Its end, said where it stood. */
export function finish(id: string, says: string, how: Ended["how"] = "answered", at = here()) {
  const ask = state.asks.find((one) => one.id === id);
  if (!ask) return;
  const own = ask.chat === null ? undefined : get().chats[ask.chat];
  // An answer to a chat that was stopped starts it again, and that is said where "Stopped" stood.
  if (how === "answered" && own?.doing === "Stopped by you" && get().stopped === null && !get().rest[own.id]) setWindow((was) => ({ chats: { ...was.chats, [own.id]: { ...was.chats[own.id], state: "working", doing: "Your answer started it again" } }, result: null }));
  if (how === "answered") hold(at);
  const who = ask.chat === null ? "" : `, ${get().chats[ask.chat]?.name ?? ""}`;
  put((was) => ({
    asks: was.asks.filter((one) => one.id !== id), shows: was.shows?.ask === id ? null : was.shows,
    ended: [...was.ended, { ask, says, how, at: Date.now(), draft: was.drafts[id]?.trim() && says !== `Answered: ${was.drafts[id].trim()}` ? was.drafts[id].trim() : undefined }].slice(-40), said: how === "over" ? `${ask.short}: its time ran out` : says.replaceAll("`", "") + who,
    ...(how === "over" ? { ranOut: [...was.ranOut, { ask, says, how, at: Date.now() }].slice(-40) } : {}),
    drafts: without(was.drafts, id), troubles: without(was.troubles, id), stops: without(was.stops, id), works: without(was.works, id),
  }));
  marked(ask.chat);
}
/** What was done from another place than an ask: the same receipt in the list, and the same line in Log. */
export function receipt(says: string, chat: string | null) {
  const ask: Ask = { ...make("question", chat), id: `own-${Date.now()}`, kind: "push", short: says.replaceAll("`", ""), choices: undefined };
  put((was) => ({ ended: [...was.ended, { ask, says, how: "answered" as const, at: Date.now() }].slice(-40), said: says.replaceAll("`", "") }));
}
export const drop = (id: string) => finish(id, "Answered");
/** An answer that lasts, such as "Always allow": it stands at once, with a way to take it back. */
export const lasting = (ask: Ask, says: string, others: readonly Ask[] = []) => withheldOf(ask) || riskOf(ask) || (faceOf(ask).first !== undefined && !readFirst(ask)) ? Promise.resolve() : act(ask, "more", says, others.length ? `${ran(says)}, and ${others.length} waiting` : ran(says), () => wait(90)).then(() => {
  // Its words named them: the same request, which the rule answers too.
  for (const one of others) finish(one.id, `Allowed by the rule: ${says}`);
  put((was) => ({ ended: was.ended.map((one) => (one.ask.id === ask.id ? { ...one, lasts: true, also: others.length } : one)) }));
  // For a task and what it starts: kept in the one list of what was allowed, where it is revoked (141).
  const rule = ask.short.replace(/`/g, ""), whose = get().chats[ask.chat ?? ""]?.name ?? "This project";
  if (/^Allow for (this task|you)|everyone|in this project/i.test(says)) putSettings((was) => ({ allowed: [/task/.test(says) ? { id: ask.id, kind: "task" as const, name: whose, what: rule } : /^Allow for you/.test(says) ? { id: ask.id, kind: "you" as const, name: rule, what: `Every chat of yours in ${PROJECTS[ask.project]}` } : { id: ask.id, kind: "project" as const, name: rule, what: `Every chat in ${PROJECTS[ask.project]}` }, ...was.allowed] }));
  const undo = {};
  undoes.set(undo, () => takeBack(ask.id));
  tellFoot([ran(says), holdsFor(says)].filter(Boolean).join(", "), undo, undefined, ask.chat ?? undefined);
});
/** What was chosen, once it is done. */
const ran = (says: string) => says.replace(/^Allow\b/, "Allowed");
/** What the Undo of a pane's foot does, by what the window keeps for it. */
export const undoes = new WeakMap<object, () => void>();
export function takeBack(id: string) {
  const gone = state.ended.find((one) => one.ask.id === id)?.ask;
  if (gone?.kind === "stopped") {
    const back = get().rest[gone.chat ?? ""] !== undefined && !state.asks.some((one) => one.chat === gone.chat && one.kind === "stopped");
    put((was) => ({ asks: back ? [...was.asks, gone] : was.asks, ended: back ? was.ended.filter((one) => one.ask.id !== id) : was.ended.map((one) => (one.ask.id === id ? { ...one, lasts: false } : one)), said: back ? `It asks again: ${gone.short}` : "It is back already" }));
    return tellFoot(back ? "It asks again" : "It is back already");
  }
  putSettings((was) => ({ allowed: was.allowed.filter((one) => one.id !== id) }));
  // What was allowed has run, and no Undo takes that back.
  const ran = 1 + (state.ended.find((one) => one.ask.id === id)?.also ?? 0);
  const says = `${ran === 1 ? "This one has" : `These ${ran} have`} run already. Next time it asks again`;
  put((was) => ({ ended: was.ended.map((one) => (one.ask.id === id ? { ...one, lasts: false, says } : one)), said: says }));
  tellFoot(says, undefined, undefined, state.ended.find((one) => one.ask.id === id)?.ask.chat ?? undefined);
}
export const dismiss = (id: string) => put((was) => ({ ended: was.ended.filter((one) => one.ask.id !== id) }));

/** The app keeps the answer of these and tells the chat to try again. A held connection is the only thing that closes. */
const LATER = ["permission", "run", "secret"];
/** Nobody answered in time. An ask at work is being answered, so its time no longer runs. */
let soon = "";
setInterval(() => {
  const now = Date.now();
  for (const one of state.asks) if (one.until !== undefined && one.until <= now && !state.works[one.id]) {
    if (LATER.includes(one.kind)) put((was) => ({ asks: was.asks.map((two) => (two.id === one.id ? { ...two, until: undefined, late: true } : two)), said: `${one.short}: timed out. You can still answer` }));
    else finish(one.id, "Ran out. The chat was told no", "over");
  }
  // One that comes under five minutes goes to the top.
  const near = state.asks.filter((one) => urgent(one, now)).map((one) => one.id).join();
  if (near !== soon) { soon = near; put({}); }
}, 250);
