// PROTOTYPE (#10906), throwaway: never merged. What Settings holds, in memory: a reload starts again.
// A save is a wait, then an answer; the striped bar says how long, and whether it is refused.
import { useSyncExternalStore } from "react";
import type { Level } from "./data";
import { GRANTS, LISTED, HOSTS, ROWS, SET, SETTINGS, settingOf, type Grant, type Row, type Value } from "./data";

export type Speed = "now" | "slow" | "long" | "refused";
/** As A and B have them. */
const LIMIT_ROWS: readonly Row[] = ROWS;
/** What a save puts, or a way to put it on whatever else has changed by then. */
type Part = Partial<S> | ((s: S) => Partial<S>);
const partOf = (one: Part, s: S) => (typeof one === "function" ? one(s) : one);
type Save = { id: string; now: Part; was: Part; says: string; refusal?: string; undoable?: boolean };
export type Picked = { id: string; /** One of the theme's, or `system`. */ appearance: string };
/** What the person allowed for longer than once: a profile's command, or something for a task and the chats it starts. */
export type Allowed = { id: string; kind: "command" | "task" | "you" | "project"; name: string; what: string; gone?: boolean };
const ALLOWED: readonly Allowed[] = [
  { id: "command-reviews", kind: "command", name: "reviews", what: "claude --permission-mode plan" },
  { id: "command-evenings", kind: "command", name: "evenings", what: "claude --settings evenings.json" },
  { id: "you-test", kind: "you", name: "builder may run npm test", what: "Every chat of yours in lantern. It has saved 6 asks" },
  { id: "you-forge", kind: "you", name: "Chats may reach forge.example.com", what: "Every chat of yours in lantern. It has saved 3 asks" },
  { id: "project-lint", kind: "project", name: "Chats may run npm run lint", what: "Every chat in lantern. It has saved 11 asks" },
  { id: "task-shards", kind: "task", name: "Move the search index to the new shards without downtime", what: "Reach search.example.com" },
];
export type S = {
  allowed: readonly Allowed[];
  /** The looser rules this project asks for were given. */
  loosened: boolean;
  /** The form of a new pool stands on the page of Pools. */
  adding: boolean;
  open: boolean;
  page: string;
  words: string;
  setHere: boolean;
  /** Whose settings: the list, and what the filter holds to. */
  level: Level;
  /** The theme each level has chosen, on this machine. */
  themes: Record<Level, Picked | null>;
  /** What is set here, by a setting's id: one not in it takes what is beneath. */
  set: Record<string, Value>;
  /** Saving, by id: since when, and whether its mark is due. */
  work: Record<string, { at: number; shown: boolean; long: boolean }>;
  refused: Record<string, string>;
  /** Typed and refused: kept until it is put right. */
  typed: Record<string, string>;
  /** Tried again as it was, where the file and not the value was at fault. */
  again: Record<string, () => void>;
  /** A word or two beside a control: "Copied". */
  told: { id: string; says: string } | null;
  undo: { id: string; back: Part } | null;
  rows: readonly Row[];
  grants: readonly Grant[];
  hosts: readonly string[];
  /** Round two: every level's limits, and for whom the numbers are shown. */
  limits: readonly Row[];
  view: string;
  /** Round two's Pools: the one shown, its tab, and what is not a setting of it. */
  pool: string;
  tab: string;
  /** In a narrow window the pools come first, as a page: whether one is open. */
  inPool: boolean;
  removed: readonly string[];
  signed: Record<string, "in" | "out" | "opening" | "browser">;
  updated: readonly string[];
  /** Runners' limits changed since the runner was made. */
  replaced: Record<string, Record<string, Value | undefined>>;
  expects: "waits" | "allowed" | "not-now";
  devops: "waits" | "allowed" | "refused";
  /** The row a way in from outside points at. */
  aimed: string | null;
  /** Heard by a screen reader. */
  said: string;
  speed: Speed;
};
/** What round two sets on arrival besides. */
export const SET_LATER: Record<string, Value> = {};
const first = (): S => ({
  allowed: ALLOWED, loosened: false, adding: false,
  open: true, page: "project.general", words: "", setHere: false, level: "project", themes: { you: { id: "purlis", appearance: "dark" }, project: null, workspace: null }, set: { ...SET, ...SET_LATER }, work: {}, refused: {}, typed: {}, again: {}, told: null, undo: null,
  limits: LIMIT_ROWS, view: "project", pool: "build-box", tab: "overview", inPool: false, removed: ["harbour"], signed: {}, updated: [], replaced: {},
  rows: ROWS, grants: GRANTS, hosts: HOSTS, expects: "waits", devops: "waits", aimed: null, said: "", speed: "now",
});
let state = first();
const heard = new Set<() => void>();
export const now = () => state;
export function put(next: Partial<S> | ((was: S) => Partial<S>)) {
  state = { ...state, ...(typeof next === "function" ? next(state) : next) };
  heard.forEach((one) => one());
}
export const onChange = (one: () => void) => (heard.add(one), () => void heard.delete(one));
export const useSettings = () => useSyncExternalStore(onChange, now);

