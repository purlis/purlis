// PROTOTYPE (#10909), throwaway: never merged. What makes one window of three: how a scene begins, the two
// warnings that stand both in Settings and in Asks, and Settings as a page over the work.
import { way } from "./ways";
import { holds, onLostEscape, topLayer } from "./layers";
import { SCENES } from "../scenes";
import { PERSONAS } from "../world";
import type { Size } from "../world";
import { actSaid, back, begin, ends, starts, get, listen as onWindow, panesOf, second, set, tabOf } from "../whole/store";
import { follow } from "./leaders";
import { signs } from "../whole/views";
import { CARDS, type Made } from "../notices/cards";
import { clear, fill, finish, listen as onQueue, make, marked, put as putQ, q } from "../notices/queue";
import { EXPECTED } from "../settings/data";
import { allowDevops, DEVOPS_SAYS } from "../settings/two/pages";
import { lookIn, pickedOf } from "../settings/two/theme";
import type { Look } from "../calm/themes";
import { allowExpected, goTo, now, onChange, put, restart } from "../settings/state";

// ---- One warning, kept in one place -----------------------------------------------------------------
const card = (more: Pick<Made, "short" | "q" | "facts" | "rules" | "command" | "yes">, row: string): Made => ({
  kind: "settings", where: "Settings, Sandbox", no: { says: "Not now", done: "Not now. It stays in Settings." },
  go: { says: "Show in Settings", act: () => goTo("project.sandbox", row) }, ...more,
});
const yes = (says: string) => ({ says, working: "Allowing", done: "Allowed on this machine", variant: "grants" as const, ms: 120 });
CARDS.expects = { says: "What the project expects of this machine", ask: card({
  short: "Allow what this project expects", q: "Allow two things this project expects of this machine?", facts: [{ says: "With the socket a chat can start and stop every container on this Mac. Every chat here has both from its next start, until you take them back in Settings." }],
  rules: [...EXPECTED.map((one): [string, string] => [one.kind.replace("The ", "").replace(/^./, (first) => first.toUpperCase()), one.target.endsWith(".sock") ? `Can start and stop every container. ${one.target}` : one.target]), ["How long", "From each chat's next start, until you take them back in Settings"]], yes: yes("Allow both"),
}, "expects") };
CARDS.hosts = { says: "A persona's hosts changed", ask: card({
  short: "Allow devops's hosts again", q: "Allow devops's hosts again?", facts: [{ says: DEVOPS_SAYS }], command: "status.example.com", yes: yes("Allow again"),
}, "devops") };
const PAIRS = [
  { card: "expects", key: "expects", allow: allowExpected, no: "not-now" }, { card: "hosts", key: "devops", allow: allowDevops, no: "refused" },
] as const;
let mine: Record<string, string> = {};
let busy = true;
/** Answered in Asks, its row of Settings says so, and the other way round. */
function agree() {
  if (busy) return;
  busy = true;
  for (const { card: name, key, allow, no } of PAIRS) {
    const id = mine[name];
    const waits = now()[key] === "waits";
    if (id === undefined) {
      if (!waits) continue;
      const ask = make(name, null, 0, Date.now() - (name === "expects" ? 4 : 12) * 60_000);
      mine[name] = ask.id;
      putQ((was) => ({ asks: [...was.asks, ask] }));
    } else if (!q().asks.some((one) => one.id === id)) {
      delete mine[name];
      const says = q().ended.find((one) => one.ask.id === id)?.says;
      if (waits && says === CARDS[name].ask.yes!.done) void allow();
      else if (waits) put({ [key]: no });
    } else if (!waits) {
      delete mine[name];
      finish(id, now()[key] === "allowed" ? CARDS[name].ask.yes!.done : CARDS[name].ask.no!.done);
    }
  }
  busy = false;
}

