// PROTOTYPE (#10909), throwaway: never merged. A bad day, by two rules.
// Where a chat cannot take your words, the place of its prompt says what happened, what became of the work, and the one next
// step (2606's rule, cases and words: `cases.ts`). The last screen stays above it where the app has one; its head has the state.
// Nothing lies over the text: the line has the prompt's own rows, and where it needs more the screen goes up by whole rows.
// A view or a page with nothing to show says so where its first row would stand: a sign, a line, one button. Being read is not
// said before 300 ms; after 10 s the line says that it is slow.
import { BACK } from "./data";
import { SIGHT } from "../one/times";
import { sized } from "../one/still";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { CircleAlert, CloudOff } from "lucide-react";
import type { Terminal } from "@xterm/xterm";
import { Shape } from "../calm/Shape";
import { Working } from "../calm/Working";
import { Button } from "../../src/ui/button/Button";
import { byPurlis, tell } from "../notices/place";
import { marked, put as putAsks, q, withdraw } from "../notices/queue";
import { terms } from "../notices/Term";
import { answer, dim, sendTo, typeTo } from "../notices/told";
import { askFor } from "./dialogs";
import { CASES, type Act, type Case, type How } from "./cases";
import { closePane, frontOf, get, openChat, panesOf, say, set, split, startChat, tabOf, toTerminal, wsOf, type Bad, heldBack, HELD } from "./store";
import { useAll } from "./ui";

const later = new Map<string, number>();
/** Its program is gone: what is typed stands in a field on its card. A hibernated one wakes by typing. */
const CAN_SEND = (how: How) => how !== "hibernated" && CASES[how].acts.some((one) => one.to === "back" || one.to === "new");
/** A chat comes to rest, or goes on: its head, its tab and its row say one thing. */
export function rest(id: string, how: How | null) {
  clearTimeout(later.get(id));
  set((s) => {
    const { [id]: _, ...others } = s.rest;
    const chat = s.chats[id];
    if (!chat) return {};
    const to = how === null ? { state: "idle" as const, doing: "Idle" } : { state: CASES[how].state, doing: CASES[how].head };
    return { rest: how === null ? others : { ...others, [id]: how }, chats: { ...s.chats, [id]: { ...chat, ...to, held: [] } } };
  });
  // What it still asks stands over that.
  marked(id);
}
/** What goes to it as soon as it is back. */
const outbox = new Map<string, string>();
/** Back to work: the same press for Resume, Reopen, Wake and Try again. What was typed meanwhile stands in its prompt. */
function goOn(id: string, how: How, ms = 2200) {
  if (heldBack(get(), get().chats[id])) return say(HELD);
  const says = CAN_SEND(how) ? get().words[id] : undefined;
  if (says?.trim()) { outbox.set(id, says.trim()); set((s) => { const words = { ...s.words }; delete words[id]; return { words }; }); }
  // A last screen that stands stays until the terminal goes on.
  rest(id, how === "hibernated" ? "waking" : CASES[how].screen ? "resuming" : "restoring");
  later.set(id, window.setTimeout(() => {
    const here = document.activeElement?.closest(`[data-pane="${id}"]`) != null;
    const typed = get().words[id];
    rest(id, null);
    set((s) => { const words = { ...s.words }; delete words[id]; return { words }; });
    const send = outbox.get(id);
    outbox.delete(id);
    if (send) sendTo(id, send);
    if (typed) typeTo(id, typed);
    // "It goes on" only when it does: with words it has something to do, else it waits for them.
    const back = send ? "It is back and goes on with your words" : "It is back and waits for your word";
    if (!send) { answer(id, dim("Back on the same conversation. The turn it was in did not finish.")); set((s) => (s.chats[id]?.state === "idle" ? { chats: { ...s.chats, [id]: { ...s.chats[id], doing: BACK } } } : {})); marked(id); }
    putAsks((was) => ({ said: back, ended: was.ended.map((one) => (one.ask.kind === "stopped" && one.ask.chat === id && one.how === "answered" && !one.lasts && one.says === one.ask.yes?.done ? { ...one, says: back } : one)) }));
    const on = document.activeElement;
    if (frontOf(get()) === id && (here || on === null || on === document.body)) { byPurlis(); toTerminal(); }
  }, ms));
}
/** Resume in the ask is Resume in the pane: one event, one act. */
export const resume = (id: string) => { const how = get().rest[id]; if (how) goOn(id, how); };
/** For the Try menu: `restoring`, `waking`, `link` and `moving` end by themselves, as purlis would end them. */
export function restAs(id: string, how: How) {
  set({ result: null });
  rest(id, how);
  if (how === "restoring" || how === "waking" || how === "resuming" || how === "link" || how === "moving") later.set(id, window.setTimeout(() => rest(id, null), how === "link" ? 12_000 : 4000));
}
/** Every launch: eight chats at once, three of them in sight. One does not start. */
export function eightBack() {
  const s = get();
  const ids = s.order.filter((id) => s.chats[id].project === s.project && s.chats[id].ws === wsOf(s) && s.chats[id].state !== "needs" && s.chats[id].from === undefined).slice(0, 8);
  ids.slice().reverse().forEach((id) => openChat(id));
  if (panesOf(tabOf(get())!.tree).length === 1) { split(ids[0], "row", ids[1]); split(ids[1], "column", ids[2]); }
  set({ result: null });
  ids.forEach((id, at) => { rest(id, "restoring"); later.set(id, window.setTimeout(() => rest(id, at === 2 ? "not-back" : null), 2600 + at * 700)); });
}

