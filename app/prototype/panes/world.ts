// PROTOTYPE (#10909), throwaway: never merged. What the panes of this page hold: things that are no chat (A),
// and chats that cannot take your words (B). A pane is known to the window's store by its chat's id, so a
// thing stands there as a quiet entry that no list shows. All names are invented.
import { useSyncExternalStore } from "react";
import type { State } from "../calm/Shape";
import type { Chat } from "../whole/data";
import { SCENES } from "../scenes";
import { start } from "../one/joint";
import { get, keyTo, panesOf, set, tabsOf, wsOf, type Pane, type Tab } from "../whole/store";

// ---- A: what is no chat ----------------------------------------------------------------------------------
export type Kind = "file" | "persona" | "vault" | "browser" | "shell" | "empty";
export const KINDS: Kind[] = ["file", "persona", "vault", "browser", "shell", "empty"];
/** What each is called for a reader, after its name. */
export const SAID_KIND: Record<Kind, string> = { file: "file", persona: "persona", vault: "vault", browser: "browser", shell: "shell", empty: "empty pane" };
const NAMES: Record<Kind, string> = { file: "keep.ts", persona: "reviewer", vault: "Lantern staging", browser: "Your basket", shell: "web-shop", empty: "New tab" };
export const kindOf = (id: string): Kind | undefined => (id.startsWith("thing:") ? (id.split(":")[1] as Kind) : undefined);

export const FILE = [
  'import { empty, moved, type Basket } from "./basket";', 'import type { Device } from "../device";', "", "export const VERSION = 3;", "",
  "/** Reads what this device kept, whatever version wrote it. */", "export function read(device: Device): Basket {", '  const kept = device.get("basket");',
  "  if (kept === undefined) return empty();", "  if (kept.version < VERSION) return moved(kept);", "  return kept;", "}", "",
  "/** Keeps it for a week, so a reload or a closed tab loses nothing. */", "export function keep(device: Device, basket: Basket) {", "  const until = Date.now() + 7 * DAY;",
  '  device.set("basket", { ...basket, version: VERSION, until });', "}", "",
].join("\n");

// ---- B: a chat that cannot take your words ------------------------------------------------------------------
export type How =
  | "restoring" | "not-back" | "link" | "link-long" | "ended" | "failed" | "hibernated" | "waking" | "host-idle" | "host-turn" | "gone" | "key" | "moving" | "broke";
