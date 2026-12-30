// PROTOTYPE (#10905), throwaway: never merged. What the new selection needs of the window: its switches
// as attributes, whether the keyboard is somewhere else, and the small picture of another pane.
import { useEffect, type ReactNode } from "react";
import { panesOf, type Pane, type Tab } from "./store";
import type { Choices } from "./versions";

export const pickOf = (choices: Choices) => choices.pick === "was" && choices.pitch === "30" && choices.icons === "20" && choices.tight === "no" ? {} : {
  "data-new": choices.pick, "data-pitch": choices.pitch, "data-icons": choices.icons, "data-tight": choices.tight === "yes" || undefined,
};

/** A list is `data-away` while the keyboard is in another part of the window. Chats and Updates open
 *  the pane in front, so while the keyboard is in that pane they are not away. */
export function useAway() {
  useEffect(() => {
    let asked = 0;
    const look = () => {
      asked = 0;
      const part = document.activeElement?.closest(".w-view, .w-pane");
      for (const view of document.querySelectorAll<HTMLElement>(".w-view")) {
        const own = part === view || (part?.matches(".w-pane[data-front]") && ["chats", "updates"].includes(view.dataset.view ?? ""));
        view.toggleAttribute("data-away", part != null && !own);
      }
    };
    const ask = () => { asked ||= requestAnimationFrame(look); };
    addEventListener("focusin", ask);
    addEventListener("focusout", ask);
    const seen = new MutationObserver(ask);
    seen.observe(document.body, { childList: true, subtree: true });
    return () => { cancelAnimationFrame(asked); seen.disconnect(); removeEventListener("focusin", ask); removeEventListener("focusout", ask); };
  }, []);
}

/** The tab's panes in 14 by 12, the one that holds `id` filled. */
export function PanePicture({ tree, id }: { tree: Pane; id: string }) {
  const out: ReactNode[] = [];
  const draw = (one: Pane, x: number, y: number, w: number, h: number) => {
    if (one.kind === "chat") {
      const on = one.id === id;
      out.push(<rect key={one.id} x={x + (on ? 0 : 0.5)} y={y + (on ? 0 : 0.5)} width={Math.max(0, w - (on ? 0 : 1))} height={Math.max(0, h - (on ? 0 : 1))} rx={1.25} fill={on ? "currentColor" : "none"} stroke={on ? "none" : "currentColor"} opacity={on ? 1 : 0.55} />);
      return;
    }
    if (one.dir === "row") { const at = Math.round((w - 1) / 2); draw(one.a, x, y, at, h); draw(one.b, x + at + 1, y, w - at - 1, h); }
    else { const at = Math.round((h - 1) / 2); draw(one.a, x, y, w, at); draw(one.b, x, y + at + 1, w, h - at - 1); }
  };
  draw(tree, 0, 0, 14, 12);
  return <svg viewBox="0 0 14 12" aria-hidden="true">{out}</svg>;
}
export const besideIn = (tab: Tab): Record<string, ReactNode> => Object.fromEntries(
  panesOf(tab.tree).filter((id) => id !== tab.focus).map((id) => [id, <PanePicture key={id} tree={tab.tree} id={id} />]),
);
