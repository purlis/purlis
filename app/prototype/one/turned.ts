// PROTOTYPE (#10909), throwaway: never merged. The person turned the view: another scope of Asks, another workspace, tab or column. What stands there now
// stands there because they asked for it, so it takes an answer at once (70.7). Only what moved by itself waits. Imports nothing.
const SETTLE = 1500, SLIDES = 500, NEAR = 24;
let input = { at: -Infinity, x: -99, y: -99 }, turn = { at: -Infinity, x: -99, y: -99 }, latest = -Infinity;
const came = new Map<string, number>();
addEventListener("pointerdown", (event) => { input = { at: performance.now(), x: event.clientX, y: event.clientY }; }, true);
addEventListener("click", (event) => { if (event.detail > 0) input = { at: performance.now(), x: event.clientX, y: event.clientY }; }, true);
addEventListener("keydown", () => { input = { at: performance.now(), x: -99, y: -99 }; }, true);
const PLANT = new URLSearchParams(location.search).get("plant") === "ownwaits";

/** The view is another one. It counts as the person's own act only right after a press or a key of theirs. */
export function viewTurned() { if (performance.now() - input.at < 200) turn = { ...input, at: performance.now() }; }
/** When each ask came: one that is new waits, whoever turned the view. */
export function asksAre(ids: readonly string[]) {
  const now = performance.now(), had = new Set(came.keys());
  for (const id of ids) if (!had.delete(id)) { came.set(id, now); latest = now; }
  for (const id of had) came.delete(id);
}
/** It began to stand there by the person's own turn of the view: since `at`, as an ask that had come long before it. */
export function byOwnTurn(way: Element, at: number): boolean {
  if (PLANT || at < turn.at - 20 || at > turn.at + SLIDES) return false;
  const id = way.closest<HTMLElement>("[data-ask]")?.dataset.ask, since = id === undefined ? undefined : came.get(id);
  // Something else came meanwhile: then what moved may have moved by itself.
  if (since === undefined || since > turn.at - SETTLE || latest > turn.at - SETTLE) return false;
  // The second half of a double press never lands on an answer that came under it.
  const box = way.getBoundingClientRect();
  return !(turn.x > box.left - NEAR && turn.x < box.right + NEAR && turn.y > box.top - NEAR && turn.y < box.bottom + NEAR);
}
