// PROTOTYPE (#10907), throwaway: never merged. Version D's panes round a real xterm, with the
// floating line of #10912 over it. The line never takes the keyboard, the terminal's size never
// changes for it, what it asks is whole, and it gives way to the cursor.
import { Both, FinishedWork } from "../whole/Brought";
import { showsChanges, markOf } from "../whole/finished";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Clock, Hand, ShieldOff, X } from "lucide-react";
import { Mark } from "../calm/parts";
import { SAID, Shape } from "../calm/Shape";
import { Button } from "../../src/ui/button/Button";
import { back, saidIn, saidTo, focusPane, frontOf, say, set, tabOf, toTerminal } from "../whole/store";
import { PaneButtons, RefusedSplit } from "../whole/Work";
import { NoSandbox } from "../whole/two";
import { details } from "../whole/quiet";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { Icon, useAll, useLook } from "../whole/ui";
import { Working } from "../calm/Working";
import { Ring } from "../whole/gauge";
import { AskedBy, InPlace, ForWhom } from "../whole/place";
import { Doing, LastWords } from "../one/leaders";
import { Lead, useTabs } from "../whole/Tabs";
import { NewFiles, factOf, kindOf, kindSays, Page, PageAct } from "../whole/pages";
import { AtPrompt } from "../whole/AtPrompt";
import { howOf, rest, Resting } from "../whole/rests";
import { called } from "../whole/data";
import { FindBar } from "../../src/FindBar";
import { Busy, usePhase, useSign } from "./Act";
import { AskList } from "./AskList";
import { Breaks, Left, Rich } from "./Card";
import { goBack, hold, keyTo } from "./place";
import { dismiss, inOrder, put, q, undoes, urgent, useQ, type Ask, type Work, askedIn, resting } from "./queue";
import { switches } from "./switches";
import { finders, Term, terms, type Program } from "./Term";

type Spot = "high" | "low" | "head" | "bell";
const pointer = { x: -1, y: -1 };
addEventListener("pointermove", (event) => { pointer.x = event.clientX; pointer.y = event.clientY; }, true);
/** What only purlis shows opens it. A prompt the terminal has already does not while it is in view,
 *  nor does a stop. */
const opensLine = (ask: Ask, back: boolean) => ask.kind !== "stopped" && (!ask.inTerminal || back || switches.allow === "with");
/** The rows the cursor and the words being typed are on, on the screen. */
function typedRows(id: string, body: HTMLElement) {
  const term = terms.get(id);
  const grid = body.querySelector(".xterm-screen")?.getBoundingClientRect();
  if (!term || !grid) return undefined;
  const now = term.buffer.active;
  const high = grid.height / term.rows;
  if (now.viewportY < now.baseY) return undefined;
  let first = now.cursorY;
  while (first > 0 && now.getLine(now.baseY + first)?.isWrapped) first -= 1;
  return { top: grid.top + first * high, bottom: grid.top + (now.cursorY + 1) * high, grid, high };
}

/** Whether words stand on the terminal's rows between these heights, from `left` on. */
function wordsUnder(id: string, body: HTMLElement, top: number, bottom: number, left: number) {
  const term = terms.get(id);
  const grid = body.querySelector(".xterm-screen")?.getBoundingClientRect();
  if (!term || !grid) return false;
  const high = grid.height / term.rows, wide = grid.width / term.cols;
  for (let row = Math.max(0, Math.floor((top - grid.top) / high)); row < term.rows && grid.top + row * high < bottom; row += 1)
    if (term.buffer.active.getLine(term.buffer.active.viewportY + row)?.translateToString(false, Math.max(0, Math.floor((left - grid.left) / wide))).trim()) return true;
  return false;
}

