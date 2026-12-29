// PROTOTYPE (#10906), throwaway: never merged. What Settings holds, in memory: a reload starts again.
// A save is a wait, then an answer; the striped bar says how long, and whether it is refused.
import { useSyncExternalStore } from "react";
import { GRANTS, HOSTS, ROWS, SET, SETTINGS, settingOf, type Grant, type Row, type Value } from "./data";

export type Speed = "now" | "slow" | "long" | "refused";
type Save = { id: string; now: Partial<S>; was: Partial<S>; says: string; refusal?: string; undoable?: boolean };
export type S = {
  open: boolean;
  page: string;
  words: string;
  setHere: boolean;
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
  undo: { id: string; back: Partial<S> } | null;
  rows: readonly Row[];
  grants: readonly Grant[];
  hosts: readonly string[];
  expects: "waits" | "allowed" | "not-now";
  devops: "waits" | "allowed" | "refused";
  /** The row a way in from outside points at. */
  aimed: string | null;
  /** Heard by a screen reader. */
  said: string;
  speed: Speed;
};
const first = (): S => ({
  open: true, page: "project.general", words: "", setHere: false, set: { ...SET }, work: {}, refused: {}, typed: {}, again: {}, told: null, undo: null,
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
  put((s) => ({ ...next, work: { ...s.work, [id]: { at: Date.now(), shown: false, long: false } }, refused: without(s.refused, id), again: without(s.again, id), undo: s.undo?.id === id ? null : s.undo }));
  const speed = state.speed;
  const mark = setTimeout(() => live() && put((s) => ({ work: { ...s.work, [id]: { ...s.work[id], shown: true } }, said: "Saving" })), 150);
  const long = setTimeout(() => live() && put((s) => ({ work: { ...s.work, [id]: { ...s.work[id], long: true } }, said: "Still saving" })), 10_000);
  // A mark that showed stays 300 ms, so it is never a flash.
  await new Promise((done) => setTimeout(done, speed === "refused" ? 500 : WAIT[speed]));
  clearTimeout(mark);
  clearTimeout(long);
  if (!live()) return false;
  const why = refusal ?? (speed === "refused" ? "purlis.toml changed on disk while Settings was open, so nothing was saved. Try again: the new file is read now." : undefined);
  if (why !== undefined) {
    const again = refusal === undefined ? { ...s0(), [id]: () => void save(one) } : s0();
    // Refused once: the next try is taken, so the way on can be pressed.
    put((s) => ({ ...was, work: without(s.work, id), refused: { ...s.refused, [id]: why }, again, said: `Not saved. ${why}`, speed: refusal === undefined ? "now" : s.speed }));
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
  put({ ...back, undo: null, said: "Undone" });
}

export const valueOf = (s: S, id: string): Value => s.set[id] ?? settingOf(id).beneath;
export const isSet = (s: S, id: string) => id in s.set;
export function change(id: string, to: Value) {
  const one = settingOf(id);
  const was = { set: state.set };
  if (typeof to === "string" && one.kind === "text") {
    const words = to.trim();
    if (words === String(valueOf(state, id)) && state.refused[id] === undefined) return put((s) => ({ typed: without(s.typed, id) }));
    const refusal = one.refuses?.(words);
    if (refusal !== undefined) {
      put((s) => ({ typed: { ...s.typed, [id]: to } }));
      return void save({ id, now: {}, was: {}, says: "", refusal });
    }
    // Refused by the file and not by its words: what was typed is kept.
    put((s) => ({ typed: { ...s.typed, [id]: words } }));
    const next = words === "" ? without(state.set, id) : { ...state.set, [id]: words };
    return void save({ id, now: { set: next }, was, says: `${one.label} saved` }).then((ok) => ok && put((s) => ({ typed: without(s.typed, id) })));
  }
  const next = to === one.beneath ? without(state.set, id) : { ...state.set, [id]: to };
  void save({ id, now: { set: next }, was, says: `${one.label} saved` });
}
export function reset(id: string) {
  if (!isSet(state, id)) return;
  void save({ id, now: { set: without(state.set, id) }, was: { set: state.set }, says: `${settingOf(id).label} is back to ${settingOf(id).beneathSays}` });
}
export const allowExpected = () => save({ id: "expects", now: { expects: "allowed" }, was: { expects: state.expects }, says: "Allowed on this machine" });
export const goTo = (page: string, aimed: string | null = null) => put({ page, words: "", setHere: false, open: true, aimed });

/** What the search finds: settings of the pages drawn here, by their words. */
export function found(s: S): string[] {
  const words = s.words.trim().toLowerCase();
  return SETTINGS.filter((one) => (!s.setHere || isSet(s, one.id)) && (words === "" || [one.label, one.help, one.more, one.key].join(" ").toLowerCase().includes(words))).map((one) => one.id);
}
export const restart = () => put(first());
