// PROTOTYPE (#10909, #11069), throwaway: never merged. Chats asked for from one workspace that work in another, to be tried.
import { openAsks } from "../notices/Hand";
import { add, make, put, q } from "../notices/queue";
import { stopAsks } from "../whole/dialogs";
import type { Chat } from "../whole/data";
import { get, goWs, listen, openChat, panesOf, set, showEnd } from "../whole/store";

const A = "checkout-flow", B = "search-rewrite", C = "infra";
const mine = (id: string) => /^0:9\d{3}$/.test(id);
const NAMES = ["Rank results by what was bought", "Say how many were found", "Keep the filter in the address", "Read the old index once more", "Warn when a shard is late", "Show the last ten searches", "Cut the slow query in two", "Name the new column", "Test with a year of orders", "Drop the unused sort"];

type Of = { ws: string; from: string; name?: string; state?: Chat["state"] };
/** Adds them after the chat that asked, in place of an earlier scene's. */
function place(all: Of[], more: Partial<Record<string, Chat>> = {}): string[] {
  put((was) => ({ asks: was.asks.filter((one) => one.chat === null || !mine(one.chat)), ended: was.ended.filter((one) => one.ask.chat === null || !mine(one.ask.chat)) }));
  const ids = all.map((_, at) => `0:${9001 + at}`);
  set((s) => {
    const chats = Object.fromEntries(Object.entries(s.chats).filter(([id]) => !mine(id)));
    const made = all.map((one, at): Chat => {
      const state = one.state ?? (at % 4 === 3 ? "waiting" : "working");
      return { id: ids[at], project: 0, name: one.name ?? `${NAMES[at % NAMES.length]}${at >= NAMES.length ? ", again" : ""}`, who: ["builder", "reviewer", "analyst"][at % 3], ws: one.ws, from: one.from, state, news: false, doing: state === "working" ? "Searching the repo" : state === "needs" ? "Needs you" : "Waiting on a chat", context: 18 + (at * 7) % 40, held: [] };
    });
    return {
      project: 0, chats: { ...chats, ...more as Record<string, Chat>, ...Object.fromEntries(made.map((one) => [one.id, one])) }, order: [...ids, ...s.order.filter((id) => !mine(id))],
      tabs: s.tabs.filter((one) => !panesOf(one.tree).some(mine)), unfold: [...ids, ...all.map((one) => one.from), root()],
    };
  });
  return ids;
}
const rootNow = () => Object.values(get().chats).find((one) => one.project === 0 && one.ws === A && one.from === undefined && /basket survive/.test(one.name))?.id;
const root = () => rootNow()!;
const seenFrom = (ws: string) => { goWs(ws); showEnd("left", "chats"); if (ws === A) openChat(root()); };

/** One of them is there from the start (136). */
export const oneElsewhere = () => { if (rootNow()) place([{ ws: B, from: root() }]); };
const LIVE = ["working", "needs", "stuck", "waiting"];
let last: Record<string, Chat> = {};
listen(() => {
  const s = get(), was = last;
  if (s.chats === was) return;
  last = s.chats;
  for (const chat of Object.values(s.chats)) {
    const from = chat.from === undefined ? undefined : s.chats[chat.from];
    if (!from || from.ws === chat.ws || !LIVE.includes(was[chat.id]?.state ?? "") || LIVE.includes(chat.state) || !chat.news) continue;
    const waits = from.state === "waiting" && !Object.values(s.chats).some((one) => one.from === from.id && LIVE.includes(one.state));
    setTimeout(() => set((now) => ({
      past: [{ says: chat.name, second: `Finished in ${chat.ws}, for ${from.name}`, at: Date.now(), chat: chat.id, project: chat.project }, ...now.past],
      ...(from.state === "waiting" ? { chats: { ...now.chats, [from.id]: { ...now.chats[from.id], ...(waits ? { state: "working" as const } : {}), doing: `Reads what ${chat.name} brought` } } } : {}),
    })));
  }
});
/** In the order one meets them. */
export const SCENES_ELSEWHERE: [string, () => void][] = [
  ["1. Under the chat that asked", () => { place([{ ws: B, from: root() }]); seenFrom(A); }],
  ["2. In its own workspace", () => { place([{ ws: B, from: root() }]); seenFrom(B); }],
  ["3. What a press on it does (A or B, in the bar)", () => { const [id] = place([{ ws: B, from: root() }]); seenFrom(A); setTimeout(() => openChat(id), 700); }],
  ["4. Its ask", () => { const [id] = place([{ ws: B, from: root(), state: "needs" }]); add(make("question", id)); seenFrom(A); openChat(id); setTimeout(() => openAsks("chat", id), 300); }],
  ["5. Five at once, in five workspaces", () => { place([B, "mobile-onboarding", "docs-site", C, "design-refresh"].map((ws) => ({ ws, from: root() }))); seenFrom(A); }],
  ["6. When it ends", () => { const [id] = place([{ ws: B, from: root() }]); seenFrom(A); showEnd("right", "updates"); setTimeout(() => set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], state: "idle", news: true, doing: "Finished" } } })), 1200); }],
];
export const MORE_ELSEWHERE: [string, () => void][] = [
  ["Twenty in one, seen from there", () => { const ids = place(Array.from({ length: 20 }, (_, at) => ({ ws: B, from: root(), state: at === 12 ? "needs" as const : undefined }))); add(make("question", ids[12])); seenFrom(B); }],
  ["There, and back again", () => { place([{ ws: B, from: root() }, { ws: A, from: "0:9001", name: "Check the basket's side of it" }]); seenFrom(A); }],
  ["Already open there", () => { const [id] = place([{ ws: B, from: root() }]); goWs(B); openChat(id); seenFrom(A); }],
  ["The one that asked has ended", () => {
    const asker: Chat = { id: "0:9900", project: 0, name: "Plan the new search", who: "steward", ws: A, state: "ended", news: false, doing: "Ended by you", context: 30, held: [] };
    place([{ ws: B, from: "0:9900" }, { ws: B, from: "0:9900" }], { [asker.id]: asker });
    seenFrom(B);
  }],
  ["Stop a tree in three workspaces", () => { place([{ ws: B, from: root(), state: "working" }, { ws: C, from: "0:9001", state: "working" }, { ws: B, from: root(), state: "working" }]); seenFrom(A); setTimeout(() => stopAsks(root()), 400); }],
  ["The first time in a workspace", () => {
    place([]); seenFrom(A);
    const base = make("permission", root()), name = NAMES[0];
    const ask = {
      ...base, kind: "elsewhere", inTerminal: false, command: undefined, short: `Start a chat in ${B}`, q: `Start a chat in ${B}?`, words: undefined,
      facts: [{ says: `${name}, as builder. It works in ${B}'s repos, not here.` }, { says: "Only you can say yes, never the chat that asks." }],
      yes: { ...base.yes!, says: "Once", working: "Starting", done: `Started in ${B}` }, no: { says: "Don't start", done: "Not started" }, more: [`Always in ${B}`],
    };
    add(ask);
    setTimeout(() => openAsks("chat", root()), 300);
    const look = setInterval(() => {
      if (q().asks.some((one) => one.id === ask.id)) return;
      clearInterval(look);
      if (q().ended.some((one) => one.ask.id === ask.id && /Started|Always|Allowed/.test(one.says))) place([{ ws: B, from: root() }]);
    }, 400);
  }],
  ["The list at 178 px", () => set((s) => ({ wide: { ...s.wide, left: s.wide.left === 178 ? 0 : 178 } }))],
];