/** A fault that a check plants to see that it finds it: `?plant=scroll`. */
const PLANT = new URLSearchParams(location.search).get("plant");
export function Pane({ id, program }: { id: string; program: Program }) {
  const s = useAll();
  const { theme, choices } = useLook();
  const { head: says } = useTabs(tabOf(s));
  const page = kindOf(id);
  const [words, setWords] = useState(false);
  const all = useQ();
  const chat = s.chats[id];
  const front = frontOf(s) === id;
  const body = useRef<HTMLDivElement>(null);
  const line = useRef<HTMLDivElement>(null);
  const [spot, setSpot] = useState<Spot>("high");
  const [low, setLow] = useState(false);
  // A head this narrow has no room for a question beside its name: there the line floats.
  const [slim, setSlim] = useState(false);
  const [back, setBack] = useState(false);
  const [open, setOpen] = useState<DOMRect | null>(null);
  const moves = useRef<number[]>([]);
  const mode = switches.line;
  // By time left. It goes when its ask is answered, folded or gone, never because its card came into sight (attack 29).
  const mine = inOrder(all.asks.filter((one) => one.chat === id));
  const told = PLANT === "scroll" ? mine.filter((one) => !all.inSight.includes(one.id))
    // Its page of changes has "Open the ask" for it: said once, and nothing lies over what is read.
    : showsChanges(s, id) ? mine.filter((one) => !["push", "merge", "tag", "release"].includes(one.kind)) : mine;
  // Under the pointer the line keeps its ask: another one may be longer, and would move Answer.
  const [kept, setKept] = useState<{ id: string; more: number } | null>(null);
  // "Open chat" was pressed in this one: its line is here, also when the terminal stands at another (attack 52).
  const came = all.askedFrom?.chat === id ? told.find((one) => one.id === all.askedFrom!.ask) : undefined;
  const first = told.find((one) => one.id === kept?.id) ?? came ?? told.find((one) => opensLine(one, back) && !all.folded.includes(one.id)) ?? told[0];
  /** Its terminal stands at another question than this line: the line says so. */
  const inIt = askedIn(id), other = inIt?.inTerminal && first && inIt.id !== first.id ? inIt : undefined;
  const over = [...all.ended].reverse().find((one) => one.how === "over" && one.ask.chat === id && !all.folded.includes(one.ask.id));
  // A new chat's terminal draws no question of its own: with Asks folded this line is its only way to answer (the first hour, S2).
  const alone = first !== undefined && /:new\d+$/.test(id) && !(s.right.top === "asks" && !s.shut.right && document.querySelector('[data-view="asks"]') !== null);
  const lined = first !== undefined && (alone || came === first || opensLine(first, back)) && !all.folded.includes(first.id);
  const shown = lined || (first === undefined && over !== undefined && !(s.right.top === "asks" || s.right.low === "asks"));
  const place = document.documentElement.dataset.question === "line" ? "high" : slim ? (spot === "head" ? "high" : spot) : low ? "head" : spot;
  const which = first?.id ?? over?.ask.id;

  // ---- Where it stands
  const covers = useCallback((at: Spot) => {
    const typed = body.current && typedRows(id, body.current);
    if (!body.current || at === "bell" || at === "head") return false;
    const high = (line.current?.offsetHeight ?? 32) + 4;
    const pane = body.current!.parentElement!.getBoundingClientRect();
    const top = at === "high" ? body.current!.getBoundingClientRect().top + 1 : pane.bottom - 2 - high;
    if (wordsUnder(id, body.current, top, top + high, pane.right - 8 - (line.current?.offsetWidth ?? Math.min(320, pane.width - 16)))) return true;
    return typed !== undefined && typed !== null && typed.top < top + high && typed.bottom > top;
  }, [id]);
  /** The end the switch asks for, unless the cursor is there. Read back or selecting: the bell. */
  useLayoutEffect(() => {
    if (which === undefined) return;
    const term = terms.get(id);
    if (!term) return;
    const now = term.buffer.active;
    const at = body.current!.getBoundingClientRect();
    const over_ = pointer.x >= at.left && pointer.x <= at.right && pointer.y >= at.top && pointer.y < at.top + 70;
    const want: Spot = switches.stands === "foot" ? "low" : "high";
    const other: Spot = want === "high" ? "low" : "high";
    moves.current = [];
    setSpot(term.hasSelection() || (now.viewportY < now.baseY && !first?.inTerminal) || (over_ && want === "high") ? "bell" : !covers(want) ? want : !covers(other) ? other : "head");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [which === undefined, id, switches.stands, covers]);
  // The terminal goes on after it was placed: once the cursor comes under it, it gives way.
  useEffect(() => {
    const term = terms.get(id);
    const box = body.current;
    if (!term || !box) return undefined;
    const look = () => {
      setLow(term.rows < 10);
      setSlim(box.offsetWidth < 420);
      setBack(term.buffer.active.viewportY < term.buffer.active.baseY);
      setSpot((now) => {
        if (!line.current || !covers(now)) return now;
        const other: Spot = now === "high" ? "low" : "high";
        moves.current = [...moves.current.filter((at) => Date.now() - at < 10_000), Date.now()];
        return moves.current.length > 2 || covers(other) ? "head" : other;
      });
    };
    look();
    const all_ = [term.onCursorMove(look), term.onRender(look), term.onScroll(look), term.onResize(look)];
    return () => all_.forEach((one) => one.dispose());
  }, [id, program, covers]);

  const show = (on: Element) => { hold(); setKept(null); setOpen(open ? null : on.getBoundingClientRect()); };
  // One press folds one ask; the next one's × takes no press of the same pointer for a moment.
  const fold = () => { hold(); setKept(null); if (!first && over) dismiss(over.ask.id); else if (first) put({ folded: [...all.folded, first.id] }); };
  const shut = useCallback((answered = false) => { setOpen(null); if (document.activeElement === document.body || document.activeElement?.closest(".n-over")) goBack(answered); }, []);
  const card = open !== null && all.shows === null;
  const work = first && all.works[first.id];
  const trouble = first && (all.troubles[first.id] ?? all.stops[first.id]?.says);
  const result = front && s.result && saidIn(s.result, id) ? s.result : null;
  const come = (on: EventTarget) => { if (!(on as Element).closest?.(`[data-pane="${id}"]`)) return; if (!(on as Element).closest?.(".n-over, .n-line, .n-asked-head, .n-bell") && !(!front && (on as Element).closest?.(".w-pane-buttons, .w-refused"))) focusPane(id); };
  const head = mode === "float" && place === "head" && shown;
  const brought = !page && showsChanges(s, id);
  const doing = <Doing id={id} open={words} turn={() => setWords(!words)} front={front} />;
  // The one place for what is true of the pane, and for what was just done, with Undo. What was done stands in for the
  // fact while it is said; "No sandbox" never gives way.
  const second = (
    <span className="w-second">
      {!page && <InPlace id={id} />}
      {result ? <Result /> : page ? <span className="w-doing">{factOf(id, s)}</span> : doing}
      {!page && !result && <ForWhom id={id} />}
      {chat.open && !page && <span className="w-open">{s.stopped === null ? <NoSandbox /> : <ShieldOff aria-hidden="true" />}No sandbox</span>}
    </span>
  );
  return (
    <section className="w-pane" tabIndex={-1} data-head={says} aria-label={`${chat.name}, ${kindSays(id) ?? SAID[markOf(s, chat)]}`} data-page={page} data-front={front || undefined} data-rest={page ? undefined : howOf(s, id)} data-pane={id} onPointerDownCapture={(event) => come(event.target)} onFocusCapture={(event) => come(event.target)}>
      <h2 className="sr-only">{chat.name}</h2>
      {(says !== "none" || head) && <header className="w-pane-head" data-tips="below" data-asked={head || undefined}>
        {says !== "full" ? null : page ? <span className="w-who"><Lead chat={chat} /></span> : choices.card === "ask"
          ? <Tooltip tip="Details"><button type="button" className="w-who" aria-label={`Details of ${chat.name}`} tabIndex={front ? 0 : -1} onClick={(event) => details(id, event.currentTarget)}><Mark who={chat.who} state={markOf(s, chat)} theme={theme} /></button></Tooltip>
          : <Mark who={chat.who} state={markOf(s, chat)} theme={theme} />}
        {head ? (
          <span className="n-asked-head" role="group" aria-label={`Asked in ${chat.name}`}>
            {says === "full" && <span className="w-pane-name">{chat.name}</span>}
            {first ? <LineSays ask={first} work={work} trouble={trouble} /> : <span className="n-line-what"><Clock aria-hidden="true" /><span className="n-line-says">Ran out: <Breaks text={over!.ask.short} /></span></span>}
            {first && <Count ask={first} work={work} more={told.length - 1} />}
            {first && <Button size="sm" data-opens="" onPress={(event) => show(event.target)}>{work ? "Show" : trouble ? "See why" : "Answer"}</Button>}
            <Icon size="sm" aria-label={first ? "Fold this ask away" : "Dismiss"} icon={<X aria-hidden="true" />} onPress={fold} />
          </span>
        ) : says !== "full" ? <span className="w-pane-words w-now">{chat.state === "working" && <Working alone />}{doing}</span> : <span className="w-pane-words"><span className="w-pane-title">{!page && <AskedBy id={id} />}<span className="w-pane-name" data-card={id} dir="auto">{called(chat, s.wrote)}</span></span>{choices.says === "doing" && second}</span>}
        {mode !== "today" && first && !head && (mode === "none" || !lined || place === "bell") && (
          <span className="n-bell"><Icon data-opens="" aria-label={`Needs you: ${first.short}${told.length > 1 ? `, and ${told.length - 1} more` : ""}`} aria-expanded={open !== null} icon={<Hand aria-hidden="true" />} onPress={(event) => show(event.target)} />{first.until !== undefined && urgent(first) && <Left until={first.until} />}</span>
        )}
        {!head && !page && <NewFiles id={id} front={front} />}
        {!head && !page && says !== "none" && <Ring id={id} tab={front} />}
        {!head && <span className="w-space" />}
        {page && <span className="w-keeps"><PageAct id={id} /></span>}
        {s.toMove === id && front && !head && <Button size="sm" onPress={() => { set({ toMove: null }); rest(id, null); say("The move is cancelled. The chat stays here"); }}>Cancel move</Button>}
        {tabOf(s) && says !== "none" && <PaneButtons id={id} always={front} />}
      </header>}
      {mode === "today" && mine[0] && <TodayStrip ask={mine[0]} />}
      <div ref={body} className="n-term-box">{page && page !== "shell" ? <Page id={id} /> : brought ? <FinishedWork key={id} id={id} /> : <Term id={id} name={chat.name} program={page ? "shell" : program} theme={theme} front={front} />}{!page && <Both id={id} />}{!page && !brought && <Resting id={id} />}{!page && !brought && (s.first?.chat === id || /:new\d+$/.test(id) || chat.doing === "Stopped by you") && !s.rest[id] && <AtPrompt id={id} />}</div>
      {words && <LastWords id={id} close={() => setWords(false)} />}
      {s.refused?.id === id && <RefusedSplit refused={s.refused} />}
      {mode === "float" && shown && (place === "high" || place === "low") && !card && (
        <div
          ref={line} className="n-line" data-old={(mine[0] && Date.now() - mine[0].since > 2500) || undefined} data-at={place} data-over={!first || undefined} role="group" aria-label="Asked in this chat"
          onPointerEnter={() => setKept(first ? { id: first.id, more: told.length - 1 } : null)} onPointerLeave={() => setKept(null)}
          onKeyDown={(event) => { if (event.key === "Escape") { event.stopPropagation(); if (first) put({ folded: [...q().folded, first.id] }); else if (over) dismiss(over.ask.id); goBack(); } }}
        >
          {first ? <LineSays ask={first} work={work} trouble={trouble} other={other} /> : <span className="n-line-what"><Clock aria-hidden="true" /><span className="n-line-says">Ran out: <Breaks text={over!.ask.short} /></span></span>}
          <span className="n-line-acts">
            {first && <Count ask={first} work={work} more={kept?.id === first.id ? kept.more : told.length - 1} />}
            {first && <Button size="sm" data-opens="" onPress={(event) => show(event.target.closest(".n-line")!)}>{work ? "Show" : trouble ? "See why" : "Answer"}</Button>}
            <Icon size="sm" aria-label={first ? "Fold this ask away" : "Dismiss"} icon={<X aria-hidden="true" />} onPress={fold} />
          </span>
        </div>
      )}
      {card && (
        <Over from={open} close={shut} again={() => setOpen(open)}>
          <AskList from="pane" label="Asked in this chat" few={1} asks={mine} overs={all.ended.filter((one) => one.how === "over" && one.ask.chat === id)} onEmpty={() => shut(true)} shut={() => shut()} />
        </Over>
      )}
      {s.finds?.id === id && finders.has(id) && <FindBar search={finders.get(id)!} label={`Find in ${chat.name}`} asked={s.finds.asked} onClose={() => { set({ finds: null }); toTerminal(); }} />}
      {s.drop?.pane === id && <div className="w-drop" data-dir={s.drop.dir}><span>{s.drop.dir === "row" ? "Opens on the right" : "Opens below"}</span></div>}
    </section>
  );
}
/** What it asks, whole. At work, or refused, it says that. */
function LineSays({ ask, work, trouble, other }: { ask: Ask; work?: Work; trouble?: string; /** What its terminal asks first. */ other?: Ask }) {
  const phase = usePhase(work?.since), changed = useQ().changed[ask.id] !== undefined;
  const sign = useSign(ask.id), chat = useAll().chats[ask.chat ?? ""], { theme } = useLook();
  return (
    <span className="n-line-what">
      {phase === "marked" || sign ? <Busy /> : trouble || !chat ? <Shape state={trouble ? "failed" : "needs"} alone /> : <Mark who={chat.who} state={resting(ask) ? "idle" : "needs"} theme={theme} />}
      <span className="n-line-says">{work ? `${work.working}: ${ask.short}` : trouble ? <Rich text={trouble} /> : <>{changed && <b>Changed: </b>}<Breaks text={ask.short} /></>}{other && !work && <small className="n-line-other">Its terminal asks about something else first: <Breaks text={other.command ?? other.short} /></small>}</span>
    </span>
  );
}
/** How many more wait here, and the time left. */
const Count = ({ ask, work, more }: { ask: Ask; work?: Work; more: number }) => <>{more > 0 && <span className="n-line-more" aria-label={`${more} more`}>+{more}</span>}{ask.until !== undefined && !work && <Left until={ask.until} />}</>;
/** Eight seconds; it waits while the pointer or the keyboard is on it. Undo is never cut. */
export function UndoIt() {
  const { result } = useAll();
  return result?.undo ? <Button size="sm" onPress={() => { const undo = undoes.get(result.undo!); set({ ...result.undo, result: null }); undo?.(); back(); }}>Undo</Button> : null;
}
export function Result() {
  const all = useAll(), { result } = all;
  if (!result) return null;
  const stay = () => set({ result: { ...result, at: -1 } });
  const go = () => say(result.says, result.undo, result.on, result.to);
  return (
    <span className="w-result" role="status" onPointerEnter={stay} onPointerLeave={go} onFocus={stay} onBlur={go}>
      <span>{saidTo(all, result)}</span>
      {result.undo && <UndoIt />}
    </span>
  );
}

/** The whole ask, from the line or from a pane too small for one: it may reach past the pane. It is
 *  placed once. What comes later comes at its end, and its beginning stays where it is. */
export function Over({ from, close, again, children }: { from: DOMRect; close: () => void; again?: () => void; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = box.current!;
    const end = document.querySelector(".w-window")!.getBoundingClientRect().bottom - 8;
    const { offsetWidth: w, offsetHeight: h } = el;
    // On the line's own place, so the answer comes where the press was; pushed up at the foot.
    const top = Math.max(8, from.top + h <= end ? from.top : end - h);
    el.style.insetInlineStart = `${Math.max(8, Math.min(innerWidth - w - 8, from.right - w))}px`;
    el.style.insetBlockStart = `${top}px`;
    el.style.maxBlockSize = `${end - top}px`;
    // Pressed, so the keyboard may go in: to the ask itself, so a second Enter answers nothing.
    // A question that gives a choice starts on the first one: a choice presses nothing by itself before it was in sight.
    keyTo(() => el.querySelector<HTMLElement>("[data-choices] button") ?? el.querySelector<HTMLElement>("[data-ask], [data-ghost]"));
  }, [from]);
  useEffect(() => {
    const out = (event: PointerEvent) => { if (!(event.target as Element).closest(".n-over, [role='menu'], [data-opens]")) close(); };
    addEventListener("pointerdown", out, true);
    return () => removeEventListener("pointerdown", out, true);
  });
  return createPortal(
    <div ref={box} className="n-over" role="dialog" aria-label="The ask" onKeyDown={(event) => {
      // Past its last stop, and back past its first, the card folds to its line and the keyboard goes on into the pane. What was written is kept, and Shift-Tab brings it back.
      if (event.key === "Tab") {
        const all = [...box.current!.querySelectorAll<HTMLElement>('button, a[href], input, textarea, [tabindex="0"]')].filter((one) => one.tabIndex >= 0 && one.getClientRects().length > 0), on = event.target as HTMLElement;
        const more = event.shiftKey ? all.some((one) => one !== on && (on.compareDocumentPosition(one) & Node.DOCUMENT_POSITION_PRECEDING) !== 0) : all.some((one) => one !== on && (on.compareDocumentPosition(one) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0);
        if (more) return;
        event.preventDefault(); event.stopPropagation(); close();
        if (!event.shiftKey && again) setTimeout(() => addEventListener("keydown", (next) => { if (next.key === "Shift") { addEventListener("keydown", (then) => { if (then.key === "Tab" && then.shiftKey) { then.preventDefault(); then.stopImmediatePropagation(); again(); } }, { once: true, capture: true }); } }, { once: true, capture: true }));
        return;
      } if (event.key === "Escape" && !event.defaultPrevented) { event.stopPropagation(); close(); } }}>{children}</div>,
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
