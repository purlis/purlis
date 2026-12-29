// PROTOTYPE (#10907), throwaway: never merged. Version D's panes round a real xterm, with the
// floating line of #10912 over it: at most 320 by 32, it never takes the keyboard, and the
// terminal's size never changes for it.
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Bell, Columns2, Hand, ShieldOff, X } from "lucide-react";
import { Mark } from "../calm/parts";
import { SAID, Shape } from "../calm/Shape";
import { Button } from "../../src/ui/button/Button";
import { closePane, focusPane, frontOf, say, set, split, stopChat } from "../whole/store";
import { StopShape } from "../whole/two";
import { Icon, useAll, useLook } from "../whole/ui";
import { AskCard, Left } from "./Card";
import { drop, put, useQ, type Ask } from "./queue";
import { switches } from "./switches";
import { Term, terms, type Program } from "./Term";

type Place = "high" | "low" | "bell" | "head";
/** Decided once, as it arrives, so nothing jumps under the pointer afterwards. */
function placeFor(id: string, box: HTMLElement): Place {
  const term = terms.get(id);
  if (!term || term.rows < 10 || term.cols < 30) return "head";
  const now = term.buffer.active;
  const at = box.getBoundingClientRect();
  const row = at.height / term.rows;
  const overTop = pointer.x >= at.left && pointer.x <= at.right && pointer.y >= at.top && pointer.y < at.top + 4 * row;
  if (now.viewportY < now.baseY || term.hasSelection() || overTop) return "bell";
  return now.cursorY <= 2 ? "low" : "high";
}
const pointer = { x: -1, y: -1 };
addEventListener("pointermove", (event) => { pointer.x = event.clientX; pointer.y = event.clientY; }, true);

/** What only purlis shows opens it. A prompt the terminal has already does not, nor a stop. */
const opensLine = (ask: Ask) => ask.kind !== "stopped" && (!ask.inTerminal || switches.allow === "with");

export function Pane({ id, program }: { id: string; program: Program }) {
  const s = useAll();
  const { theme } = useLook();
  const all = useQ();
  const chat = s.chats[id];
  const front = frontOf(s) === id;
  const body = useRef<HTMLDivElement>(null);
  const [places, setPlaces] = useState<Record<string, Place>>({});
  const [open, setOpen] = useState<{ ask: string; from: DOMRect } | null>(null);
  const mine = all.asks.filter((one) => one.chat === id);
  useLayoutEffect(() => {
    const fresh = mine.filter((one) => places[one.id] === undefined);
    if (fresh.length > 0) setPlaces({ ...places, ...Object.fromEntries(fresh.map((one) => [one.id, opensLine(one) ? placeFor(id, body.current!) : "bell"])) });
  });
  const mode = switches.line;
  const first = mine.find((one) => places[one.id] !== undefined && opensLine(one) && !all.folded.includes(one.id) && places[one.id] !== "bell") ?? mine[0];
  const place: Place | undefined = first && (all.folded.includes(first.id) || !opensLine(first) ? "bell" : places[first.id]);
  const asked = open && mine.find((one) => one.id === open.ask);
  const show = (ask: Ask, on: Element) => setOpen(open ? null : { ask: ask.id, from: on.getBoundingClientRect() });
  // All of this pane's: × would otherwise bring the next one under the pointer.
  const fold = () => put({ folded: [...all.folded, ...mine.map((one) => one.id)] });
  const shell = program === "shell";
  const result = front ? s.result : null;
  const shut = () => { setOpen(null); requestAnimationFrame(() => (body.current?.parentElement?.querySelector<HTMLElement>("[data-opens]") ?? body.current?.querySelector<HTMLElement>("textarea"))?.focus()); };
  return (
    <section className="w-pane" aria-label={`${chat.name}, ${SAID[chat.state]}`} data-front={front || undefined} onPointerDownCapture={(event) => { if (!(event.target as Element).closest(".n-over")) focusPane(id); }} onFocusCapture={() => focusPane(id)}>
      <header className="w-pane-head" data-tips="below">
        <Mark who={chat.who} state={chat.state} theme={theme} />
        <span className="w-pane-words"><span className="w-pane-name">{chat.name}</span></span>
        <span className="w-space" />
        {mode === "float" && first && place === "head" && <Button size="sm" data-opens="" className="n-head-answer" icon={<Hand aria-hidden="true" />} onPress={(event) => show(first, event.target)}>{mine.length > 1 ? `Answer, ${mine.length}` : "Answer"}</Button>}
        {mode !== "today" && first && (place === "bell" || mode === "none") && (
          <span className="n-bell"><Icon data-opens="" aria-label={`Needs you: ${first.short}${mine.length > 1 ? `, and ${mine.length - 1} more` : ""}`} aria-expanded={open !== null} icon={<Bell aria-hidden="true" />} onPress={(event) => show(first, event.target)} /></span>
        )}
        <span className="w-pane-buttons" role="group" aria-label={`Actions for ${chat.name}`}>
          {chat.state === "working" && <Icon aria-label="Stop" tooltip="This chat only" icon={<StopShape />} onPress={() => stopChat(id)} />}
          <Icon aria-label="Split to the right" icon={<Columns2 aria-hidden="true" />} onPress={() => split(id, "row")} />
          <Icon aria-label="Close the pane" icon={<X aria-hidden="true" />} onPress={() => closePane(id)} />
        </span>
      </header>
      {mode === "today" && first && <TodayStrip ask={first} />}
      <div ref={body} className="n-term-box"><Term id={id} name={chat.name} program={program} theme={theme} front={front} /></div>
      {mode === "float" && first && (place === "high" || place === "low") && (
        <div
          className="n-line" data-at={place} data-shell={shell || undefined} data-under={open ? "" : undefined} role="group" aria-label="Asked in this chat"
          onKeyDown={(event) => { if (event.key === "Escape") { event.stopPropagation(); fold(); body.current?.querySelector<HTMLElement>("textarea")?.focus(); } }}
        >
          <Shape state="needs" alone />
          <span className="n-line-says">{first.short}</span>
          {mine.length > 1 && <span className="n-line-more" aria-label={`${mine.length - 1} more`}><span>{mine.length - 1} more</span><span>+{mine.length - 1}</span></span>}
          {first.until !== undefined && <Left until={first.until} says="" />}
          <Button size="sm" data-opens="" onPress={(event) => show(first, event.target.closest(".n-line")!)}>Answer</Button>
          <Icon size="sm" aria-label="Fold this ask away" icon={<X aria-hidden="true" />} onPress={() => fold()} />
        </div>
      )}
      {asked && open && (
        <Over from={open.from} close={shut}>
          {mine.map((one) => <AskCard key={one.id} ask={one} answered={(says, ask) => { drop(ask.id); say(says); if (mine.length < 2) shut(); else setOpen({ ...open, ask: mine.find((two) => two.id !== ask.id)!.id }); }} close={one.id === asked.id ? shut : undefined} />)}
        </Over>
      )}
      {!shell && (
        <footer className="w-foot">
          {chat.open && <span className="w-open"><ShieldOff aria-hidden="true" />No sandbox</span>}
          {result && <Result />}
        </footer>
      )}
      {shell && result && <div className="n-shell-result" data-high={(terms.get(id)?.buffer.active.cursorY ?? 0) >= (terms.get(id)?.rows ?? 99) - 2 || undefined}><Result /></div>}
    </section>
  );
}
/** Eight seconds; it waits while the pointer or the keyboard is on it. Undo is never cut. */
function Result() {
  const { result } = useAll();
  if (!result) return null;
  const wait = () => set({ result: { ...result, at: -1 } });
  const go = () => say(result.says, result.undo);
  return (
    <span className="w-result" role="status" onPointerEnter={wait} onPointerLeave={go} onFocus={wait} onBlur={go}>
      <span>{result.says}</span>
      {result.undo && <Button size="sm" onPress={() => set({ ...result.undo, result: null })}>Undo</Button>}
    </span>
  );
}

