// PROTOTYPE (#10905), throwaway: never merged. Today's rule for a narrow window (`src/paneFold.ts`,
// #4766), on this window's panes: a split that cannot give both sides their least folds the side
// without the keyboard into icons, and the other takes the room. Nothing is written to the tree.
import { panesOf, type Pane } from "./store";

export type Laid =
  | { kind: "chat"; id: string }
  | { kind: "split"; node: Pane & { kind: "split" }; share: number; a: Laid; b: Laid }
  | { kind: "fold"; as: "rail" | "bar"; first: boolean; ids: string[]; kept: Laid };
export type Least = { width: number; height: number };
/** A column of the terminal is 7.8 wide, a row 17; the rest is the pane's own. */
export const leastOf = (columns: number): Least => ({ width: Math.ceil(columns * 7.8) + 34, height: 8 * 17 + 60 });
export const RAIL = 40;
const GAP = 8;
/** The room the panes have now, as `Work` measured it; no least outside the second round. */
export const space: { room: Least; least: Least | null } = { room: { width: 0, height: 0 }, least: null };
/** The panes that are drawn as panes, not as icons. */
const shownIn = (laid: Laid): string[] => laid.kind === "chat" ? [laid.id] : laid.kind === "fold" ? shownIn(laid.kept) : [...shownIn(laid.a), ...shownIn(laid.b)];
/** Whether `next` would fold away a pane that is in view in `now`: a split may not (round two did). */
export const hides = (now: Pane, focus: string, next: Pane, nextFocus: string) => {
  if (space.least === null) return false;
  const after = shownIn(lay(next, nextFocus, space.room, space.least));
  return shownIn(lay(now, focus, space.room, space.least)).some((id) => !after.includes(id));
};

const along = (node: Pane, dir: "row" | "column", least: Least): number => {
  if (node.kind === "chat") return dir === "row" ? least.width : least.height;
  const a = along(node.a, dir, least), b = along(node.b, dir, least);
  return node.dir === dir ? a + b + GAP : Math.max(a, b);
};
export function lay(node: Pane, focus: string, room: Least, least: Least | null): Laid {
  if (node.kind === "chat") return node;
  if (least === null) return { kind: "split", node, share: node.share, a: lay(node.a, focus, room, null), b: lay(node.b, focus, room, null) };
  const across = node.dir === "row";
  const whole = across ? room.width : room.height;
  const a = along(node.a, node.dir, least), b = along(node.b, node.dir, least);
  const sized = (length: number): Least => (across ? { width: length, height: room.height } : { width: room.width, height: length });
  if (whole >= a + b + GAP) {
    const first = Math.min(Math.max((whole - GAP) * node.share, a), whole - GAP - b);
    return { kind: "split", node, share: first / (whole - GAP), a: lay(node.a, focus, sized(first), least), b: lay(node.b, focus, sized(whole - GAP - first), least) };
  }
  const second = panesOf(node.b).includes(focus) && !panesOf(node.a).includes(focus);
  return {
    kind: "fold", as: across ? "rail" : "bar", first: second, ids: panesOf(second ? node.a : node.b),
    kept: lay(second ? node.b : node.a, focus, sized(whole - RAIL), least),
  };
}
