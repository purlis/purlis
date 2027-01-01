// PROTOTYPE (#10909), throwaway: never merged. What words do that wait for a turn to end (attack 61): one rule for the field under finished work,
// a remark on a line, and Chat mode. It knows no store and no page: who uses it keeps `waits` beside its words, and asks here what comes next.
export type Waits = /** They go when the turn ends. */ "turn" | /** It ended while the person was writing: they go when the person is done. */ "hand" | /** The person stopped the turn: only a press sends them. */ "stopped";
export const WAITS_SAYS: Record<Waits, string> = { turn: "Goes when its turn ends.", hand: "Waits until you are done.", stopped: "Not sent: you stopped it." };
/** `writing`: the cursor is in these words, or in others that go with them. Words with the cursor in them never go by themselves, and nothing does after a Stop. */
export function waitsNow(was: Waits | undefined, what: "ended" | "stopped" | "done", writing: boolean): Waits | "go" | undefined {
  if (was === undefined || was === "stopped") return was;
  if (what === "stopped") return "stopped";
  if (what === "ended") return writing ? "hand" : "go";
  return was === "hand" && !writing ? "go" : was;
}
/** Return said that these words are done, though the cursor still stands there. The next key or press in the field takes that back. */
const done_ = new WeakSet<Element>();
export const saidDone = (field: Element) => { done_.add(field); };
for (const one of ["input", "keydown", "pointerdown"]) addEventListener(one, (event) => { if (event.target instanceof Element && !["Shift", "Meta", "Control", "Alt"].includes((event as KeyboardEvent).key)) done_.delete(event.target); }, true);
/** The cursor is in a field in there, and the person has not said that its words are done. Another app in front takes it from nobody: the field is still the one that is written in. */
export const writesIn = (box: Element | null | undefined) => { const on = document.activeElement; return !!on && !!box?.contains(on) && on.matches("textarea, input, [contenteditable]") && !done_.has(on); };
/** Tells once the person is done: out of every field in there for as long as it takes to go from one to the next. Gives back how to stop asking. */
export function whenDone(box: () => Element | null | undefined, done: () => void, after = 600) {
  let out = 0;
  const timer = setInterval(() => { if (writesIn(box())) { out = 0; return; } out += 100; if (out >= after) { clearInterval(timer); done(); } }, 100);
  return () => clearInterval(timer);
}