// ---- A scene ----------------------------------------------------------------------------------------
/** Every chat that says it needs you has an ask, and only those. */
export const mineNow = () => mine;
export const mineWas = (to: typeof mine) => { mine = to; };
export function start(size: Size = SCENES.busy.size) {
  busy = true;
  mine = {};
  const { themes } = now();
  restart();
  put({ open: false, themes });
  clear();
  begin(size);
  ends.on = true;
  signs(true, true);
  second(true);
  set((s) => ({ left: { top: "chats", low: s.lows.left[0] ?? null }, right: { top: "asks", low: s.lows.right[0] ?? null } }));
  const chats = Object.values(get().chats).filter((one) => one.project === 0);
  if (size.noise || chats.length > 2) fill(size.noise ? 5 : 1); else clear();
  const tab = tabOf(get());
  const seen = tab ? panesOf(tab.tree) : [];
  const here = seen.filter((id) => get().chats[id].state === "needs").map((id, at) => make(["keep", "banner", "name"][at % 3], id, 0, Date.now() - (at * 7 + 3) * 60_000));
  if (here.length > 0) putQ((was) => ({ asks: [...was.asks, ...here] }));
  const asked = new Set(q().asks.map((one) => one.chat));
  set((s) => ({ chats: Object.fromEntries(Object.entries(s.chats).map(([id, one]) => [id, one.state === "needs" && !asked.has(id) ? { ...one, state: "idle" as const, doing: "Idle" } : one])) }));
  for (const id of asked) marked(id);
  // Whoever started a chat that asks waits for it, and nobody waits for a chat that is not there.
  set((s) => {
    const chats = { ...s.chats };
    const over = new Set<string>();
    for (const id of asked) for (let at = chats[id ?? ""]?.from; at !== undefined && chats[at]; at = chats[at].from) over.add(at);
    const busy = new Set(Object.values(chats).filter((one) => ["working", "needs", "waiting"].includes(one.state)).map((one) => one.from));
    for (const one of Object.values(chats)) {
      if (over.has(one.id) && !["needs", "failed", "stuck"].includes(one.state)) chats[one.id] = { ...one, state: "waiting", doing: "Waiting on a chat" };
      else if (one.state === "waiting" && !busy.has(one.id)) chats[one.id] = { ...one, state: "idle", doing: "Idle" };
    }
    return { chats };
  });
  if (size.noise) set((s) => {
    const chats = { ...s.chats };
    const mine = Object.values(chats).filter((one) => one.project === 0);
    // One chat here has three tasks that are over; and all but two of the project's faults were looked at.
    const parent = mine.find((one) => one.ws === "checkout-flow" && one.from !== undefined && !seen.includes(one.id) && one.state === "working" && mine.some((two) => two.from === one.id));
    const over = parent ? ["Read how the basket is kept", "List who writes to it", "Try it in a private window"].map((name, at) => ({ ...parent, id: `${parent.id}/over${at}`, name, from: parent.id, state: "ended" as const, doing: "Finished 20 min ago", news: false })) : [];
    for (const one of over) chats[one.id] = one;
    const order = parent ? s.order.flatMap((id) => (id === parent.id ? [id, ...over.map((one) => one.id)] : [id])) : s.order;
    const wrong = Object.values(chats).filter((one) => one.project === 0 && (one.state === "failed" || one.state === "stuck")).map((one) => one.id);
    return { chats, order, looked: wrong.slice(2) };
  });
  // An answer of this morning, and what it led to.
  const past = Object.values(get().chats).find((one) => one.project === 0 && one.from === undefined && !asked.has(one.id));
  if (size.noise && past) {
    const ask = { ...make("permission", past.id), short: "Run migrate.sh", command: "migrate.sh staging" };
    putQ((was) => ({ ended: [...was.ended, { ask, says: "Allowed once", how: "answered" as const, at: Date.now() - 95 * 60_000, result: { says: "It failed 4 min later", wrong: true } }] }));
  }
  busy = false;
  // The project's own warnings, in a scene where a project has any.
  if (size.noise) agree(); else put({ expects: "not-now", devops: "allowed" });
}

/** The bench's own menu of looks is a choice of yours in Settings, Theme. */
export const look = () => lookIn(now());
export const drawLook = (to: Look) => put({ themes: { you: pickedOf(to), project: null, workspace: null } });

// ---- Settings, a page over the work --------------------------------------------------------------------
export function openSettings(page?: string, row?: string) {
  if (page) goTo(page, row ?? null); else put({ open: true, words: "", setHere: false });
}
way.settings = (page) => openSettings(page);
export const turnSettings = () => (now().open ? put({ open: false }) : openSettings());
export function joined() {
  // A new chat starts as the project's default persona, from the moment that is set.
  starts.who = () => { const who = String(now().set.persona ?? ""); return PERSONAS.includes(who) ? who : "steward"; };
  onChange(() => {
    agree();
    const { open } = now();
    if (open === get().covered) return;
        set({ covered: open });
    // Closed, the keyboard is back where it was, unless what closed it has taken it.
    const since = performance.now();
    if (!open) setTimeout(() => { if (document.activeElement === document.body && !actSaid(since)) back(); }, 60);
  });
  // A view of the rail, the hand or its key: the page goes, and the view is there.
  onWindow(() => { if (now().open && !get().covered) put({ open: false }); });
  onQueue(follow());
  onQueue(() => {
    agree();
    if (q().settings) { putQ({ settings: false }); openSettings("you.machine.pools"); }
  });
  addEventListener("keydown", (event) => {
    if (!(event.metaKey || event.ctrlKey) || event.key !== ",") return;
    event.preventDefault();
    // One rule for every quick key: never under a question, over a page of the way in, or out of a menu.
    if (holds(topLayer())) return;
    if (get().palette) set({ palette: false });
    turnSettings();
  }, true);
  onLostEscape(() => put({ open: false }));
  // Enter on an option picks it, and the focus is back on the Select's button before the browser is done
  // with the key: it would press that button, and the list would open again. So the key ends here.
  let picking = false;
  addEventListener("keydown", (event) => { picking = event.key === "Enter" && (event.target as Element).closest?.('[role="option"]') != null; }, true);
  addEventListener("keypress", (event) => { if (picking && event.key === "Enter") event.preventDefault(); }, true);
  addEventListener("keyup", () => { picking = false; }, true);
}
