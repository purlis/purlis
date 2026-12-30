// PROTOTYPE (#10909), throwaway: never merged. A pane on a bad day, by one rule: where a chat cannot take your
// words, the place of its prompt says what happened, what became of the work, and the one next step. Its last
// screen stays above it, still and readable; its head has the state. A chat that can take your words says all in
// its head. Nothing lies over the text: the line has rows of its own, after the last words.
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Button } from "../../src/ui/button/Button";
import { Shape } from "../calm/Shape";
import { tell } from "../notices/place";
import { bits, screenFor, type Bit } from "../whole/data";
import { closePane, keyTo, say, startChat } from "../whole/store";
import { useAll } from "../whole/ui";
import { CASES, goOn, my, put, rest, type Act, type Case, type How } from "./world";

const SETTLE = 1500;
/** A place that was drawn or moved under 1.5 s ago takes no press: it was meant for what stood there. */
export function useSettled() {
  const box = useRef<HTMLDivElement>(null);
  const last = useRef({ x: 0, y: 0, at: performance.now() });
  const look = () => {
    const now = box.current?.getBoundingClientRect();
    if (now && (Math.abs(now.x - last.current.x) > 2 || Math.abs(now.y - last.current.y) > 2)) last.current = { x: now.x, y: now.y, at: performance.now() };
  };
  useLayoutEffect(look);
  useEffect(() => { const timer = setInterval(look, 100); return () => clearInterval(timer); }, []);
  /** Runs `act`, or says why not, beside what was pressed. */
  const settled = (on: Element, act: () => void) => {
    look();
    if (performance.now() - last.current.at >= SETTLE) return act();
    const at = on.getBoundingClientRect();
    tell("Not counted. This has just come here", at.left + at.width / 2, at.top);
  };
  return { box, settled };
}

/** What happened, what became of the work, and what to press. Without a press it is plain words, with no box. */
export function Line({ of, typed, onAct }: { of: Pick<Case, "says" | "then" | "acts" | "grave"> & { state?: Case["state"] }; typed?: string; onAct: (act: Act) => void }) {
  const { box, settled } = useSettled();
  const [busy, setBusy] = useState<string | null>(null);
  const press = (act: Act, on: Element) => settled(on, () => {
    if (busy) return;
    if (act.to !== "try") return onAct(act);
    setBusy(act.to);
    setTimeout(() => { setBusy(null); onAct(act); }, 1400);
  });
  return (
    <div ref={box} className="p-line" data-plain={of.acts.length === 0 || undefined} role="group" aria-label={of.says}>
      <div className="p-line-says" role="status">
        <b>{of.grave && of.state && <Shape state={of.state} alone />}{of.says}</b>
        <span>{of.then}</span>
        {typed && <span>Kept until it wakes: <q>{typed}</q></span>}
      </div>
      {of.acts.length > 0 && (
        <div className="p-line-acts">
          {of.acts.map((act, at) => <Button key={act.to} variant={at === 0 ? "secondary" : "ghost"} aria-busy={busy === act.to} aria-disabled={busy !== null || undefined} onPress={(event) => press(act, event.target)}>{busy === act.to ? "Trying…" : act.says}</Button>)}
        </div>
      )}
    </div>
  );
}

/** A terminal row. */
const ROW = 17;
const INK: Record<string, string> = { red: "var(--terminal-ansi-red)", green: "var(--terminal-ansi-green)", yellow: "var(--terminal-ansi-yellow)", cyan: "var(--terminal-ansi-cyan)" };
const Ink = ({ all }: { all: Bit[] }) => all.map((one, at) => <span key={at} style={{ color: one.colour ? INK[one.colour] : one.faint ? "var(--text-muted)" : undefined, fontWeight: one.bold ? 600 : undefined }}>{one.text}</span>);
/** The last screen as it stood, without its prompt: nobody is there to read one. */
export function Kept({ id, onType, children }: { id: string; onType?: (key: string) => void; children: ReactNode }) {
  const chat = useAll().chats[id];
  const box = useRef<HTMLDivElement>(null);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const page = useMemo(() => bits(screenFor({ ...chat, state: "idle" }).replace(/(\r\n)*(\x1b\[\d+m)*\u2500{20,}[\s\S]*$/, "")), [id]);
  // It stands at its end, where the last words are, whatever the pane's size.
  useLayoutEffect(() => {
    const down = () => {
      const on = box.current;
      if (!on) return;
      // Whole rows only, as a terminal has them: the odd points go above the first one.
      const odd = parseFloat(on.style.marginBlockStart) || 0;
      const next = on.scrollHeight > on.clientHeight + 1 ? (on.clientHeight + odd) % ROW : 0;
      if (Math.abs(next - odd) > 0.5) on.style.marginBlockStart = `${next}px`;
      on.scrollTop = on.scrollHeight;
    };
    down();
    const seen = new ResizeObserver(down);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, [id]);
  const key = (event: KeyboardEvent) => {
    if (!onType || event.metaKey || event.ctrlKey || event.altKey || event.key.length !== 1) return;
    event.preventDefault();
    onType(event.key);
  };
  return (
    <div className="p-rest" data-types={onType !== undefined || undefined}>
      <div ref={box} className="p-kept" role="region" aria-label={`Last screen of ${chat.name}`} tabIndex={0} onKeyDown={key}><pre><Ink all={page} /></pre></div>
      {children}
    </div>
  );
}

export function Resting({ id, how }: { id: string; how: How }) {
  const typed = my().rest[id]?.typed;
  const after = () => keyTo(`[data-pane="${id}"] .p-kept`, `[data-pane="${id}"] .n-term textarea`);
  const act = ({ to }: Act) => {
    if (to === "back") { goOn(id, how); after(); }
    else if (to === "clear") { rest(id, "ended"); closePane(id); }
    else if (to === "new") startChat();
    else if (to === "try") say("build-box did not answer. purlis goes on trying");
    else if (to === "show") rest(id, null);
    else say("The pool's page in Settings opens there, with the key to compare");
  };
  // What is typed on a hibernated chat wakes it, and waits for it.
  const type = how === "hibernated" || how === "waking" ? (key: string) => {
    if (how === "hibernated") goOn(id, how);
    put((was) => ({ rest: { ...was.rest, [id]: { ...was.rest[id], typed: `${was.rest[id]?.typed ?? ""}${key}` } } }));
  } : undefined;
  const line = <Line key={how} of={CASES[how]} typed={typed} onAct={act} />;
  if (how === "broke") return <div className="p-rest">{line}</div>;
  return <Kept id={id} onType={type}>{line}</Kept>;
}

/** The same line one step up: the split, or the whole window, could not be drawn. */
export function Broke({ what }: { what: "split" | "window" }) {
  const of = {
    says: what === "split" ? "purlis could not draw this tab's split" : "purlis could not draw this window", then: "The chats in it go on.",
    acts: [{ says: "Show it again", to: "show" as const }],
  };
  return <div className="p-rest p-broke" data-what={what}><Line of={of} onAct={() => put({ broke: null })} /></div>;
}