const without = <T,>(from: Record<string, T>, id: string) => Object.fromEntries(Object.entries(from).filter(([key]) => key !== id));
const WAIT: Record<Speed, number> = { now: 60, slow: 1500, long: 14_000, refused: 500 };
const s0 = () => state.again;
const tokens: Record<string, number> = {};
let token = 0;

/** Writes one thing: at once on screen, its work beside it, then its Undo or why not. Resolves
 *  once it is answered, with whether it was taken. */
export async function save(one: Save): Promise<boolean> {
  const { id, now: next, was, says, refusal, undoable = true } = one;
  const mine = (tokens[id] = ++token);
  const live = () => tokens[id] === mine;
  put((s) => ({ ...partOf(next, s), work: { ...s.work, [id]: { at: Date.now(), shown: false, long: false } }, refused: without(s.refused, id), again: without(s.again, id), undo: s.undo?.id === id ? null : s.undo }));
  const speed = state.speed;
  const from = Date.now();
  const mark = setTimeout(() => live() && put((s) => ({ work: { ...s.work, [id]: { ...s.work[id], shown: true } }, said: "Saving" })), 150);
  const long = setTimeout(() => live() && put((s) => ({ work: { ...s.work, [id]: { ...s.work[id], long: true } }, said: "Still saving" })), 10_000);
  await new Promise((done) => setTimeout(done, speed === "refused" ? 500 : WAIT[speed]));
  // A sign that was shown stays at least a second (decided).
  const shown = Date.now() - from - 150;
  if (shown > 0 && shown < 1000) await new Promise((done) => setTimeout(done, 1000 - shown));
  clearTimeout(mark);
  clearTimeout(long);
  if (!live()) return false;
  const why = refusal ?? (speed === "refused" ? "purlis.toml changed on disk while Settings was open, so nothing was saved. Try again: the new file is read now." : undefined);
  if (why !== undefined) {
    const again = refusal === undefined ? { ...s0(), [id]: () => void save(one) } : s0();
    // Refused once: the next try is taken, so the way on can be pressed.
    put((s) => ({ ...partOf(was, s), work: without(s.work, id), refused: { ...s.refused, [id]: why }, again, said: `Not saved. ${why}`, speed: refusal === undefined ? "now" : s.speed }));
    return false;
  }
  const undo = undoable ? { id, back: was } : null;
  put((s) => ({ work: without(s.work, id), undo: undo ?? s.undo, said: says }));
  if (undo) setTimeout(() => state.undo === undo && put({ undo: null }), 8000);
  return true;
}
export function takeBack() {
  if (state.undo === null) return;
  const { back } = state.undo;
  put((s) => ({ ...partOf(back, s), undo: null, said: "Undone" }));
}

export const valueOf = (s: S, id: string): Value => s.set[id] ?? settingOf(id).beneath;
export const isSet = (s: S, id: string) => id in s.set;
/** One setting alone, so an Undo never takes back another that changed meanwhile. */
const only = (id: string, to: Value | undefined) => (s: S) => ({ set: to === undefined ? without(s.set, id) : { ...s.set, [id]: to } });
export function change(id: string, to: Value) {
  const one = settingOf(id);
  const was = only(id, state.set[id]);
  if (typeof to === "string" && (one.kind === "text" || one.kind === "number")) {
    const words = to.trim();
    if (words === String(valueOf(state, id)) && state.refused[id] === undefined) return put((s) => ({ typed: without(s.typed, id) }));
    const refusal = one.refuses?.(words);
    if (refusal !== undefined) {
      put((s) => ({ typed: { ...s.typed, [id]: to } }));
      return void save({ id, now: {}, was: {}, says: "", refusal });
    }
    // Refused by the file and not by its words: what was typed is kept.
    put((s) => ({ typed: { ...s.typed, [id]: words } }));
    return void save({ id, now: only(id, words === "" ? undefined : words), was, says: `${one.label} saved` }).then((ok) => ok && put((s) => ({ typed: without(s.typed, id) })));
  }
  void save({ id, now: only(id, to === one.beneath ? undefined : to), was, says: `${one.label} saved` });
}
export function reset(id: string) {
  if (!isSet(state, id)) return;
  void save({ id, now: only(id, undefined), was: only(id, state.set[id]), says: `${settingOf(id).label} is back to ${settingOf(id).beneathSays}` });
}
export const allowExpected = () => save({ id: "expects", now: { expects: "allowed" }, was: { expects: state.expects }, says: "Allowed on this machine" });
export const goTo = (page: string, aimed: string | null = null) => put({ page, level: LISTED.find((one) => one.id === page)?.level ?? state.level, words: "", setHere: false, open: true, aimed });

/** What the search finds: settings of the pages drawn here, by their words. */
export function found(s: S): string[] {
  const words = s.words.trim().toLowerCase();
  return SETTINGS.filter((one) => (!s.setHere || isSet(s, one.id)) && (words === "" || [one.label, one.help, one.more, one.key].join(" ").toLowerCase().includes(words))).map((one) => one.id);
}
export const restart = () => put(first());
