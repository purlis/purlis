// PROTOTYPE (#10905), throwaway: never merged. What the second round adds: one card for a chat,
// Stop's own shape, the front pane's bell, the icons a narrow window folds panes into, and what
// the hand says when it is pointed at.
import { turnOf, usedSays } from "./moves";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Bell, X } from "lucide-react";
import { Mark } from "../calm/parts";
import { SAID } from "../calm/Shape";
import { Button } from "../../src/ui/button/Button";
import { gaugeOf, isCold, startedAt, worksOn } from "./data";
import { asksOf, focusPane, get, set, waitingIn } from "./store";
import type { Laid } from "./fold";
import { Icon, useAll, useLook } from "./ui";

/** Stop: a full disc with a square cut out of it. Nothing that lays out panes is round or full. */
export const StopShape = () => (
  <svg viewBox="0 0 16 16" aria-hidden="true" className="w-stop">
    <path fillRule="evenodd" d="M8 1.25a6.75 6.75 0 1 0 0 13.5a6.75 6.75 0 0 0 0-13.5zM6.1 5.5h3.8a.6.6 0 0 1 .6.6v3.8a.6.6 0 0 1-.6.6H6.1a.6.6 0 0 1-.6-.6V6.1a.6.6 0 0 1 .6-.6z" fill="currentColor" stroke="none" />
  </svg>
);

/** No sandbox: a full shield with a "!" cut out of it. A line with a slash read as a bell that is off. */
export const NoSandbox = () => (
  <svg viewBox="0 0 24 24" aria-hidden="true" className="w-no-sandbox">
    <path fillRule="evenodd" d="M21.5 13c0 5.6-3.9 8.6-8.7 10.3a2 2 0 0 1-1.6 0C6.400 21.600 2.500 18.600 2.500 13V5.500a2 2 0 0 1 2-2c2 0 4.300-1.200 6.100-2.700a2.200 2.200 0 0 1 2.800 0c1.800 1.500 4.100 2.700 6.100 2.700a2 2 0 0 1 2 2zM10.500 6.200v7.600h3V6.200zM10.500 16v3h3v-3z" fill="currentColor" stroke="none" />
  </svg>
);

/** What the hand says: which workspaces wait, by name, and what else is stopped. */
export function HandTip() {
  const s = useAll();
  const all = waitingIn(s);
  const here = asksOf(s, "project");
  const elsewhere = s.asks.length - here.length;
  if (here.length === 0) return <>{elsewhere > 0 ? `Nothing here. ${elsewhere} in other projects` : "Nothing needs you"}</>;
  return (
    <span className="w-hand-tip">
      {all.map(([ws, n]) => <span key={ws}><span>{ws}</span><span>{n}</span></span>)}
      {here.some((one) => one.kind === "save") && <span><span>The save the forge refused</span><span>1</span></span>}
      {elsewhere > 0 && <span className="w-hand-rest"><span>In other projects</span><span>{elsewhere}</span></span>}
      {s.quiet && <span className="w-hand-rest"><span>Quiet is on</span></span>}
    </span>
  );
}
export const handSays = () => {
  const s = get();
  const here = asksOf(s, "project");
  if (here.length === 0) return "Nothing needs you, open Asks";
  // Its name begins with what it shows, so that a person who speaks to the window can say what they see.
  return `${here.length > 9 ? "9+: " : ""}${here.length} need you, open Asks. ${waitingIn(s).map(([ws, n]) => `${ws} ${n}`).join(", ")}${here.some((one) => one.kind === "save") ? ", and the project could not be saved" : ""}`;
};

/** The bell of the pane in front, there only while it holds something. */
export function Held({ id, open, turn }: { id: string; open: boolean; turn: () => void }) {
  const s = useAll();
  const held = s.heard.includes(id) ? [] : (s.chats[id].held ?? []);
  if (held.length === 0) return null;
  return <Icon aria-label={held.length === 1 ? "1 thing to know" : `${held.length} things to know`} aria-expanded={open} icon={<Bell aria-hidden="true" />} onPress={turn} />;
}
export function HeldLines({ id, close }: { id: string; close: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => box.current?.querySelector("button")?.focus(), []);
  return (
    <div ref={box} className="w-peek w-held" role="group" aria-label="To know about this chat" onKeyDown={(event) => { if (event.key === "Escape") { event.stopPropagation(); close(); } }}>
      <div>{(get().chats[id].held ?? []).map((one) => <p key={one}>{one}</p>)}</div>
      <Button size="sm" onPress={() => { set((s) => ({ heard: [...s.heard, id] })); close(); }}>Got it</Button>
      <Icon size="sm" aria-label="Close" icon={<X aria-hidden="true" />} onPress={close} />
    </div>
  );
}

