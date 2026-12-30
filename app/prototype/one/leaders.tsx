// PROTOTYPE (#10909), throwaway: never merged. What the leaders' research asked for, each as small as it can be:
// back after a while, the next chat that needs you and the way back, your own last words, and "allowed 3 times".
import { useEffect } from "react";
import { X } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { openAsks } from "../notices/Hand";
import { Warn } from "../notices/Card";
import { keyTo } from "../notices/place";
import { inOrder, lasting, put, q, useQ, type Ask, type Ended } from "../notices/queue";
import { askedOf, frontOf, get, handled, openChat, say, set, wentWrong, type S } from "../whole/store";
import { Icon, useAll } from "../whole/ui";

// ---- Back after half an hour --------------------------------------------------------------------------
const AWAY = 30 * 60_000;
const clock = (at: number) => new Date(at).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
export const comeBack = (after = 40 * 60_000) => set({ away: { from: Date.now() - after, to: Date.now(), gone: [] } });
/** Counted from the one record, so a line says what the hand and the list say. */
const linesOf = (s: S, asks: readonly Ask[]) => {
  const mine = Object.values(s.chats).filter((one) => one.project === s.project);
  const wrong = mine.filter((one) => wentWrong(s, one)).length;
  const wait = asks.filter((one) => one.project === s.project).length;
  const read = mine.filter((one) => one.news).length;
  return [
    { id: "wrong", n: wrong, says: `${wrong} went wrong`, go: () => set({ find: { only: "wrong" } }) },
    { id: "wait", n: wait, says: `${wait} ${wait === 1 ? "waits" : "wait"} for you`, go: () => openAsks("project") },
    { id: "read", n: read, says: `${read} to read`, go: () => set({ find: { only: "news" } }) },
  ].filter((one) => one.n > 0 && !s.away?.gone.includes(one.id));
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
      {lines.map((one) => <Button key={one.id} variant="link" onPress={() => { set({ away: { from, to, gone: [...gone, one.id] } }); one.go(); }}>{one.says}</Button>)}
    </section>
  );
}
export const awayWaits = (s: S) => s.away !== null && linesOf(s, q().asks).length > 0;

// ---- One key to the next, one back ------------------------------------------------------------------------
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
export function useLeaderKeys() {
  useEffect(() => {
    const down = (event: KeyboardEvent) => {
      const command = event.metaKey || event.ctrlKey;
      if (command && event.altKey && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
        event.preventDefault(); event.stopImmediatePropagation();
        return event.key === "ArrowDown" ? toNext() : toOrigin();
      }
      if (command && event.shiftKey && !event.altKey && event.key.toLowerCase() === "d") {
        event.preventDefault(); event.stopImmediatePropagation();
        const row = (event.target as Element).closest?.<HTMLElement>('[data-view="chats"] [data-row]')?.dataset.row;
        const id = row ?? frontOf(get());
        if (id !== undefined) handled(id);
      }
      return undefined;
    };
    addEventListener("keydown", down, true);
    return () => removeEventListener("keydown", down, true);
  }, []);
}

// ---- Your own last words -------------------------------------------------------------------------------------
/** A pane's second line. Where the person wrote to the chat, a press shows what, word for word. */
export function Doing({ id, open, turn, front }: { id: string; open: boolean; turn: () => void; front: boolean }) {
  const chat = useAll().chats[id];
  if (askedOf(chat) === null) return <span className="w-doing">{chat.doing}</span>;
  return <button type="button" className="w-doing one-doing" aria-expanded={open} aria-label={`${chat.doing}. What you wrote last`} tabIndex={front ? 0 : -1} onClick={turn}>{chat.doing}</button>;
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
const routine = (ask: Ask) => ask.kind === "permission" && !ask.risk && !ask.heavy && ask.yes?.again === undefined && (ask.more ?? []).includes(FOR_CHAT);
const kindOf = (ask: Ask) => (ask.command ?? "").split(" ").slice(0, 2).join(" ");
export const timesAllowed = (ask: Ask, ended: readonly Ended[]) =>
  routine(ask) ? ended.filter((one) => one.how === "answered" && one.ask.chat === ask.chat && routine(one.ask) && kindOf(one.ask) === kindOf(ask) && /^Allowed/.test(one.says)).length : 0;
export function Often({ ask, others }: { ask: Ask; others: readonly Ask[] }) {
  const n = timesAllowed(ask, useQ().ended);
  if (n < 3) return null;
  return <p className="one-often">Allowed {n} times. <Button variant="link" onPress={() => void lasting(ask, FOR_CHAT, others)}>{FOR_CHAT}{others.length > 0 && `, and ${others.length} waiting`}</Button></p>;
}

// ---- New here ---------------------------------------------------------------------------------------------------------
const HOSTS = ["api.example.com", "shop.example.com", "status.example.com"];
const COMMANDS = [/^npm (run )?test\b/];
const apart = (a: string, b: string) => (a.length !== b.length ? 9 : [...a].filter((one, at) => one !== b[at]).length);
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
  if (ask.kind !== "permission" || ask.risk || COMMANDS.some((one) => one.test(ask.command ?? "") && !/[\n;&|]/.test(ask.command ?? "")) || had.some((one) => one.command === ask.command)) return null;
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
