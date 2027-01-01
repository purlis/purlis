// PROTOTYPE (#10909), throwaway: never merged. What the leaders' research asked for, each as small as it can be:
// back after a while, the next chat that needs you and the way back, your own last words, and "allowed 3 times".
import { riskOf } from "../notices/face";
import { useLayoutEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { openAsks } from "../notices/Hand";
import { Answers, Warn } from "../notices/Card";
import { keyTo } from "../notices/place";
import { grave, inOrder, lasting, put, q, useQ, type Ask, type Ended } from "../notices/queue";
import { askedOf, frontOf, get, openChat, say, set, showEnd, wentWrong, type S } from "../whole/store";
import { Icon, useAll } from "../whole/ui";

// ---- Back after half an hour --------------------------------------------------------------------------
const AWAY = 30 * 60_000;
const clock = (at: number) => new Date(at).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
export const comeBack = (after = 40 * 60_000) => set({ away: { from: Date.now() - after, to: Date.now(), gone: [] } });
/** Counted from the one record, so a line says what the hand and the list say. */
const linesOf = (s: S, asks: readonly Ask[]) => {
  const mine = Object.values(s.chats).filter((one) => one.project === s.project);
  const wrongs = mine.filter((one) => wentWrong(s, one)), reads = mine.filter((one) => one.news);
  const wrong = wrongs.length;
  const wait = asks.filter((one) => one.project === s.project).length;
  const read = reads.length;
  const list = (of: typeof mine, says: string) => { showEnd("left", "chats"); set({ find: { ids: of.map((one) => one.id), says } }); keyTo(() => document.querySelector<HTMLElement>('.w-only-these button')); };
  // One that finished in another workspace says both names and the place, as its line in Log does.
  const far = s.away === null ? [] : s.past.filter((one) => one.chat !== undefined && one.project === s.project && one.at >= s.away!.from);
  return [
    ...far.slice(0, 3).map((one) => ({ id: `far-${one.chat}`, n: 1, says: `${one.says}: ${one.second!.charAt(0).toLowerCase()}${one.second!.slice(1)}`, go: () => openChat(one.chat!) })),
    { id: "wrong", n: wrong, says: `${wrong} went wrong`, go: () => list(wrongs, `${wrong} went wrong`) },
    { id: "wait", n: wait, says: `${wait} ${wait === 1 ? "waits" : "wait"} for you`, go: () => openAsks("project") },
    { id: "read", n: read, says: `${read} to read`, go: () => list(reads, `${read} to read`) },
  ].filter((one) => one.n > 0);
};
/** On top of the Log. It goes when each line was opened, or by its ×. */
export function Away() {
  const s = useAll();
  const all = useQ();
  if (s.away === null) return null;
  const lines = linesOf(s, all.asks);
  if (lines.length === 0) return null;
  const { from, to, gone } = s.away;
  return (
    <section className="one-away" aria-label="While you were away">
      <div><h3>While you were away</h3><span>{clock(from)} to {clock(to)}</span><Icon size="sm" aria-label="Dismiss" icon={<X aria-hidden="true" />} onPress={() => set({ away: null })} /></div>
      {lines.map((one) => <Button key={one.id} variant="link" data-opened={gone.includes(one.id) || undefined} onPress={() => { set({ away: { from, to, gone: [...gone, one.id] } }); one.go(); }}>{one.says}</Button>)}
    </section>
  );
}
export const awayWaits = (s: S) => s.away !== null && linesOf(s, q().asks).some((one) => !s.away!.gone.includes(one.id));

// ---- To the next, and back (⌘K; the app has its own use for ⌥⌘ and the arrows) ------------------------------------------------------------------------
let origin: { chat: string; typed: boolean } | null = null;
const termOf = (id: string) => document.querySelector<HTMLElement>(`[data-pane="${id}"] .n-term textarea`);
export function toNext() {
  const s = get();
  const asks = inOrder(q().asks.filter((one) => one.project === s.project && one.chat !== null)).map((one) => one.chat!);
  const ids = [...new Set([...asks, ...s.order.filter((id) => s.chats[id]?.project === s.project && s.chats[id].news)])];
  if (ids.length === 0) return say("No chat needs you, and none is to read");
  const front = frontOf(s);
  if (front !== undefined && origin === null) origin = { chat: front, typed: document.activeElement?.closest(".n-term") !== null && document.activeElement !== document.body };
  const id = ids[(front === undefined ? -1 : ids.indexOf(front)) + 1] ?? ids[0];
  openChat(id);
  // Its pane, never one of an ask's answers: an Enter that was under way does nothing.
  keyTo(() => document.querySelector<HTMLElement>(`[data-pane="${id}"]`));
}
export function toOrigin() {
  if (origin === null || get().chats[origin.chat] === undefined) return;
  const { chat, typed } = origin;
  origin = null;
  openChat(chat);
  keyTo(() => (typed ? termOf(chat) : document.querySelector<HTMLElement>(`[data-pane="${chat}"]`)));
}
/** After a no: its terminal, where it can be told why. */
export const tellWhy = (id: string) => { openChat(id); keyTo(() => termOf(id)); };
// ---- Your own last words -------------------------------------------------------------------------------------
/** A pane's second line. Where the person wrote to the chat, a press shows what, word for word. */
export function Doing({ id, open, turn, front }: { id: string; open: boolean; turn: () => void; front: boolean }) {
  const chat = useAll().chats[id];
  const says = chat.doing;
  if (askedOf(chat) === null) return <span className="w-doing">{says}</span>;
  return <button type="button" className="w-doing one-doing" aria-expanded={open} aria-label={`${says.replace(/\.$/, "")}. What you wrote last`} tabIndex={front ? 0 : -1} onClick={turn}>{says}</button>;
}
export function LastWords({ id, close }: { id: string; close: () => void }) {
  const asked = askedOf(useAll().chats[id]);
  if (asked === null) return null;
  return (
    <div className="w-peek w-held one-words" role="group" aria-label="What you wrote last" onKeyDown={(event) => { if (event.key === "Escape") { event.stopPropagation(); close(); } }}>
      <div><p>{asked.says}</p><small>You, {asked.when}</small></div>
      <Icon size="sm" aria-label="Close" autoFocus icon={<X aria-hidden="true" />} onPress={close} />
    </div>
  );
}

// ---- A third yes to the same ------------------------------------------------------------------------------------
const FOR_CHAT = "Allow for this chat";
/** Harmless and undoable by nature: a command, with no risk and no second question. */
const routine = (ask: Ask) => ask.kind === "permission" && !ask.risk && !grave(ask) && ask.yes?.again === undefined && riskOf(ask) === undefined && (ask.more ?? []).includes(FOR_CHAT);
/** Only the identical request counts: a test allowed three times says nothing of a deploy (180). */
const kindOf = (ask: Ask) => ask.command ?? "";
export const timesAllowed = (ask: Ask, ended: readonly Ended[]) =>
  routine(ask) ? ended.filter((one) => one.how === "answered" && one.ask.chat === ask.chat && routine(one.ask) && kindOf(one.ask) === kindOf(ask) && /^Allowed/.test(one.says)).length : 0;
/** Its number is fixed as long as the card is under a hand or has the keyboard: what comes later is not covered. */
export function Often({ ask, others }: { ask: Ask; others: readonly Ask[] }) {
  const n = timesAllowed(ask, useQ().ended);
  const line = useRef<HTMLParagraphElement>(null);
  const latest = useRef(others);
  latest.current = others;
  const [kept, setKept] = useState<{ n: number; ids: string[] } | null>(null);
  const on = n >= 3, times = useRef(n);
  times.current = n;
  useLayoutEffect(() => {
    const card = line.current?.closest<HTMLElement>("[data-ask]");
    if (!card) return undefined;
    const here = () => card.matches(":hover") || card.contains(document.activeElement);
    const keep = () => setKept((was) => was ?? { n: times.current, ids: latest.current.map((one) => one.id) });
    const free = () => setTimeout(() => { if (!here()) setKept(null); });
    if (here()) keep();
    card.addEventListener("pointerenter", keep); card.addEventListener("focusin", keep); card.addEventListener("pointerleave", free); card.addEventListener("focusout", free);
    return () => { card.removeEventListener("pointerenter", keep); card.removeEventListener("focusin", keep); card.removeEventListener("pointerleave", free); card.removeEventListener("focusout", free); };
  }, [on]);
  if (!on) return null;
  const named = kept === null ? others : others.filter((one) => kept.ids.includes(one.id));
  return <p ref={line} className="one-often">Allowed {kept?.n ?? n} times. <Button variant="link" onPress={() => void lasting(ask, FOR_CHAT, named)}>{FOR_CHAT}{named.length > 0 && `, and ${named.length} waiting`}</Button></p>;
}

// ---- New here ---------------------------------------------------------------------------------------------------------
const HOSTS = ["api.example.com", "shop.example.com", "status.example.com"];
/** Known is the very same command. */
const COMMANDS = ["npm test", "npm run test", "npm test -- --coverage"];
const apart = (a: string, b: string) => (a.length !== b.length ? 9 : [...a].filter((one, at) => one !== b[at]).length);
/** The known host this one looks like: one letter is another. */
export const likeOf = (ask: Ask) => { const host = ask.kind === "reach" ? ask.q.split("`")[1] ?? "" : ""; return host === "" || HOSTS.includes(host) ? undefined : HOSTS.find((one) => apart(one, host) === 1); };
const Letters = ({ host, other }: { host: string; other: string }) => <code>{[...host].map((one, at) => (one === other[at] ? one : <mark key={at}>{one}</mark>))}</code>;
/** It opens for the whole project, so it is asked again, with both names one under the other (attack 52, S4). */
export function Alike({ ask, says, cancel }: { ask: Ask; says: string; cancel: () => void }) {
  const box = useRef<HTMLDivElement>(null), host = ask.q.split("`")[1] ?? "", like = likeOf(ask) ?? "";
  useLayoutEffect(() => { box.current?.querySelector<HTMLElement>("[data-cancel]")?.focus(); }, []);
  return (
    <div ref={box} className="n-once">
      <p className="n-again" data-heard="" role="status">Open this host for everyone in the project, until you take it back in Settings? It is not the one you know.</p>
      <dl className="n-alike" data-heard=""><div><dt>This one</dt><dd><Letters host={host} other={like} /></dd></div><div><dt>You know</dt><dd><Letters host={like} other={host} /></dd></div></dl>
      <Answers ask={ask}>
        <Button data-yes="" onPress={() => void lasting(ask, says)}>Allow for everyone</Button>
        <Button data-cancel="" onPress={cancel}>Cancel</Button>
      </Answers>
    </div>
  );
}
/** The same card for a test and for a deploy looks harmless twice: what was never allowed here says so. */
export function New({ ask }: { ask: Ask }) {
  const { ended } = useQ();
  const had = ended.filter((one) => one.how === "answered" && one.ask.id !== ask.id && /^Allow/.test(one.says)).map((one) => one.ask);
  if (ask.kind === "reach") {
    const host = ask.q.split("`")[1] ?? "";
    if (HOSTS.includes(host) || had.some((one) => one.q === ask.q)) return null;
    const like = HOSTS.find((one) => apart(one, host) === 1);
    return like ? <p className="n-grave"><Warn /><span>Not <code>{like}</code>, which you know</span></p> : <p className="one-new">First time in this project</p>;
  }
  if (ask.kind !== "permission" || ask.risk || COMMANDS.includes(ask.command ?? "") || had.some((one) => one.command === ask.command)) return null;
  return <p className="one-new">First time in this project</p>;
}

// ---- What a yes led to ------------------------------------------------------------------------------------------------
/** A command that was allowed ends some time later, and the Log says how. */
export function follow() {
  const seen = new Set<string>();
  return () => {
    for (const one of q().ended) {
      if (seen.has(one.ask.id)) continue;
      seen.add(one.ask.id);
      if (one.result || one.how !== "answered" || one.ask.kind !== "permission" || !/^Allow/.test(one.says)) continue;
      setTimeout(() => put((was) => ({ ended: was.ended.map((two) => (two.ask.id === one.ask.id ? { ...two, result: { says: "It finished 6 s later", wrong: false } } : two)) })), 6000);
    }
  };
}
export { AWAY };