const SETTLE = SIGHT;
/** A place that was drawn or moved under 1.5 s ago takes no press: it was meant for what stood there. */
function useSettled() {
  const box = useRef<HTMLDivElement>(null);
  const last = useRef({ x: 0, y: 0, at: performance.now() });
  const look = () => {
    const now = box.current?.getBoundingClientRect();
    if (now && (Math.abs(now.x - last.current.x) > 2 || Math.abs(now.y - last.current.y) > 2)) last.current = { x: now.x, y: now.y, at: performance.now() };
  };
  useLayoutEffect(look);
  useEffect(() => { const timer = setInterval(look, 100); return () => clearInterval(timer); }, []);
  const settled = (on: Element, act: () => void) => {
    look();
    if (performance.now() - last.current.at >= SETTLE) return act();
    const at = on.getBoundingClientRect();
    tell("Not counted. This has just come here", at.left + at.width / 2, at.top);
  };
  return { box, settled };
}
/** What happened, what became of the work, and what to press. Without a press it is plain words, with no box. */
function Line({ of, typed, sends, write, onAct }: { of: Pick<Case, "says" | "then" | "acts" | "grave"> & { state?: Case["state"] }; typed?: string; /** What goes to it when it is back. */ sends?: string; /** Its words can be sent from here. */ write?: (words: string | undefined) => void; onAct: (act: Act) => void }) {
  const field = useRef<HTMLTextAreaElement>(null);
  const writes = write !== undefined && typed !== undefined;
  useLayoutEffect(() => {
    const el = field.current;
    if (!el || !el.closest(".w-prompt")?.parentElement?.contains(document.activeElement)) return;
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
  }, [writes]);
  const goes = of.acts.find((one) => one.to === "back" || one.to === "new");
  const { box, settled } = useSettled();
  const [busy, setBusy] = useState(false);
  const press = (act: Act, on: Element) => settled(on, () => {
    if (busy) return;
    if (act.to !== "try") return onAct(act);
    setBusy(true);
    setTimeout(() => { setBusy(false); onAct(act); }, 1400);
  });
  return (
    <div ref={box} className="w-rests" data-box={of.acts.length > 0 ? "" : undefined} role="group" aria-label={of.says}>
      <div className="w-rests-says" role="status">
        <b>{of.grave && of.state && <Shape state={of.state} alone />}{of.says}</b>
        <span>{of.then}</span>
        {typed && !writes && <span>Kept for its prompt: <q>{typed}</q></span>}
        {sends && <span>Goes to it when it is back: <q>{sends}</q></span>}
      </div>
      {writes && <div className="n-reply w-rests-reply"><textarea ref={field} aria-label="Your words to this chat" rows={2} value={typed} onChange={(event) => write(event.target.value)}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); if (typed.trim() && goes) onAct(goes); }
          if (event.key === "Escape") { event.preventDefault(); if (!typed.trim()) write(undefined); toTerminal(); }
        }} /></div>}
      {of.acts.length > 0 && <div className="w-rests-acts">{of.acts.map((act, at) => <Button key={act.to} size="sm" variant={at === 0 ? (writes && typed.trim() ? "primary" : "secondary") : "ghost"} aria-busy={busy && act.to === "try"} onPress={(event) => press(act, event.target)}>{busy && act.to === "try" ? "Trying…" : act === goes && writes && typed.trim() ? `${act.says} and send` : act.says}</Button>)}</div>}
    </div>
  );
}