/** The panes a narrow window has no room for, as today: icons that bring them to the front. */
export function FoldRail({ laid }: { laid: Laid & { kind: "fold" } }) {
  const s = useAll();
  const { theme } = useLook();
  return (
    <div className="w-fold" data-as={laid.as} role="group" aria-label="Panes folded away">
      {laid.ids.map((id) => {
        const chat = s.chats[id];
        return (
          <button
            key={id} type="button" className="w-fold-one" data-card={id} aria-label={`${chat.name}, ${SAID[chat.state]}: show this pane`}
            onClick={() => { focusPane(id); requestAnimationFrame(() => document.querySelector<HTMLElement>(".w-pane[data-front] :is(.w-term, .n-term textarea)")?.focus()); }}
          >
            <Mark who={chat.who} state={chat.state} theme={theme} />
            {laid.as === "bar" && <span>{chat.name}</span>}
          </button>
        );
      })}
    </div>
  );
}

const FIRST_REST = 500;
/** A warm list: the next row's card after a short rest, so passing over rows flashes nothing. */
const WARM_REST = 150;
type Shown = { id: string; on: HTMLElement; byKey: boolean };
/** One card for a chat, wherever its name or its mark stands: on a rest of the pointer, or of the
 *  keyboard. It holds what left the rows and the pane's foot. */
