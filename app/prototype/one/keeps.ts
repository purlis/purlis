// PROTOTYPE (#10909), throwaway: never merged. Each view and page keeps its own reading place, for each workspace (159, 6 and 17).
// Put back in the frame that draws it. Chats keeps its folds and its place itself.
import { useEffect } from "react";
import { get, wsOf } from "../whole/store";

const at = new Map<string, number>(), known = new WeakMap<Element, string>(), live = new Set<Element>();
function keyOf(one: Element) {
  const pane = one.closest<HTMLElement>(".w-pane[data-page]"), view = one.closest<HTMLElement>("[data-view]");
  const by = `${one.className.split?.(" ").filter((name) => /^(w-|n-|pg-|lp-)/.test(name))[0] ?? one.tagName}`;
  if (pane) return `${pane.dataset.pane}/${by}`;
  if (!view || view.dataset.view === "chats" || !view.closest(".w-side")) return undefined;
  const s = get();
  return `${s.project}/${wsOf(s)}/${view.dataset.view}/${by}`;
}
export function useKeeps() {
  useEffect(() => {
    const root = document.querySelector(".w-window")!;
    const scroll = (event: Event) => {
      const one = event.target;
      if (!(one instanceof HTMLElement)) return;
      const key = keyOf(one);
      if (key === undefined || (known.has(one) && known.get(one) !== key)) return;
      known.set(one, key); live.add(one); at.set(key, one.scrollTop);
    };
    const back = () => {
      for (const one of live) if (!one.isConnected) live.delete(one);
      for (const one of root.querySelectorAll<HTMLElement>(".w-side [data-view]:not([data-view='chats']) :is(.w-scroll, .n-asks), .w-pane[data-page] :is(.w-scroll, .pg-scroll, .pg-body, .cm-scroller)")) {
        const key = keyOf(one);
        if (key === undefined || known.get(one) === key) continue;
        const had = known.has(one);
        known.set(one, key); live.add(one);
        const to = at.get(key);
        if (to !== undefined || had) one.scrollTop = to ?? 0;
      }
    };
    const seen = new MutationObserver(back);
    back(); seen.observe(root, { subtree: true, childList: true });
    root.addEventListener("scroll", scroll, true);
    return () => { seen.disconnect(); root.removeEventListener("scroll", scroll, true); };
  }, []);
}
