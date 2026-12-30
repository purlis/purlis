// PROTOTYPE (#10909), throwaway: never merged. A second line in a row of Chats, only while there is something to
// say. `CalmTree` takes no second line, so this lays one into the row it drew; in the joined page it is a field
// of `Node` (README.md, "Lines of others").
import { useEffect } from "react";
import { say } from "../whole/store";
import { useMine } from "./world";

export function useSecondLines() {
  const { second } = useMine();
  useEffect(() => {
    const lay = () => {
      for (const row of document.querySelectorAll<HTMLElement>('.w-view[data-view="chats"] [data-row]')) {
        const has = second[row.dataset.row!];
        const old = row.querySelector<HTMLElement>(":scope .p-second");
        if (!has) { old?.remove(); delete row.dataset.two; continue; }
        if (old) continue;
        const line = document.createElement("span");
        line.className = "p-second";
        line.append(has.says);
        if (has.grave) line.dataset.grave = "";
        if (has.act) {
          const to = document.createElement("button");
          to.type = "button";
          to.textContent = has.act;
          to.tabIndex = -1;
          to.addEventListener("pointerdown", (event) => event.stopPropagation());
          to.addEventListener("click", (event) => { event.stopPropagation(); say("Settings, Project, Dispatch opens there"); });
          line.append(" ", to);
        }
        row.dataset.two = "";
        line.style.insetInlineStart = `${row.querySelector<HTMLElement>('[data-part="label"]')?.offsetLeft ?? 0}px`;
        (row.querySelector('[role="gridcell"]') ?? row).append(line);
      }
    };
    lay();
    const seen = new MutationObserver(lay);
    seen.observe(document.body, { childList: true, subtree: true });
    return () => seen.disconnect();
  }, [second]);
}
