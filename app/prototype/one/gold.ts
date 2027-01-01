// PROTOTYPE (#10909), throwaway: never merged. The line that answers (attack 41), to be judged under Try: from the chat whose ask is in hand up to
// the chats that wait for its answer, the tree's own line is gold. Answered, it is grey again. Nothing moves, and no sign is added.
import { useEffect } from "react";
import { q } from "../notices/queue";
import { get } from "../whole/store";

const NAMES = ["--line-0", "--line-1", "--line-2", "--line-leads", "--line-turn", "--line-side"], GOLD = "var(--needs-you-base)";
/** The ask under the hand or the keyboard, else the first open card. */
const inHand = () => document.querySelector<HTMLElement>('[data-view="asks"] [data-ask]:is(:hover, :focus-within)') ?? document.querySelector<HTMLElement>('[data-view="asks"] .n-one[data-ask]');
export function GoldLine() {
  useEffect(() => {
    let had = new Map<HTMLElement, Set<string>>();
    const look = () => {
      const now = new Map<HTMLElement, Set<string>>(), add = (row: HTMLElement, name: string) => now.set(row, (now.get(row) ?? new Set()).add(name));
      const ask = document.documentElement.hasAttribute("data-answers") ? q().asks.find((one) => one.id === inHand()?.dataset.ask) : undefined, { chats } = get();
      const rows = ask ? [...document.querySelectorAll<HTMLElement>('[data-view="chats"] [data-row]')] : [], at = (id: string) => rows.findIndex((one) => one.dataset.row === id);
      // As far up as somebody waits for it.
      const over: string[] = [];
      for (let id = ask?.chat ?? undefined; id !== undefined && chats[id]; id = chats[id].from) over.push(id);
      const last = over.reduce((far, id, n) => (n > 0 && chats[id].state === "waiting" ? n : far), 0);
      for (let n = 0; n < last; n += 1) {
        const child = at(over[n]), parent = at(over[n + 1]);
        // Only rows in sight are drawn: an end that is not there lies above or below them, and the line goes on to the edge.
        if (child < 0 && parent < 0) continue;
        const step = child >= 0 ? Number(rows[child].getAttribute("aria-level")) - 2 : Number(rows[parent].getAttribute("aria-level")) - 1;
        if (child >= 0) add(rows[child], "--line-turn");
        if (parent >= 0) add(rows[parent], "--line-leads");
        for (const row of rows.slice(parent + 1, child < 0 ? undefined : child)) { add(row, `--line-${step}`); if (Number(row.getAttribute("aria-level")) === step + 2) add(row, "--line-side"); }
      }
      for (const row of new Set([...had.keys(), ...now.keys()])) for (const name of NAMES) if (now.get(row)?.has(name)) row.style.setProperty(name, GOLD); else if (had.get(row)?.has(name)) row.style.removeProperty(name);
      had = now;
    };
    const timer = setInterval(look, 150);
    return () => clearInterval(timer);
  }, []);
  return null;
}