/** The whole ask, from the line or from a pane too small for one: it may reach past the pane. */
export function Over({ from, close, children }: { from: DOMRect; close: () => void; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = box.current!;
    const place = () => {
      const { offsetWidth: w, offsetHeight: h } = el;
      const end = document.querySelector(".w-window")!.getBoundingClientRect().bottom - 8;
      const below = from.bottom + 4 + h <= end;
      el.style.insetInlineStart = `${Math.max(8, Math.min(innerWidth - w - 8, from.right - w))}px`;
      // On the line's own place, so the answer comes where the press was; pushed up at the foot.
      el.style.insetBlockStart = `${Math.max(8, below ? from.top : end - h)}px`;
    };
    place();
    const seen = new ResizeObserver(place);
    seen.observe(el);
    // Pressed, so the keyboard may go in: to the first answer that is no Allow.
    el.querySelector<HTMLElement>("[data-no], [data-choices] button, .w-answers button")?.focus();
    return () => seen.disconnect();
  }, [from]);
  useEffect(() => {
    const out = (event: PointerEvent) => { if (!(event.target as Element).closest(".n-over, [role='menu'], [data-opens]")) close(); };
    addEventListener("pointerdown", out, true);
    return () => removeEventListener("pointerdown", out, true);
  });
  return createPortal(
    <div ref={box} className="n-over" role="dialog" aria-label="The ask" onKeyDown={(event) => { if (event.key === "Escape" && !event.defaultPrevented) { event.stopPropagation(); close(); } }}>{children}</div>,
    document.querySelector(".w-window")!,
  );
}

/** Today's, in today's own classes: a strip in the pane, so the terminal gives up its rows. */
function TodayStrip({ ask }: { ask: Ask }) {
  return (
    <div className="waiting-strip n-today-strip" role="group" aria-label="Waiting on you">
      <span className="waiting-strip-mark" aria-hidden="true"><Hand /></span>
      <div className="waiting-strip-words"><span className="waiting-strip-label ui-text-meta">Last message</span><p className="waiting-strip-says">{ask.words ?? ask.q.replaceAll("`", "")}</p></div>
    </div>
  );
}
