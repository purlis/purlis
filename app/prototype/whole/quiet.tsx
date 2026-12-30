// PROTOTYPE (#10905), throwaway: never merged. Nothing opens because the pointer passed or rested: a
// chat's details open when they are asked for, and a cut name is read inside its own row.
import { useEffect, useRef, useState } from "react";
import { get } from "./store";
import { Card } from "./two";

type Shown = { id: string; on: HTMLElement; byKey: boolean; byRest?: boolean };
let open: (next: Shown | null) => void = () => undefined;
let now: Shown | null = null;
/** From a menu, or a press on a persona's square: beside `on`. The same press again closes it. */
export const details = (id: string, on: Element | null) => { if (on instanceof HTMLElement) open(now?.on === on && !now.byRest ? null : { id, on, byKey: false }); };
/** A pointer that rests on the ring: the card goes again when the pointer leaves both; a press on the ring keeps it. */
export const restOn = (id: string, on: HTMLElement) => { if (now === null && on.isConnected && !document.querySelector('[role="menu"], [role="dialog"]')) open({ id, on, byKey: false, byRest: true }); };
/** From a row's menu, once the menu has gone. */
export const detailsOfRow = (id: string) => requestAnimationFrame(() => {
  const on = document.querySelector<HTMLElement>(`.w-view[data-view="chats"] [data-row="${id}"]`);
  if (on) open({ id, on, byKey: true });
});

export function Details() {
  const [shown, setShown] = useState<Shown | null>(null);
  now = shown;
  useEffect(() => {
    open = setShown;
    const chatRow = (on: EventTarget | null) => {
      const row = on instanceof Element ? on.closest<HTMLElement>('.w-view[data-view="chats"] [data-row]') : null;
      return row !== null && get().chats[row.dataset.row!] !== undefined ? row : null;
    };
    const key = (event: KeyboardEvent) => {
      if (event.key === "Escape" && now) { event.preventDefault(); event.stopImmediatePropagation(); return setShown(null); }
      const row = chatRow(event.target);
      // Space on the row itself, never on a button in it.
      if (event.key !== " " || row === null || row !== event.target) return undefined;
      event.preventDefault();
      event.stopImmediatePropagation();
      return setShown(now?.on === row ? null : { id: row.dataset.row!, on: row, byKey: true });
    };
    const focus = (event: FocusEvent) => {
      if (!now || now.on.contains(event.target as Node)) return;
      const row = chatRow(event.target);
      if (now.byKey && row !== null) setShown({ id: row.dataset.row!, on: row, byKey: true });
      else if (!(event.target as Element).closest?.(".w-card")) setShown(null);
    };
    const press = (event: PointerEvent) => { const to = event.target as Element; if (now && !now.on.contains(to) && !to.closest(".w-card")) setShown(null); };
    const away = () => now && setShown(null);
    let leaving = 0;
    const over = (event: PointerEvent) => {
      if (!now?.byRest) return;
      const to = event.target as Element;
      clearTimeout(leaving);
      if (!now.on.contains(to) && !to.closest(".w-card")) leaving = window.setTimeout(() => { if (now?.byRest) setShown(null); }, 200);
    };
    addEventListener("pointerover", over);
    addEventListener("keydown", key, true); addEventListener("focusin", focus); addEventListener("pointerdown", press, true);
    addEventListener("scroll", away, true); addEventListener("resize", away);
    return () => {
      clearTimeout(leaving); removeEventListener("pointerover", over);
      removeEventListener("keydown", key, true); removeEventListener("focusin", focus); removeEventListener("pointerdown", press, true);
      removeEventListener("scroll", away, true); removeEventListener("resize", away);
    };
  }, []);
  // A live region that is always there says the card as it opens; the keyboard stays where it was.
  return <div role="status" className="w-live">{shown && get().chats[shown.id] && <Card key={shown.id} id={shown.id} on={shown.on} asked />}</div>;
}

const REST = 700;
const ROWS = ':is([data-scope="tree"], [data-scope="list"])[data-part="root"], .w-tab, .w-row';
/** After a rest, a cut name written whole on its own line, over what stands after it. It takes no
 *  press, and goes with the pointer in the same frame. */
export function useNames(on_: boolean) {
  const float = useRef<HTMLElement | null>(null);
  useEffect(() => {
    if (!on_) return undefined;
    let timer = 0;
    let on: HTMLElement | null = null;
    const back = () => {
      clearTimeout(timer);
      float.current?.remove();
      float.current = null;
    };
    const whole = () => {
      const row = on;
      if (!row?.isConnected || document.querySelector('[role="menu"], .w-card, .w-scrim')) return;
      const lines = [...row.querySelectorAll<HTMLElement>(".w-first, .w-second, .w-tab-name")];
      const all = (lines.length ? lines : [...row.querySelectorAll<HTMLElement>('[data-part="label"]')]).filter((one) => one.scrollWidth > one.clientWidth + 1);
      if (all.length === 0) return;
      const one = all[0];
      const at = one.getBoundingClientRect();
      const made = document.createElement("div");
      made.className = "w-over";
      made.setAttribute("aria-hidden", "true");
      // Every line of the row that is cut, each on its own.
      made.textContent = all.map((each) => each.textContent).join("\n");
      const look = getComputedStyle(one);
      const column = row.closest<HTMLElement>(".w-side")?.getBoundingClientRect().right ?? innerWidth;
      // It begins on its own line, ends inside its column, and goes on under itself.
      made.style.cssText = `white-space:${all.length > 1 ? "pre-line" : "normal"};left:${at.left - 4}px;top:${at.top - 1}px;max-width:${Math.max(120, column - at.left - 4)}px;font-weight:${look.fontWeight};font-size:${look.fontSize};line-height:${Math.max(16, Math.round(at.height))}px`;
      document.querySelector(".w-window")!.append(made);
      float.current = made;
    };
    const rest = (row: HTMLElement | null) => { back(); on = row; if (row) timer = window.setTimeout(whole, REST); };
    const over = (event: PointerEvent) => { const row = (event.target as Element).closest<HTMLElement>(ROWS); if (row !== on) rest(row); };
    // Not at rest while it still moves; once a name is whole, small moves on its row keep it.
    const move = () => { if (on && !float.current) rest(on); };
    const focus = (event: FocusEvent) => { const row = event.target as HTMLElement; rest(row.matches?.(ROWS) && row.matches(":focus-visible") ? row : null); };
    const gone = () => rest(null);
    addEventListener("pointerover", over); addEventListener("pointermove", move); addEventListener("focusin", focus);
    addEventListener("pointerdown", gone, true); addEventListener("scroll", gone, true); document.documentElement.addEventListener("pointerleave", gone);
    return () => {
      back();
      removeEventListener("pointerover", over); removeEventListener("pointermove", move); removeEventListener("focusin", focus);
      removeEventListener("pointerdown", gone, true); removeEventListener("scroll", gone, true); document.documentElement.removeEventListener("pointerleave", gone);
    };
  }, [on_]);
}
