// PROTOTYPE (#10909), throwaway: never merged. Two things under Try that stand over the window: the keys while ⌘ is held, and the one
// notification of an absence. Drawn by hand, for no part of purlis draws either yet.
import { KEYLIST } from "./keylist";
import { HELD } from "./times";
import { get } from "../whole/store";
import { q } from "../notices/queue";

const put = (className: string, says: string, at: Partial<CSSStyleDeclaration>) => { const one = document.createElement("div"); one.className = className; one.textContent = says; Object.assign(one.style, at); document.body.append(one); return one; };
let timer = 0, on = false;
const away = () => { clearTimeout(timer); document.querySelectorAll(".one-key").forEach((one) => one.remove()); };
function show() {
  for (const { on: css, key } of KEYLIST.filter((one) => one.on).slice(0, 8)) {
    const it = [...document.querySelectorAll<HTMLElement>(css!)].find((one) => one.checkVisibility() && one.getBoundingClientRect().width > 0);
    if (!it || document.querySelectorAll(".one-key").length === 7) continue;
    const at = it.getBoundingClientRect(), left = at.left > innerWidth / 2;
    // Beside the thing on the rails, under it elsewhere: never over it.
    if (it.dataset.viewIcon || at.left < 48) put("one-key", key, { top: `${at.top + at.height / 2 - 10}px`, ...(left ? { right: `${innerWidth - at.left + 4}px` } : { left: `${at.right + 4}px` }) });
    else put("one-key", key, { top: `${at.bottom + 4}px`, left: `${Math.min(at.left, innerWidth - 60)}px` });
  }
}
const down = (event: KeyboardEvent) => { away(); if (event.key === "Meta" && !event.repeat && !event.shiftKey && !event.altKey && !event.ctrlKey) timer = window.setTimeout(show, HELD); };
/** On and off. Any other key, letting go or leaving the window takes them away. */
export function holdCommand() {
  on = !on; away();
  const turn = on ? addEventListener : removeEventListener;
  turn("keydown", down as EventListener, true); turn("keyup", away, true); turn("blur", away); turn("pointerdown", away, true);
  return on;
}
let one = false;
/** Numbers only, and one for each absence: a second thing that happens changes its number, and brings no second one. */
export function notifyAway() {
  const says = () => { const s = get(), asks = q().asks.length, done = Object.values(s.chats).filter((chat) => chat.state === "ended" && chat.news).length; return `${asks} ${asks === 1 ? "asks" : "ask"} you something, ${done} finished`; };
  if (one) return;
  one = true;
  const card = put("one-note", "", {}), body = document.createElement("span");
  card.append(Object.assign(document.createElement("b"), { textContent: "purlis" }), body); body.textContent = says();
  card.setAttribute("role", "status");
  const again = setInterval(() => { body.textContent = says(); }, 500);
  setTimeout(() => { clearInterval(again); card.remove(); one = false; }, 9000);
}