export function ChatCards() {
  const [shown, setShown] = useState<Shown | null>(null);
  const now = useRef<Shown | null>(null);
  now.current = shown;
  useEffect(() => {
    let timer = 0;
    let leaving = 0;
    let on: HTMLElement | null = null;
    let warm = 0;
    let shut: HTMLElement | null = null;
    const find = (target: EventTarget | null) => {
      if (!(target instanceof Element) || target.closest(".w-tab-close")) return null;
      const box = target.closest<HTMLElement>("[data-card], .w-view[data-view='chats'] [data-row]");
      return box !== null && get().chats[box.dataset.card ?? box.dataset.row!] !== undefined ? box : null;
    };
    const go = () => { clearTimeout(timer); on = null; if (now.current) { warm = performance.now(); setShown(null); } };
    const wait = (box: HTMLElement, key: boolean) => {
      go();
      on = box;
      const rest = performance.now() - warm < 400 ? WARM_REST : FIRST_REST;
      timer = window.setTimeout(() => box.isConnected && document.querySelector('[role="menu"], [role="dialog"]') === null && setShown({ id: box.dataset.card ?? box.dataset.row!, on: box, byKey: key }), rest);
    };
    const over = (event: PointerEvent) => {
      if (event.pointerType === "touch") return;
      if (event.target instanceof Element && event.target.closest(".w-card")) return clearTimeout(leaving);
      const box = find(event.target);
      // ⋯ has a tooltip of its own. Passing over it keeps the card; resting on it does not.
      clearTimeout(leaving);
      if (event.target instanceof Element && event.target.closest(".calm-more")) {
        if (!now.current || box !== on) go(); else leaving = window.setTimeout(go, 300);
        return;
      }
      if (box === on && box !== null) return;
      if (box !== shut) shut = null;
      if (box === null) { if (on !== null && !now.current?.byKey) go(); return; }
      if (box !== shut) wait(box, false);
    };
    const press = (event: PointerEvent) => { shut = find(event.target); go(); };
    const focus = (event: FocusEvent) => {
      const box = find(event.target);
      if (box !== null && (event.target as Element).matches(":focus-visible")) wait(box, true);
      else if (now.current?.byKey) go();
    };
    const key = (event: KeyboardEvent) => {
      if (event.key === "Escape" && now.current) { event.stopImmediatePropagation(); go(); }
      else if (event.key === "Enter" || event.key === "F10") go();
    };
    const out = () => go();
    addEventListener("pointerover", over); addEventListener("pointerdown", press, true); addEventListener("focusin", focus);
    addEventListener("keydown", key, true); addEventListener("scroll", out, true); document.documentElement.addEventListener("pointerleave", out);
    return () => {
      clearTimeout(timer);
      clearTimeout(leaving);
      removeEventListener("pointerover", over); removeEventListener("pointerdown", press, true); removeEventListener("focusin", focus);
      removeEventListener("keydown", key, true); removeEventListener("scroll", out, true); document.documentElement.removeEventListener("pointerleave", out);
    };
  }, []);
  return shown === null ? null : <Card key={shown.id} id={shown.id} on={shown.on} />;
}
export function Card({ id, on, asked = false }: { id: string; on: HTMLElement; asked?: boolean }) {
  const s = useAll();
  const { theme } = useLook();
  const box = useRef<HTMLDivElement>(null);
  const chat = s.chats[id];
  // Beside a list, so no row is covered; under a tab or a pane's name.
  useLayoutEffect(() => {
    const card = box.current!;
    const from = on.getBoundingClientRect();
    const list = on.closest(".w-view, .w-fold[data-as='rail']")?.getBoundingClientRect();
    const own = card.getBoundingClientRect();
    const put = (name: string, value: number) => card.style.setProperty(name, `${Math.round(value)}px`);
    if (list) {
      const after = list.right + 8 + own.width < innerWidth;
      const left = after ? list.right + 4 : list.left - 4 - own.width;
      const top = Math.max(8, Math.min(from.top - 8, innerHeight - own.height - 8));
      put("left", left); put("top", top);
      put("--bridge-x", after ? from.right - left : own.width); put("--bridge-w", after ? left - from.right : from.left - left - own.width);
      put("--bridge-y", from.top - top); put("--bridge-h", from.height);
    } else {
      const left = Math.max(8, Math.min(from.left, innerWidth - own.width - 8));
      put("left", left); put("top", Math.max(8, Math.min(from.bottom + 6, innerHeight - own.height - 8)));
      put("--bridge-x", from.left - left); put("--bridge-w", from.width); put("--bridge-y", -6); put("--bridge-h", 6);
    }
    const was = on.getAttribute("aria-describedby");
    on.setAttribute("aria-describedby", [was, "w-card"].filter(Boolean).join(" "));
    return () => { if (was === null) on.removeAttribute("aria-describedby"); else on.setAttribute("aria-describedby", was); };
  }, [on]);
  if (chat === undefined) return null;
  const from = chat.from === undefined ? undefined : s.chats[chat.from];
  const gauge = gaugeOf(chat), place = worksOn(chat), turn = turnOf(chat);
  const groups: [string, [string, string][]][] = [
    ["Context", gauge ? [
      ["Full", `${gauge.full}%, ${100 - gauge.full}% left`],
      ["Cache", isCold(gauge) ? `Cold for ${gauge.cold} turns: ${gauge.cache}% of the last turn came from it` : `${gauge.cache}% of the last turn came from it`],
      ["Rebuilt", gauge.rebuilds ? `${gauge.rebuilds === 1 ? "Once" : `${gauge.rebuilds} times`}, ${gauge.again} tokens read again` : "Never"],
    ] : [["Full", "Not known yet"]]],
    ...(turn ? [["This turn", [["Runs for", `${turn.min} min`], ["Used", usedSays(turn)], ...(chat.again ? [["Same step", `${chat.again} times. It may go in a circle`]] : [])]] as [string, [string, string][]]] : []),
    ["Runs on", [["Harness", chat.harness ?? "Claude Code"], ["Model", /codex/i.test(chat.harness ?? "") ? "GPT-5" : "Opus"], ["Persona", chat.who], ["Sandbox", chat.open ? "None. It can reach the whole Mac" : "On"], ["Machine", "This Mac"]]],
    ["Works in", [["Workspace", chat.ws], ...(place ? [["Repo", place[0]], ["Branch", place[1]]] as [string, string][] : []), ["Started", `${startedAt(chat)}, by ${from ? from.name : "you"}`]]],
  ];
  const card = (
    <div ref={box} id="w-card" role={asked ? "group" : "tooltip"} aria-label={asked ? `Details of ${chat.name}` : undefined} className="w-card" data-asked={asked || undefined}>
      <div className="w-card-top">
        <Mark who={chat.who} state={chat.state} theme={theme} />
        <div><b>{chat.name}</b><span>{chat.doing}</span></div>
      </div>
      {groups.map(([title, facts]) => <section key={title}><h3>{title}</h3><dl>{facts.map(([what, says]) => <div key={what}><dt>{what}</dt><dd>{says}</dd></div>)}</dl></section>)}
    </div>
  );
  // Asked for, it is said by the live region it stands in.
  return asked ? card : createPortal(card, document.querySelector(".w-window")!);
}
