// PROTOTYPE (#10909), throwaway: never merged. Attack 5's heavy data: 500 chats in one workspace, seven levels, 40 working, 120 asks,
// 30 tabs, and names that break things: two alike, one in Arabic, one empty. `?heavy=500` in the address, or the Try menu.
import { add, make } from "../notices/queue";
import type { Chat } from "../whole/data";
import { get, set, wsOf, type Tab } from "../whole/store";

const WORDS = ["Fix the basket", "Read the vendor's changelog", "Move the prices behind the version check", "Write the failing test", "Bisect the slow start", "Audit every call site", "Rename the old webhook", "Take the before pictures"];
const WHO = ["steward", "reviewer", "builder", "android", "devops", "writer"];
export function heavy(many = 500) {
  const s = get();
  const ws = wsOf(s);
  const made: Chat[] = [];
  const kept = Object.fromEntries(Object.entries(s.chats).filter(([, one]) => one.project !== s.project || one.ws !== ws));
  for (let at = 0; at < many; at += 1) {
    // Families of 25: a chain of seven levels, and its sisters.
    const family = at - (at % 25), nth = at % 25;
    const from = nth === 0 ? undefined : `h${nth < 7 ? at - 1 : family + (nth % 7)}`;
    const state = at % 25 === 3 && at < 480 ? "needs" as const : at % 12 === 1 ? "working" as const : at % 40 === 9 ? "failed" as const : at % 7 === 2 ? "ended" as const : "idle" as const;
    const name = at === 25 ? "إصلاح سلة التسوق بعد إعادة التحميل وحفظ الأسعار" : at === 50 ? "" : `${WORDS[at % WORDS.length]}${at % 9 === 0 ? "" : ` ${at}`}`;
    made.push({ id: `h${at}`, project: s.project, ws, name, who: WHO[at % WHO.length], state, news: at % 60 === 4, doing: state === "working" ? "Working" : state === "needs" ? "Needs you" : state === "ended" ? "Ended" : "Idle", context: at % 50 === 7 ? 80 : 20, from } as Chat);
  }
  const tabs = made.filter((one) => one.from === undefined || one.state === "working").slice(0, 30).map((one): Tab => ({ id: `tab-${one.id}`, project: s.project, ws, tree: { kind: "chat", id: one.id }, focus: one.id, pinned: false }) as Tab);
  set({
    chats: { ...kept, ...Object.fromEntries(made.map((one) => [one.id, one])) }, order: [...made.map((one) => one.id), ...s.order.filter((id) => kept[id])],
    tabs: [...tabs, ...s.tabs.filter((one) => one.project !== s.project || one.ws !== ws)], front: { ...s.front, [`${s.project}/${ws}`]: tabs[0].id }, result: null,
    wrote: { ...s.wrote, h50: { says: "Why is the total wrong by a cent?", when: "09:12" } },
  });
  const waits = made.filter((one) => one.state === "needs");
  const kinds = ["permission", "question", "reach", "login"];
  for (let at = 0; at < Math.min(120, many / 4); at += 1) { const { until: _, ...ask } = make(kinds[at % kinds.length], waits[at % waits.length].id, s.project, Date.now() - at * 40_000); add(ask); }
}
/** 40 chats change at once, each second, for `seconds`. */
export function churn(seconds = 10) {
  let left = seconds;
  const timer = setInterval(() => {
    set((s) => {
      const chats = { ...s.chats };
      for (let at = 0; at < 40; at += 1) { const id = `h${(at * 12 + 1) % 500}`; const one = chats[id]; if (one) chats[id] = { ...one, state: one.state === "working" ? "idle" : "working", doing: one.state === "working" ? "Idle" : "Working" }; }
      return { chats };
    });
    if (--left <= 0) clearInterval(timer);
  }, 1000);
}