export type Act = { says: string; to: "back" | "clear" | "try" | "pool" | "new" | "show" | "report" };
export type Case = {
  /** Its name on the bench. */
  bench: string;
  /** The sign beside its square, in the head, the tab and Chats alike. */
  state: State;
  /** The head's second line: the state in a few words. */
  head: string;
  /** What happened, then what became of the work. */
  says: string; then: string;
  /** The one next step, and at most one quiet one. None: purlis does it by itself, and the words stand plain. */
  acts: Act[];
  /** The work is lost, or trust is broken: the only two that take the warning's sign. */
  grave?: boolean;
};
const CLEAR: Act = { says: "Clear pane", to: "clear" };
export const CASES: Record<How, Case> = {
  restoring: { bench: "Coming back", state: "working", head: "Coming back", says: "Starting this chat again", then: "On the same conversation. Nothing was lost.", acts: [] },
  "not-back": { bench: "Did not come back", state: "stuck", head: "Did not start", says: "This chat did not start: its folder is not there", then: "Its conversation is kept. purlis tries again at the next launch.", acts: [{ says: "Try again", to: "back" }, CLEAR] },
  link: { bench: "Connecting again", state: "cant-tell", head: "Connecting again", says: "The link to build-box is down", then: "The chat goes on there. What it wrote comes when the link is back.", acts: [] },
  "link-long": { bench: "Still connecting", state: "cant-tell", head: "Connecting again, for 6 min", says: "build-box has not answered for 6 minutes", then: "The chat goes on there. purlis tries again every 30 seconds.", acts: [{ says: "Try now", to: "try" }, { says: "Check pool", to: "pool" }] },
  ended: { bench: "Ended", state: "ended", head: "Ended 12 min ago", says: "This chat ended", then: "Its conversation is kept, and Resume goes on with it.", acts: [{ says: "Resume", to: "back" }, CLEAR] },
  failed: { bench: "Ended without a report", state: "failed", head: "Ended without a report", says: "This task ended without a report", then: "Its branch and its conversation are kept.", acts: [{ says: "Reopen", to: "back" }, CLEAR] },
  hibernated: { bench: "Hibernated", state: "hibernated", head: "Hibernated 40 min ago", says: "This chat is hibernated", then: "Its conversation is kept. Typing wakes it too.", acts: [{ says: "Wake", to: "back" }] },
  waking: { bench: "Waking", state: "working", head: "Waking", says: "Waking this chat", then: "On the same conversation.", acts: [] },
  "host-idle": { bench: "Host gone, was idle", state: "ended", head: "Stopped", says: "This chat's session host stopped", then: "It was waiting for you, so nothing was lost.", acts: [{ says: "Resume", to: "back" }, CLEAR] },
  "host-turn": { bench: "Host gone, mid-turn", state: "failed", head: "Stopped in its turn", says: "This chat's session host stopped", then: "The turn it was in is lost. All before it is kept.", acts: [{ says: "Resume", to: "back" }, CLEAR], grave: true },
  gone: { bench: "Runner gone", state: "failed", head: "Its runner is gone", says: "build-box was removed, with this chat's conversation", then: "This last screen is what is left of it.", acts: [{ says: "Start a new chat", to: "new" }, CLEAR], grave: true },
  key: { bench: "Key changed", state: "stuck", head: "Not connected", says: "build-box has another key than the one you trusted", then: "purlis sent it nothing, and connects only once you trust the new key.", acts: [{ says: "Check pool", to: "pool" }], grave: true },
  moving: { bench: "Moving", state: "working", head: "Moving to build-box", says: "Moving this chat to build-box", then: "It goes on there, on the same conversation.", acts: [] },
  broke: { bench: "Pane broke", state: "working", head: "Working", says: "purlis could not draw this pane", then: "The chat in it goes on.", acts: [{ says: "Show it again", to: "show" }] },
};

// ---- What this page knows beyond the window's store --------------------------------------------------------
export type Mine = {
  /** The file's text, what is on disk, and that something else wrote there since. */
  text: string; saved: string; changed: boolean;
  /** Put back after a launch, a vault is read only when asked. */
  vault: "waits" | "reads" | "open";
  /** The person has the browser. */
  driving: boolean;
  /** An agent started by hand in the shell. */
  byHand: boolean;
  /** A moving chat goes on here until its next pause. */
  toMove: string | null;
  rest: Record<string, { how: How; at: number; typed?: string }>;
  /** Asked on the bench: how a persona's tab begins. */
  persona: "a" | "b";
  /** What could not be drawn beside one pane: the split, or the window. */
  broke: "split" | "window" | null;
  /** The tab whose file is not saved and that is asked to close. */
  leaving: string | null;
  /** Rows of Chats with a second line. */
  /** No workspace is there yet. */
  none: boolean;
  second: Record<string, { says: string; act?: string; grave?: boolean }>;
};
const FIRST: Mine = { text: FILE, saved: FILE, changed: false, vault: "waits", driving: false, byHand: false, toMove: null, rest: {}, persona: "a", broke: null, leaving: null, none: false, second: {} };
let mine = FIRST;
const heard = new Set<() => void>();
export const my = () => mine;
export function put(next: Partial<Mine> | ((was: Mine) => Partial<Mine>)) {
  mine = { ...mine, ...(typeof next === "function" ? next(mine) : next) };
  heard.forEach((one) => one());
}
export const useMine = () => useSyncExternalStore((told) => { heard.add(told); return () => heard.delete(told); }, my);
export const unsaved = (id: string, m = mine) => kindOf(id) === "file" && m.text !== m.saved;