/** The first row of the prompt: the rule over it, or the row the cursor is on. */
function promptRow(term: Terminal) {
  const now = term.buffer.active;
  let row = now.baseY + now.cursorY;
  for (let up = 1; up <= 5; up += 1) if (/^\s*[─╭]{8,}|^\s*╭─/.test(now.getLine(row - up)?.translateToString(true) ?? "")) { row -= up; break; }
  return row - now.viewportY;
}
/** A finished turn is no ended chat: its program is there and takes words. Only `rest` says that a program is gone (157a). */
export const howOf = (s: ReturnType<typeof get>, id: string): How | undefined => s.rest[id] ?? (s.chats[id].state === "hibernated" ? "hibernated" : undefined);
const stoodAt = new Map<string, { size: string; top: string; start: string; lift: number }>();
/** It lies on the prompt's rows and on those below, or on the whole box where the app has no last screen. */
export function Resting({ id }: { id: string }) {
  const s = useAll();
  const how = howOf(s, id);
  const it = how && CASES[how];
  const cover = useRef<HTMLDivElement>(null);
  const [late, setLate] = useState(false);
  const plain = it !== undefined && it.acts.length === 0;
  // purlis does it by itself: nothing for the first 300 ms, since most are back by then.
  useEffect(() => { setLate(false); const at = setTimeout(() => setLate(true), 300); return () => clearTimeout(at); }, [plain]);
  const up = it !== undefined && (!plain || late);
  useLayoutEffect(() => {
    const term = terms.get(id), on = cover.current, box = on?.parentElement;
    if (!term || !it || !on || !box) return undefined;
    term.options.disableStdin = true;
    let lift = 0;
    // Where it stood last in a box of this size, else out of sight until the terminal has its words: never at a place in between.
    const size0 = `${box.clientWidth}x${box.clientHeight}`, had = stoodAt.get(id);
    if (had?.size === size0) { on.style.insetBlockStart = had.top; on.style.paddingInlineStart = had.start; if (had.lift) { lift = had.lift; box.style.setProperty("--lift", `${-lift}px`); } }
    // Until the terminal has stood still for a moment it stays where it stood last, or out of sight the first time.
    if (had?.size !== size0) on.style.opacity = "0";
    let calm = 0, ready = false;
    const place = () => {
      if (ready) return put();
      clearTimeout(calm);
      calm = window.setTimeout(() => { ready = true; put(); on.style.opacity = ""; }, 80);
    };
    const put = () => {

      const grid = term.element?.querySelector(".xterm-screen")?.getBoundingClientRect(), all = box.getBoundingClientRect();
      if (!grid?.height) return;
      const high = grid.height / term.rows, from = grid.top + lift - all.top;
      on.style.paddingInlineStart = `${grid.left - all.left + 12}px`;
      if (!it.screen) { on.style.insetBlockStart = "0px"; on.style.paddingBlockStart = `${from}px`; return; }
      const top = from + promptRow(term) * high;
      const need = (on.firstElementChild as HTMLElement | null)?.offsetHeight ?? 0;
      const lack = Math.min(top, top + need + 12 - all.height);
      const next = term.buffer.active.viewportY < term.buffer.active.baseY || lack <= 0 ? 0 : Math.ceil(lack / high) * high;
      if (next !== lift) { lift = next; box.style.setProperty("--lift", `${-lift}px`); }
      on.style.insetBlockStart = `${top - lift}px`;
      stoodAt.set(id, { size: `${box.clientWidth}x${box.clientHeight}`, top: on.style.insetBlockStart, start: on.style.paddingInlineStart, lift });
    };
    // A case without a screen of its own depends on no word of the terminal: it is there in the first picture.
    if (!it.screen && term.element?.querySelector(".xterm-screen")?.getBoundingClientRect().height) { ready = true; on.style.opacity = ""; }
    place();
    const size = sized(place);
    size.observe(box);
    if (on.firstElementChild) size.observe(on.firstElementChild);
    const seen = [term.onResize(place), term.onScroll(place), term.onRender(place)];
    return () => { clearTimeout(calm); size.disconnect(); seen.forEach((one) => one.dispose()); box.style.removeProperty("--lift"); term.options.disableStdin = false; };
  }, [id, it, up]);
  // The terminal keeps the keyboard and takes no words: Tab goes on to the answer, and typing on a hibernated chat wakes it.
  useEffect(() => {
    const box = cover.current?.parentElement;
    if (!box || !how) return undefined;
    const key = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || !(event.target as Element).closest(".n-term")) return;
      const composes = event.key === "Dead" || event.key === "Process";
      if (event.key !== "Tab" && event.key.length !== 1 && !composes && !["Enter", "Backspace"].includes(event.key)) return;
      event.stopPropagation();
      if (event.key === "Tab") return;
      event.preventDefault();
      const has = get().words[id] ?? "";
      if (event.key === "Enter") { if (has.trim() && CAN_SEND(how)) goOn(id, how); return; }
      if (event.key === "Backspace") { if (has) keep(has.slice(0, -1)); return; }
      keep(has + (composes ? "" : event.key));
      if (how === "hibernated") goOn(id, how);
    };
    /** Typed or pasted, in any state: it is kept, and it is in sight. */
    const keep = (words: string) => set((was) => ({ words: { ...was.words, [id]: words } }));
    const paste = (event: ClipboardEvent) => {
      if (!(event.target as Element).closest(".n-term")) return;
      event.stopPropagation(); event.preventDefault();
      keep((get().words[id] ?? "") + (event.clipboardData?.getData("text/plain") ?? ""));
      if (how === "hibernated") goOn(id, how);
    };
    box.addEventListener("keydown", key, true);
    box.addEventListener("paste", paste, true);
    return () => { box.removeEventListener("keydown", key, true); box.removeEventListener("paste", paste, true); };
  }, [id, how]);
  if (!it) return null;
  const act = ({ to }: Act) => {
    if (to === "back") { withdraw(q().asks.filter((one) => one.kind === "stopped" && one.chat === id).map((one) => one.id), "elsewhere"); goOn(id, how); toTerminal(); }
    else if (to === "clear") { if (s.rest[id]) rest(id, "ended"); closePane(id); }
    else if (to === "new") {
      const says = get().words[id]?.trim();
      startChat();
      const made = frontOf(get());
      if (says && made && made !== id) { set((was) => { const words = { ...was.words }; delete words[id]; return { words }; }); sendTo(made, says); }
    }
    else if (to === "try") say("build-box did not answer. purlis goes on trying");
    else if (to === "show") { rest(id, null); toTerminal(); }
    else putAsks({ settings: "page" });
  };
  return <div ref={cover} className="w-prompt" data-screen={it.screen || undefined}>{up && <Line key={how} of={it} typed={s.words[id]} sends={outbox.get(id)} write={CAN_SEND(how!) ? (words) => set((was) => { const { [id]: _, ...others } = was.words; return { words: words === undefined ? others : { ...others, [id]: words } }; }) : undefined} onAct={act} />}</div>;
}
/** The same line one step up: the split, or the whole window, could not be drawn. */
export function Broke({ what }: { what: "split" | "window" }) {
  const of = { says: `purlis could not draw this ${what === "split" ? "tab's split" : "window"}`, then: "The chats in it go on.", acts: [{ says: "Show it again", to: "show" as const }] };
  return <div className="w-broke" data-what={what}><Line of={of} onAct={() => { set({ broke: null }); toTerminal(); }} /></div>;
}

