// PROTOTYPE (#10913), throwaway: never merged. What each row of a tree draws of the line from
// chat to chat, worked out from the rows' levels alone (0 at the top).
import type { CSSProperties } from "react";

/** At most this many steps are drawn; deeper, the level is only said. */
export const MOST = 3;

export type Line = { drawn: number; pass: boolean[]; leads: boolean };

export function linesOf(levels: readonly number[], most = MOST): Line[] {
  const out: Line[] = new Array(levels.length);
  // From the last row up: does a later row still hang on the line at this step?
  const open = [false, false, false, false, false];
  for (let at = levels.length - 1; at >= 0; at--) {
    const drawn = Math.min(levels[at], most);
    out[at] = { drawn, pass: [0, 1, 2].map((k) => k < drawn && open[k]), leads: drawn < most && open[drawn] };
    for (let k = drawn; k < open.length; k++) open[k] = false;
    if (drawn > 0) open[drawn - 1] = true;
  }
  return out;
}

const vars = (line: Line): Record<string, string> => ({
  "--drawn": String(line.drawn),
  "--leads": line.leads ? "1" : "0",
  ...Object.fromEntries(
    [0, 1, 2].flatMap((k) => [
      [`--pass-${k}`, line.pass[k] ? "1" : "0"],
      [`--in-${k}`, k < line.drawn ? "1" : "0"],
    ]),
  ),
});

/** A row's own style, for a tree drawn from data (`CalmTree`). */
export const lineStyle = (line: Line): CSSProperties => vars(line) as CSSProperties;

/** Keeps the real window's trees drawn, from their `aria-level`, while <html> is calm. A tree
 *  under `[data-calm-own]` draws its own. */
export function watchLines(): void {
  const seen = new WeakMap<Element, string>();
  let asked = false;
  const draw = () => {
    asked = false;
    if (!document.documentElement.hasAttribute("data-calm")) return;
    for (const tree of document.querySelectorAll<HTMLElement>('[data-scope="tree"][data-part="body"]')) {
      if (tree.closest("[data-calm-own]")) continue;
      const rows = [...tree.querySelectorAll<HTMLElement>('[data-scope="tree"][data-part="root"]')];
      // Every tree of the window but Chats has its chevron in front: a tree of files.
      tree.parentElement?.toggleAttribute("data-files", tree.dataset.twist !== "trail" && !tree.closest(".chats-section"));
      const levels = rows.map((row) => Number(row.getAttribute("aria-level") ?? 1) - 1);
      linesOf(levels).forEach((line, at) => {
        const key = JSON.stringify(line);
        if (seen.get(rows[at]) === key) return;
        seen.set(rows[at], key);
        for (const [name, value] of Object.entries(vars(line))) rows[at].style.setProperty(name, value);
        rows[at].toggleAttribute("data-turn", line.drawn > 0);
      });
    }
  };
  const ask = () => {
    if (asked) return;
    asked = true;
    requestAnimationFrame(draw);
  };
  new MutationObserver(ask).observe(document.documentElement, {
    subtree: true,
    childList: true,
    attributes: true,
    attributeFilter: ["aria-level", "data-calm"],
  });
  ask();
}