/** What a pane is called, and the one fact under it. */
export function factOf(id: string, m: Mine): string {
  switch (kindOf(id)) {
    case "file": return m.changed ? "Changed on disk since your edit" : m.text === m.saved ? "src/basket" : "Not saved, src/basket";
    case "persona": return "Persona, 2 chats run as it";
    case "vault": return m.vault === "open" ? "Vault in 1Password, 5 secrets" : m.vault === "reads" ? "Vault in 1Password, reading" : "Vault in 1Password, not read yet";
    case "browser": return m.driving ? "You are driving, the agent is paused" : "Write the failing test first is using it";
    case "shell": return m.byHand ? "Codex was started by hand here" : "Shell, no sandbox";
    case "empty": return "Empty";
    default: return "";
  }
}

/** A chat comes to rest, or goes on: the head, its tab and its row in Chats say one thing. */
export function rest(id: string, how: How | null) {
  const { [id]: _, ...others } = mine.rest;
  put({ rest: how === null ? others : { ...others, [id]: { how, at: performance.now() } } });
  const to = how === null ? { state: "idle" as State, doing: "Idle" } : { state: CASES[how].state, doing: CASES[how].head };
  set((s) => (s.chats[id] ? { chats: { ...s.chats, [id]: { ...s.chats[id], ...to, held: [] } } } : {}));
}

// ---- The scenes -------------------------------------------------------------------------------------------
export type Scene = { split: string; panes: string[]; tabs?: string[]; how?: How[] };
const pane = (id: string): Pane => ({ kind: "chat", id });
const both = (dir: "row" | "column", a: Pane, b: Pane, share = 0.5): Pane => ({ kind: "split", dir, share, a, b });
const thing = (kind: Kind): Chat => ({ id: `thing:${kind}`, project: 0, ws: wsOf(get()), name: NAMES[kind], who: "reviewer", state: "idle", news: false, doing: "", context: 0 });
/** Chats of this workspace that ask nothing, in the list's order. */
const chatsHere = () => { const s = get(); return s.order.filter((id) => s.chats[id].project === 0 && s.chats[id].ws === wsOf(s) && s.chats[id].state !== "needs"); };

let turn = 0;
/** Lays the tabs: `trees` as they are, the first in front; other chats' tabs stay after them. */
function tabsAre(trees: Pane[], focus: string, keep = 2) {
  turn += 1;
  const s = get();
  const base = { project: 0, ws: wsOf(s) };
  const held = new Set(trees.flatMap(panesOf));
  const others = tabsOf(s).filter((one) => !one.id.startsWith("p-") && !panesOf(one.tree).some((id) => held.has(id))).slice(0, keep);
  const made = trees.map((tree, at): Tab => ({ id: `p-${turn}-${at}`, ...base, tree, focus: panesOf(tree).includes(focus) ? focus : panesOf(tree)[0], pinned: false }) as Tab);
  set((now) => ({ tabs: [...made, ...others, ...now.tabs.filter((one) => one.project !== 0 || one.ws !== base.ws)], front: { ...now.front, [`0/${base.ws}`]: made[0].id }, result: null }));
}
/** The window's chats as they began: a scene leaves nothing behind for the next. */
let began: Record<string, Chat> | null = null;
function clean() {
  const { persona } = mine;
  if (mine.none) { start(); began = null; }
  began ??= get().chats;
  mine = { ...FIRST, persona };
  timers.forEach(clearTimeout);
  timers = [];
  set(() => ({ chats: { ...began, ...Object.fromEntries(KINDS.map((kind) => [`thing:${kind}`, thing(kind)])) } }));
}
let timers: number[] = [];
const later = (ms: number, act: () => void) => { timers.push(window.setTimeout(act, ms)); };