const WORDS: Record<string, { name: string; empty: string; add: string }> = {
  memory: { name: "memory", empty: "No memory yet. What a chat learns stands here.", add: "Add a memory" },
  repos: { name: "repos", empty: "No repo yet. Chats need one to change code.", add: "Add a repo" },
  page: { name: "the page", empty: "Nothing in this file.", add: "Edit" },
};
/** In place of a view's rows, or of a page. */
export function Nothing({ of, bad }: { of: keyof typeof WORDS; bad: Bad }) {
  const [, again] = useState(0);
  const age = Date.now() - bad.at;
  useEffect(() => {
    if (bad.how !== "reading") return undefined;
    const all = [300, 10_000].filter((at) => at > age).map((at) => setTimeout(() => again((n) => n + 1), at - age + 10));
    return () => all.forEach(clearTimeout);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bad]);
  const { name, empty, add } = WORDS[of];
  const go = () => (bad.how === "empty" && of === "repos" ? askFor({ is: "repo" }) : set({ bad: null }));
  if (bad.how === "reading") return age < 300 ? null : (
    <div className="w-nothing" role="status" data-after={Date.now() - bad.at}><Working alone /><p>{age < 10_000 ? `Reading ${name}…` : `Still reading ${name}. It is slower than usual.`}</p>{age >= 10_000 && <Button size="sm" onPress={go}>Try again</Button>}</div>
  );
  if (bad.how === "empty") return <div className="w-nothing"><p>{empty}</p><Button size="sm" onPress={go}>{add}</Button></div>;
  if (bad.how === "offline") return <div className="w-nothing" role="status"><CloudOff aria-hidden="true" /><p>No network. purlis tries again by itself.</p><Button size="sm" onPress={go}>Try now</Button></div>;
  return <div className="w-nothing" data-wrong="" role="alert"><CircleAlert aria-hidden="true" /><p>{`Could not read ${name}: a file is not valid.`}</p><Button size="sm" onPress={go}>Try again</Button></div>;
}
