// PROTOTYPE (#10909), throwaway: never merged. Every dialog by keys alone (attack 40): what scrolls in it is a stop of Tab and is turned by the
// keys from any of its buttons, and Return in a field counts only once the form has stood there as long as a question does.
import { useEffect } from "react";
import { tellAt } from "../notices/place";
import { SIGHT } from "./times";

const DIALOG = '[role="dialog"], [role="alertdialog"]';
const TURNS: Record<string, (box: Element) => number> = { PageDown: (one) => one.clientHeight - 32, PageUp: (one) => 32 - one.clientHeight, End: (one) => one.scrollHeight, Home: (one) => -one.scrollHeight, ArrowDown: () => 40, ArrowUp: () => -40 };
const scrollers = (dialog: Element) => [...dialog.querySelectorAll<HTMLElement>("*")].filter((one) => one.scrollHeight > one.clientHeight + 2 && !one.matches("textarea, input") && /auto|scroll/.test(getComputedStyle(one).overflowY));
const top = () => [...document.querySelectorAll<HTMLElement>(DIALOG)].filter((one) => !one.matches(".w-palette")).at(-1);

export function ByKeys() {
  useEffect(() => {
    const since = new WeakMap<Element, number>(), ours = new Set<HTMLElement>();
    const look = () => {
      const dialog = top();
      if (!dialog) return;
      if (!since.has(dialog)) since.set(dialog, performance.now());
      const now = scrollers(dialog);
      for (const one of now) if (one.tabIndex < 0 && !one.querySelector('[role="listbox"], [role="grid"]')) { one.tabIndex = 0; one.role ??= "group"; one.ariaLabel ??= dialog.querySelector("h2")?.textContent ?? "More"; ours.add(one); }
      // It fits again: no stop that does nothing.
      for (const one of ours) if (!now.includes(one)) { if (one !== document.activeElement) { one.removeAttribute("tabindex"); ours.delete(one); } }
    };
    const seen = new MutationObserver(look);
    seen.observe(document.body, { childList: true, subtree: true });
    addEventListener("resize", look);
    // The ring of a page is for a hand on the keys: a page that was opened by a press has the keyboard and says nothing of it.
    const press = () => document.documentElement.removeAttribute("data-keys");
    addEventListener("pointerdown", press, true);
    const key = (event: KeyboardEvent) => {
      if (["Tab", "F6", "Enter"].includes(event.key) || event.key.startsWith("Arrow")) document.documentElement.setAttribute("data-keys", "");
      const on = event.target as HTMLElement, dialog = on.closest?.(DIALOG);
      if (!dialog || dialog !== top() || event.metaKey || event.ctrlKey || event.altKey) return;
      look();
      if (event.key === "Enter" && on.matches('input:not([type="radio"], [type="checkbox"]), [data-variant="primary"]') && dialog.querySelector("input, textarea") && performance.now() - since.get(dialog)! < SIGHT) {
        event.preventDefault(); event.stopPropagation();
        return tellAt("Not counted. It came just now. Press again", on);
      }
      const turn = TURNS[event.key];
      if (!turn || event.shiftKey || event.defaultPrevented || on.closest('input, textarea, [role="radiogroup"], [role="grid"], [role="listbox"], [role="tablist"], select, [aria-haspopup]')) return;
      const all = scrollers(dialog), down = event.key === "PageDown" || event.key === "End" || event.key === "ArrowDown", goes = (one: Element) => (down ? one.scrollTop + one.clientHeight < one.scrollHeight - 2 : one.scrollTop > 1);
      const box = [all.find((one) => one === on), ...all.filter((one) => one !== on && one.contains(on)).reverse(), ...all].find((one) => one !== undefined && goes(one));
      if (!box) return;
      event.preventDefault();
      box.scrollBy({ top: turn(box) });
    };
    addEventListener("keydown", key, true);
    return () => { seen.disconnect(); removeEventListener("resize", look); removeEventListener("pointerdown", press, true); removeEventListener("keydown", key, true); };
  }, []);
  return null;
}