/** One thing in front, the others in tabs beside it. */
export function showThing(kind: Kind) {
  clean();
  const [first] = chatsHere();
  if (kind === "file") mine = { ...mine, text: FILE.replace("7 * DAY", "14 * DAY") };
  tabsAre([pane(`thing:${kind}`), pane(first), ...KINDS.filter((one) => one !== kind).map((one) => pane(`thing:${one}`))], `thing:${kind}`, 0);
}
/** A window with no workspace: the same page says so, and where to begin. */
export function showNone() {
  clean();
  start(SCENES.empty.size);
  put({ none: true });
}
/** A chat, a file and a shell in one tab. */
export function showMixed() {
  clean();
  const [first, second] = chatsHere();
  mine = { ...mine, text: FILE.replace("7 * DAY", "14 * DAY") };
  tabsAre([both("row", pane(first), both("column", pane("thing:file"), pane("thing:shell"), 0.58)), pane(second), pane("thing:persona"), pane("thing:vault"), pane("thing:browser")], "thing:file", 0);
}
export function showNarrow(a: string, b: string, c?: string) {
  clean();
  const [first] = chatsHere();
  tabsAre([both("row", pane(a || first), c ? both("column", pane(b), pane(c)) : pane(b), 0.6)], b, 1);
}
/** One case alone, and beside a chat that lives on. */
export function showCase(how: How, alone = true) {
  clean();
  const [first, second] = chatsHere();
  tabsAre([alone ? pane(first) : both("row", pane(second), pane(first), 0.58)], first);
  if (how === "failed") set((s) => ({ chats: { ...s.chats, [first]: { ...s.chats[first] } } }));
  rest(first, how);
}
/** Four of them in one tab: one rule, whatever happened. */
export function showFour(hows: How[]) {
  clean();
  const ids = chatsHere().slice(0, 4);
  tabsAre([both("row", both("column", pane(ids[0]), pane(ids[1])), both("column", pane(ids[2]), pane(ids[3])))], ids[0]);
  hows.forEach((how, at) => rest(ids[at], how));
}
/** Every launch: eight chats at once, the one in front first. One does not start. */
export function showBack(still = false) {
  clean();
  const ids = chatsHere().slice(0, 8);
  tabsAre([both("row", pane(ids[0]), both("column", pane(ids[1]), pane(ids[2])), 0.55), ...ids.slice(3).map(pane)], ids[0], 0);
  ids.forEach((id) => rest(id, "restoring"));
  if (still) return;
  ids.forEach((id, at) => later(2600 + at * 700, () => rest(id, at === 2 ? "not-back" : null)));
}
/** What it does goes on here; the move waits for its next pause. */
export function showToMove() {
  clean();
  const [first] = chatsHere();
  tabsAre([pane(first)], first);
  put({ toMove: first });
  set((s) => ({ chats: { ...s.chats, [first]: { ...s.chats[first], state: "working", doing: "Working, moves to build-box at its next pause", held: [] } } }));
}
/** A row of Chats says a second thing only while there is something to say. */
export function showSecond() {
  clean();
  const ids = Object.values(get().chats).filter((one) => one.project === 0 && one.ws === wsOf(get()) && one.from === undefined && !one.id.startsWith("thing:")).map((one) => one.id);
  tabsAre([pane(ids[0])], ids[0]);
  put({ second: {
    [ids[0]]: { says: "2 browsers, one is yours" },
    [ids[1]]: { says: "Restarts once its turn ends" },
    [ids[2]]: { says: "At its limit of 3 tasks", act: "Limits" },
    [ids[3]]: { says: "Did not restart: its folder is gone", grave: true },
  } });
}
/** Back to work: the same press for Resume, Reopen, Wake and Try again. */
export function goOn(id: string, how: How) {
  const typed = mine.rest[id]?.typed;
  rest(id, how === "hibernated" ? "waking" : "restoring");
  if (typed) put((was) => ({ rest: { ...was.rest, [id]: { ...was.rest[id], typed } } }));
  later(2200, () => {
    const here = document.activeElement?.closest(`[data-pane="${id}"]`) != null;
    rest(id, null);
    if (here) keyTo(`[data-pane="${id}"] .n-term textarea`);
  });
}
