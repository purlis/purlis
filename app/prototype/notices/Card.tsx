// PROTOTYPE (#10907), throwaway: never merged. The parts every ask is made of, its changes in the main
// area, and the card before the calm one (`Ask.tsx`), by the rule of #10969: the question, where and who, what a yes does, what it changes, the chat's own words, the answers. Nothing scrolls in
// it. What gives way first is who asked and the chat's words, never what a yes changes.
import { Changed } from "./Changed";
import { Fragment, useEffect, useLayoutEffect, useRef, useState } from "react";
import { ArrowLeft, ChevronRight, X } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { Menu, MenuItem, MenuTrigger } from "../../src/ui/menu/Menu";
import { Shape } from "../calm/Shape";
import { openChat } from "../whole/store";
import { Icon, useAll, useLook } from "../whole/ui";
import { Mark } from "../calm/parts";
import { AskAct, useFar } from "./Act";
import { FileName, inMiddle, Words } from "./Cut";
import { isSmall, riskOf } from "./face";
import { byKey, byPurlis, goBack, hold, keyTo, STEP } from "./place";
import { plain, raw } from "./raw";
import { inWindow, keyOf, missingSays, useSeen, type Missing } from "./sight";
export { raw };
import { act, askForge, branchOf, holds, waited, lasting, no as answerNo, openView, put, unread, unseen, unsure, useQ, wait, yes as answerYes, type Ask, type FileChange, isHeld } from "./queue";
import { switches } from "./switches";

/** Words in backticks are code. A long name may break after a slash. */
export function Rich({ text }: { text: string }) {
  return plain(text).split("`").map((one, at) => (at % 2 ? <code key={at}><Breaks text={one} /></code> : <Fragment key={at}>{one}</Fragment>));
}
/** A host or a path breaks after a dot or a slash, never in a word. */
/** A command is drawn as it is: its own backticks, and a mark where a line ends. */
const RUNS = /(^|\/)(package\.json|Makefile|Dockerfile|build\.rs|Cargo\.toml|\.husky\/.*|hooks\/.*|[^/]+\.(sh|gradle)|[^/]+\.config\.[cm]?[jt]s)$/;
export const Breaks = ({ text }: { text: string }) => plain(text).replaceAll("\uE000", "`").replace(/\n(?!$)/g, " ⏎\n").split(/(?<=[/.])/).map((one, at) => <Fragment key={at}>{at > 0 && <wbr />}{one}</Fragment>);
/** A command: it breaks between its words, and inside one only where that word is longer than the line (151). */
/** The one part that draws a command, wherever it stands (178): line under line as it runs, each end of a line drawn and said. Only
 *  such an end starts a line that looks like one: a long line that wraps is set in. */
export const Command = ({ text }: { text: string }) => {
  const all = plain(text).replaceAll("\uE000", "`").split("\n");
  return (
    <span className="n-cmd" data-lines={all.length > 1 || undefined}>{all.map((line, nth) => (
      <span key={nth} className="n-cmd-line">{line.split(" ").map((one, at) => <Fragment key={at}>{at > 0 && " "}<span>{one}</span></Fragment>)}{nth < all.length - 1 && <><i aria-hidden="true"> ⏎</i>{all[nth + 1] !== "" && <span className="sr-only">, then, on a new line: </span>}</>}</span>
    ))}</span>
  );
};
/** Why it stands first. */
export const holdsSays = (n: number) => `Holds ${n} ${n === 1 ? "chat" : "chats"}`;

/** The seconds left, drawn by itself so a card is not drawn again each second. Its room never
 *  changes, so nothing beside it moves. */
export function Left({ until }: { until: number }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => { const timer = setInterval(() => setNow(Date.now()), 500); return () => clearInterval(timer); }, []);
  const s = Math.max(0, Math.ceil((until - now) / 1000));
  const full = s >= 3600 ? `${Math.floor(s / 3600)} hours left` : s >= 120 ? `${Math.round(s / 60)} minutes left` : `${s} seconds left`;
  return <span className="n-left" data-heard="" data-soon={s < 300 || undefined}><span aria-hidden="true">{s >= 3600 ? `${Math.floor(s / 3600)} h left` : s >= 120 ? `${Math.round(s / 60)} min left` : `${s} s left`}</span><span className="sr-only">{full}</span></span>;
}
/** Look at this: a mark of its own, so a warning never reads as the doubt of "Stuck?". */
export const Warn = () => <span className="calm-shape n-warn" data-alone="" aria-hidden="true"><svg viewBox="0 0 13 13"><path d="M6.5.9 12.6 11.9H.4z" fill="currentColor" stroke="currentColor" strokeWidth="1" strokeLinejoin="round" /><path className="cut" d="M6.5 4.6v3.2M6.5 9.9v.05" fill="none" strokeWidth="1.5" strokeLinecap="round" /></svg></span>;
/** What the branch has after a Stop. It comes where no answer was, so none of them moves. */
export function AfterStop({ ask }: { ask: Ask }) {
  const one = useQ().stops[ask.id];
  if (!one) return null;
  return (
    <div className="n-stopped" data-rest="" data-stopped="" tabIndex={-1} role="group" aria-label={one.says.replaceAll("`", "")}>
      <p><Rich text={one.says} />{one.state === "unknown" && <> <button type="button" className="n-link" onClick={() => { askForge(ask); keyTo(() => document.querySelector<HTMLElement>(".n-view [data-stopped]") ?? document.querySelector<HTMLElement>(`[data-ask="${ask.id}"] [data-stopped]`)); }}>Ask GitHub again</button></>}</p>
    </div>
  );
}
/** A refusal takes the keyboard off the button that would do the same again. */
export function useWhy(box: React.RefObject<HTMLElement | null>, why: string | undefined) {
  useLayoutEffect(() => { if (why !== undefined && byKey && (box.current?.contains(document.activeElement) || document.activeElement === document.body)) keyTo(() => box.current?.querySelector<HTMLElement>(".n-trouble")); }, [box, why]);
}
export function Trouble({ says }: { says: string }) {
  return <p className="n-trouble" data-heard="" role="alert" data-rest="" tabIndex={-1}><Shape state="failed" alone /><span><Rich text={says} /></span></p>;
}

/** The answers of one row. While a slow yes works, how far it is and Stop take the others' place, so
 *  the card keeps its height and nothing below it moves. */
export function Answers({ ask, children, ...rest }: { ask: Ask; children: React.ReactNode; "data-choices"?: string }) {
  const box = useRef<HTMLDivElement>(null);
  const far = useFar(ask);
  const on = far !== undefined && far.says !== "";
  const [at, setAt] = useState<React.CSSProperties[]>([{}, {}]);
  useLayoutEffect(() => {
    const button = on ? box.current!.querySelector<HTMLElement>("[data-work]") : null;
    if (!button) return;
    const { offsetLeft: x, offsetTop: y, offsetWidth: w } = button, { clientWidth: wide, clientHeight: high } = box.current!;
    const after = x + w + 8;
    // Beside the button; else in the row that is off; else the words before it and Stop after it.
    if (wide - after >= 136 || (high <= 40 && x < 92)) setAt([{ insetInlineStart: after, insetBlockStart: y }, { insetInlineStart: after + 92, insetBlockStart: y }]);
    else if (high > 40) setAt([{ insetInlineStart: 0, insetBlockStart: y > 10 ? 0 : 32 }, { insetInlineStart: 100, insetBlockStart: y > 10 ? 0 : 32 }]);
    else setAt([{ insetInlineStart: 0, insetBlockStart: y }, { insetInlineStart: after, insetBlockStart: y }]);
  }, [on]);
  return (
    <div {...rest} ref={box} className="w-answers" data-far={on || undefined}>
      {children}
      {on && (
        <>
          <span className="n-far" role="status" style={at[0]}>{far.says}</span>
          {far.stop && <span className="n-far" style={at[1]}><Button size="sm" onPress={far.stop}>Stop</Button></span>}
        </>
      )}
    </div>
  );
}
/** Asked once more, in the same place, with the keyboard on Cancel. */
export function OnceMore({ ask, cancel }: { ask: Ask; cancel: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { box.current?.querySelector<HTMLElement>("[data-cancel]")?.focus(); }, []);
  const yes = ask.yes!;
  return (
    <div ref={box} className="n-once">
      <p className="n-again" data-heard="" role="status"><Rich text={yes.again ?? riskOf(ask) ?? `${ask.q} There is no undo.`} /></p>
      <Answers ask={ask}>
        <AskAct ask={ask} name="yes" variant={yes.variant === "grants" ? "secondary" : yes.variant} says={yes.says} working={yes.working} press={() => answerYes(ask)} />
        <Button data-cancel="" onPress={cancel}>Cancel</Button>
      </Answers>
    </div>
  );
}
/** Whatever the eye sees on a card is in its name or its description, and each yes is described by all of it (162 M1). It is
 *  read from what is drawn, so a line that is drawn later cannot be forgotten: a part says `data-heard`. */
let heardAt = 0;
export function useHeard(box: React.RefObject<HTMLElement | null>, title: string) {
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return undefined;
    const tie = () => {
      const ids = (css: string) => [...el.querySelectorAll<HTMLElement>(css)].filter((one) => !one.parentElement?.closest("[data-heard]")).map((one) => (one.id ||= `heard-${(heardAt += 1)}`));
      const [name] = ids(title), parts = ids("[data-heard]").filter((id) => id !== name);
      const read = ids(".n-folded [data-read-part]");
      const put = (one: Element, key: string, list: (string | undefined)[]) => { const to = list.filter(Boolean).join(" "); if (to && one.getAttribute(key) !== to) one.setAttribute(key, to); };
      if (el.matches("[data-ask]")) { put(el, "aria-labelledby", [name]); put(el, "aria-describedby", parts); }
      for (const yes of el.querySelectorAll(".w-answers :is([data-grants], [data-yes], [data-typed])")) put(yes, "aria-describedby", [name, ...parts, ...read]);
    };
    tie();
    const seen = new MutationObserver(tie);
    seen.observe(el, { childList: true, subtree: true });
    return () => seen.disconnect();
  });
}
/** The keyboard is never on nothing: what had it went, so the text or the card takes it, never an answer. */
export function useKept(box: React.RefObject<HTMLElement | null>) {
  const had = useRef(false);
  useLayoutEffect(() => {
    const el = box.current!;
    if (el.contains(document.activeElement)) had.current = true;
    const inn = () => { had.current = true; };
    const out = (event: FocusEvent) => { if (event.relatedTarget && !el.contains(event.relatedTarget as Node)) had.current = false; };
    const press = (event: PointerEvent) => { if (!el.contains(event.target as Node)) had.current = false; };
    el.addEventListener("focusin", inn); el.addEventListener("focusout", out); addEventListener("pointerdown", press, true);
    return () => { el.removeEventListener("focusin", inn); el.removeEventListener("focusout", out); removeEventListener("pointerdown", press, true); };
  }, [box]);
  useLayoutEffect(() => {
    if (!had.current || document.activeElement !== document.body || document.querySelector("[role='menu']")) return;
    const el = box.current!;
    // After a Stop it is on what the branch has, never on the act again.
    (el.querySelector<HTMLElement>("[data-stopped]") ?? el.querySelector<HTMLElement>("[data-cancel]") ?? (el.matches("[data-ask]") ? el : el.querySelector<HTMLElement>(".n-view-scroll")))?.focus({ preventScroll: true });
  });
}

export type CardProps = {
  ask: Ask;
  from: "asks" | "pane";
  /** Its head is a row it closes by. */
  close?: () => void;
  /** Its × closes the whole card. */ last?: boolean;
};
export function LastCard({ ask, from, close, last }: CardProps) {
  const s = useAll();
  const all = useQ();
  const [sure, setSure] = useState(false);
  const [details, setDetails] = useState(false);
  const box = useRef<HTMLElement>(null);
  const asked = useRef(false);
  useKept(box);
  const chat = ask.chat === null ? undefined : s.chats[ask.chat];
  const opened = all.opened[ask.id];
  const small = isSmall(ask);
  const { yes, no } = ask;
  // In its own pane nobody asks whose it is, so a plain fact stands beside Details.
  const inPane = from === "pane" && !ask.where && ask.details ? ask.facts?.find((one) => !one.warn) : undefined;
  const files = ask.files ?? [];
  const missed = small ? [] : files.filter((one) => !(all.seen[ask.id] ?? []).includes(keyOf(one)));
  const waits = yes?.opens !== undefined && (opened === undefined || missed.length > 0 || unread(ask) || all.fresh[ask.id]?.waits === true);
  // Two presses for a push at least: B opens the change first, so its yes needs no second one.
  const sending = all.works[ask.id]?.act === "yes";
  const again = !sending && (riskOf(ask) !== undefined || yes?.again !== undefined || (ask.kind === "push" && (switches.flow === "a" || small)));
  const why = all.troubles[ask.id];
  // A failure takes the first press back: what it was asked of may have moved.
  const halted = all.stops[ask.id] !== undefined;
  useEffect(() => { if (why !== undefined || halted) setSure(false); }, [why, halted]);
  useWhy(box, why);
  const cancel = () => { setSure(false); hold(); keyTo(() => box.current); };
  // Its answers are under the changes then: one place, one main button.
  const reading = all.shows?.ask === ask.id;
  const view = (path?: string) => void openView(ask, from).then(() => path && requestAnimationFrame(() => document.querySelector(`.n-view [data-file="${CSS.escape(path)}"]`)?.scrollIntoView({ block: "start" })));
  const writing = all.writing[ask.id];
  const draft = all.drafts[ask.id] ?? "";
  const write = (on: boolean) => { asked.current = on; put((was) => ({ writing: { ...was.writing, [ask.id]: on } })); if (!on) keyTo(() => box.current?.querySelector<HTMLElement>("[data-write]")); };
  /** One row, there from the start: opening, reading and leaving change its words, never its height. */
  const reads = small || (files.length === 0 && !ask.brief && ask.kind !== "merge") ? undefined
    : !opened ? (ask.brief ? `${ask.brief.length} lines, not opened yet.` : "Not opened yet.")
    : ask.brief ? (unread(ask) ? "Its end is not seen yet." : `Opened at ${opened.at}.`)
    : missed.length > 0 ? `${missed.length} of ${files.length} files not seen yet.`
    : all.fresh[ask.id]?.waits ? "A new line to read."
    : `${ask.kind === "push" ? "No undo. " : ""}Opened at ${opened.at}.`;
  const send = () => void (draft.trim() && act(ask, "send", "Sending", `Answered: ${draft.trim()}`, () => wait(90)));
  return (
    <article ref={box} className="n-ask" data-kind={ask.kind} data-ask={ask.id} data-rest="" tabIndex={-1} aria-label={ask.short}>
      <div className="n-q">
        <h3><Rich text={ask.q} /></h3>
        {ask.until !== undefined && <Left until={ask.until} />}
        {close && <Icon size="sm" aria-label={last ? "Close" : "Fold this ask"} excludeFromTabOrder icon={<X aria-hidden="true" />} onPress={() => { hold(); close(); }} />}
      </div>
      {(from === "asks" || ask.where || ask.same || ask.details) && <p className="n-by n-who">
        {ask.where && <span>{ask.where}</span>}
        {ask.same ? <span>{ask.same} chats ask the same</span> : from === "pane" ? inPane && <span className="n-fact"><Rich text={inPane.says} /></span> : chat
          ? <Tooltip tip={`Asked by ${chat.name}. Open the chat`}><button type="button" className="n-chat" onClick={() => openChat(chat.id)}>{chat.name}</button></Tooltip>
          : !ask.where && <span>This project</span>}
        {from === "asks" && holds(ask) > 0 && <span>{holdsSays(holds(ask))}</span>}
        {ask.until === undefined && waited(ask.since) !== "" && <span><span className="sr-only">Waits </span>{waited(ask.since)}</span>}
        {ask.details && <button type="button" className="n-more" aria-expanded={details} onClick={() => setDetails(!details)}>Details<ChevronRight aria-hidden="true" /></button>}
      </p>}
      {ask.words && <p>{ask.words}</p>}
      {ask.facts?.filter((one) => one !== inPane).map((one) => <p key={one.says} data-warn={one.warn || undefined}>{one.warn && <Warn />}<span><Rich text={one.says} /></span></p>)}
      {ask.command && <code className="n-command"><Command text={raw(ask.command)} /></code>}
      {ask.rules && <dl className="n-rules">{ask.rules.map(([what, says]) => <div key={what}><dt>{what}</dt><dd>{says}</dd></div>)}</dl>}
      {!small && files.length > 0 && <Files files={files} press={view} />}
      {small && files.map((one) => <div key={one.path} className="n-small"><FileLine file={one} /><Said file={one} /><Lines lines={one.lines} /></div>)}
      {ask.kind === "push" && !small && (ask.others?.length ?? 0) > 0 && <p>And {ask.others!.length} other files that differ from <code>main</code>.</p>}
      {ask.quote && <Words text={ask.quote} label={ask.kind === "merge" ? "Its title" : "The chat says"} />}
      {ask.signIn && <p data-warn=""><Warn /><span>It needs your sign-in that allows CI files, and that is not made yet.</span></p>}
      {reads && <p className="n-by n-reads">{reads}</p>}
      {/* While its changes are read the answers are under them, and here their room stays. */}
      <div className="n-foot" data-reading={reading || undefined}>
        {reading && <p className="n-by n-elsewhere">You are reading it. Answer there.</p>}
        <div className="n-foot-in" inert={reading}>
          {sure ? <OnceMore ask={ask} cancel={cancel} /> : ask.kind === "question" ? (writing ? (
            <form className="n-reply" onSubmit={(event) => { event.preventDefault(); send(); }}>
              <textarea ref={(on) => { if (on && asked.current) { asked.current = false; on.focus(); on.setSelectionRange(draft.length, draft.length); } }} aria-label="Your answer" rows={3} value={draft}
                onChange={(event) => { const text = event.target.value; put((was) => ({ drafts: { ...was.drafts, [ask.id]: text } })); }}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); send(); }
                  if (event.key === "Escape") { event.stopPropagation(); write(false); }
                }} />
              <Answers ask={ask}>
                <AskAct ask={ask} name="send" data-typed="" says="Send" working="Sending" variant={draft.trim() ? "primary" : "secondary"} unavailable={!draft.trim()} press={send} />
                <Button onPress={() => write(false)}>Back to the choices</Button>
              </Answers>
            </form>
          ) : (
            <Answers ask={ask} data-choices="">
              {ask.choices!.map((one) => <AskAct key={one} ask={ask} name={one} says={one} done={`Answered: ${one}`} />)}
              <Button variant="ghost" data-write="" onPress={() => write(true)}>{draft ? "Go on writing…" : "Write an answer…"}</Button>
            </Answers>
          )) : (
            <Answers ask={ask}>
              {ask.signIn && <AskAct ask={ask} name="signin" variant="primary" says="Allow CI files" working="Opening GitHub" press={() => act(ask, "signin", "Opening GitHub", null, async () => { await wait(1200); put((was) => ({ asks: was.asks.map((one) => (one.id === ask.id ? { ...one, signIn: false } : one)) })); })} />}
              {(ask.files ?? ask.others) && !small && <AskAct ask={ask} name="view" data-yes={waits || undefined} says="View changes" working="Reading" press={() => view()} />}
              {ask.brief && <AskAct ask={ask} name="view" data-yes={waits || undefined} says="Read the brief" working="Opening" press={() => view()} />}
              {/* Off until it was read, and there from the start: it moves nothing as it comes. */}
              {yes && waits && !ask.signIn && <AskAct ask={ask} name="yes" says={yes.says} working={yes.working} variant={weight(yes.variant)} unavailable press={() => undefined} />}
              {yes && !waits && !ask.signIn && (again
                ? <Button data-yes="" variant={weight(yes.variant)} unavailable={all.works[ask.id] !== undefined || unsure(ask.id)} onPress={() => { hold(undefined, "Not counted. Move the pointer away, then press", STEP); put((was) => ({ presses: was.presses + 1 })); setSure(true); }}>{`${yes.says}…`}</Button>
                : <AskAct ask={ask} name="yes" data-yes="" variant={weight(yes.variant)} says={yes.says} working={yes.working} unavailable={unsure(ask.id)} press={() => (ask.settings ? put({ settings: "row" }) : answerYes(ask))} />)}
              {no && <AskAct ask={ask} name="no" data-no="" says={no.says} press={() => answerNo(ask)} />}
              {ask.go && <Button variant="ghost" onPress={ask.go.act}>{ask.go.says}</Button>}
              {ask.more && (
                <MenuTrigger>
                  <Button>Other…</Button>
                  <Menu aria-label="Other answers" onAction={(key) => void lasting(ask, String(key))}>{ask.more.map((one) => <MenuItem key={one} id={one}>{one}</MenuItem>)}</Menu>
                </MenuTrigger>
              )}
            </Answers>
          )}
          {/* Under the answers, so what it says moves none of them. */}
          {why && <Trouble says={why} />}
          <AfterStop ask={ask} />
        </div>
      </div>
      {details && <dl className="n-details">{ask.details!.map(([what, says]) => <div key={what}><dt>{what}</dt><dd>{says}</dd></div>)}</dl>}
    </article>
  );
}
/** Allow and Deny weigh the same: neither is the answer purlis would like. */
export const weight = <T extends string>(variant: T) => (variant === "grants" && switches.weight === "same" ? "secondary" : variant);
const Counts = ({ file }: { file: FileChange }) => <span className="n-counts"><span>+{file.plus}</span> <span>−{file.minus}</span></span>;
/** What it changes in when it runs, what it may do and which secrets it gets, under its name. */
const Said = ({ file }: { file: FileChange }) => file.says.map((one) => <p key={one} className="n-said" data-warn=""><Warn /><span><Rich text={one} /></span></p>);
const FileLine = ({ file, says, press }: { file: FileChange; says?: string; press?: () => void }) => <p className="n-file"><FileName path={file.path} says={says} press={press} /> <Counts file={file} /></p>;
/** What changes a trigger, a permission or a secret comes first, in the card and in the changes. */
/** What has to be in view before the yes, and which of it was not: a press goes there. It keeps its room, so nothing moves. */
export const NotYet = ({ says, waits, missing }: { says: string; waits: boolean; missing: Missing | null }) => (
  <p className="n-by n-readto" role="status">
    <span aria-hidden="true">{says} comes once every part of it was in view for a second. Not yet: some of its lines</span>
    <span>{waits ? <>{says} comes once every part of it was in view for a second.{missing && <> Not yet: <button type="button" className="n-link" onClick={missing.go}>{missingSays(missing)}</button></>}</> : "All of it was in view."}</span>
  </p>
);
const graveFirst = (files: readonly FileChange[]) => [...files].sort((a, b) => Number(b.says.length > 0) - Number(a.says.length > 0));
/** Every file by name, those that change a trigger, a permission or a secret first. Files of one
 *  folder say it once, so each name is a row of its own. */
export function Files({ files, press }: { files: readonly FileChange[]; press: (path: string) => void }) {
  const by = new Map<string, FileChange[]>();
  for (const one of files) { const folder = one.path.match(/^(?:[^/]+\/){1,2}/)?.[0] ?? ""; by.set(folder, [...(by.get(folder) ?? []), one]); }
  return [...by].map(([folder, some]) => {
    const list = graveFirst(some);
    // One short path stands whole on its own row.
    const alone = list.length === 1 && list[0].path.length <= 30;
    return <div key={folder} className="n-folder" data-one={alone || undefined}>{!alone && folder && <p><code>{folder}</code></p>}{list.map((one) => <Fragment key={one.path}><FileLine file={one} says={alone ? one.path : one.path.slice(folder.length)} press={() => press(one.path)} /><Said file={one} /></Fragment>)}</div>;
  });
}
export function Lines({ lines, fresh = [] }: { lines: readonly string[]; /** Those that are new since they were read. */ fresh?: readonly string[] }) {
  return (
    <div className="n-lines"><span className="sr-only">Changed lines: </span>
      {lines.map((one, at) => <div key={at} data-is={one[0] === "+" ? "new" : one[0] === "-" ? "gone" : undefined} data-fresh={fresh.includes(one) || undefined}><i>{one[0] === " " ? "\u00a0" : one[0] === "-" ? "−" : "+"}</i><span>{plain(one.slice(1), true) || "\u00a0"}</span>{fresh.includes(one) && <b>New since you read it</b>}</div>)}
    </div>
  );
}

// ---- The main area ------------------------------------------------------------------------------
/** Lines that came after they were read have to be in view for two seconds, all of them at once. */
function useFresh(ask: Ask, box: React.RefObject<HTMLElement | null>, ready: boolean) {
  const waits = useQ().fresh[ask.id]?.waits === true;
  useEffect(() => {
    if (!ready || !waits) return undefined;
    let since = 0;
    const timer = setInterval(() => {
      const view = box.current!.getBoundingClientRect();
      const all = [...box.current!.querySelectorAll("[data-fresh]")].map((one) => one.getBoundingClientRect());
      if (!inWindow() || all.length === 0 || !all.every((one) => one.top >= view.top && one.bottom <= view.bottom)) { since = 0; return; }
      since ||= performance.now();
      if (performance.now() - since >= 2000) put((was) => ({ fresh: { ...was.fresh, [ask.id]: { ...was.fresh[ask.id], waits: false } } }));
    }, 200);
    return () => clearInterval(timer);
  }, [ask.id, box, ready, waits]);
}
/** Every line, read where there is room, with the answers always in sight at its foot. */
export function Changes({ ask }: { ask: Ask }) {
  const [sure, setSure] = useState(false);
  const [open, setOpen] = useState<string[]>([]);
  const all = useQ();
  const box = useRef<HTMLElement>(null);
  const scroll = useRef<HTMLDivElement>(null);
  useKept(box);
  const opened = all.opened[ask.id];
  const why = all.troubles[ask.id];
  const missing = useSeen(ask, scroll, opened !== undefined);
  useHeard(box, "h2");
  useFresh(ask, scroll, opened !== undefined);
  const halted = all.stops[ask.id] !== undefined;
  useEffect(() => { if (why !== undefined || halted) setSure(false); }, [why, halted]);
  useWhy(box, why);
  const push = ask.kind === "push";
  const asker = useAll().chats[ask.chat ?? ""], { theme } = useLook();
  const straight = ask.brief !== undefined || (push && switches.flow === "b");
  const fresh = all.fresh[ask.id];
  const leave = () => { put({ shows: null }); keyTo(() => document.querySelector<HTMLElement>(`[data-ask="${ask.id}"]`)); setTimeout(() => { if (document.activeElement === document.body) { byPurlis(); goBack(); } }, 200); };
  useEffect(() => { scroll.current?.focus(); }, []);
  const yes = ask.yes!;
  const files = ask.files ?? [];
  const others = ask.others ?? [];
  const left = push ? unseen(ask) : [];
  const waits = left.length > 0 || unread(ask);
  const into = branchOf(ask);
  /** Not opened, and somebody's machine runs them. */
  const runs = others.filter((one) => !open.includes(one.path) && RUNS.test(one.path));
  const show = (path: string) => { scroll.current!.querySelector(`[data-file="${CSS.escape(path)}"]`)?.scrollIntoView({ block: "start" }); };
  return (
    <section ref={box} className="n-view" data-held={isHeld(ask) || undefined} aria-label={ask.brief ? "The brief" : "Changes"} onKeyDown={(event) => { if (event.key === "Escape" && !event.defaultPrevented) { event.stopPropagation(); if (sure) setSure(false); else leave(); } }}>
      <header>
        <Icon aria-label="Back to the ask" icon={<ArrowLeft aria-hidden="true" />} onPress={leave} />
        <h2>{ask.brief ? "What the task is told" : push ? <>What goes to <code>{into}</code></> : <Rich text={ask.q.replace("?", "")} />}</h2>
        <Changed ask={ask} box={box} />
        {asker && <span className="n-view-who"><Mark who={asker.who} theme={theme} /><span>{asker.name}</span></span>}
      </header>
      <div ref={scroll} className="n-view-scroll" tabIndex={0} role="region" aria-label={ask.brief ? "The brief" : "Changed files"}>
        <div className="n-view-in">
          {ask.brief && <div className="n-brief" data-read-part="brief">{ask.brief.map((one, at) => <p key={at} data-end={at === ask.brief!.length - 1 ? "" : undefined}>{plain(one) || "\u00a0"}</p>)}</div>}
          {files.length > 0 && <h3>{files.length === 1 ? "The CI file" : `${files.length} CI files`}</h3>}
          {graveFirst(files).map((one) => <div key={one.path} className="n-change" data-ci="" data-read-part={keyOf(one)} data-file={one.path} data-lines={one.lines.length}><FileLine file={one} /><Said file={one} /><Lines lines={one.lines} fresh={fresh?.path === one.path ? fresh.lines : undefined} /></div>)}
          {others.length > 0 && <h3>{files.length > 0 ? `${others.length} other files that differ from main` : `${others.length} files`}</h3>}
          {others.map((one) => (
            <div key={one.path} className="n-change" data-file={one.path} data-folded={!open.includes(one.path) || undefined}>
              <button type="button" aria-expanded={open.includes(one.path)} onClick={() => setOpen(open.includes(one.path) ? open.filter((was) => was !== one.path) : [...open, one.path])}>
                <ChevronRight aria-hidden="true" /><FileLine file={one} />
              </button>
              {open.includes(one.path) && <Lines lines={one.lines} />}
            </div>
          ))}
        </div>
      </div>
      <footer>
        {why && <Trouble says={why} />}
        <AfterStop ask={ask} />
        {sure && all.works[ask.id]?.act !== "yes" ? <OnceMore ask={ask} cancel={() => { setSure(false); hold(); }} /> : (
          <>
            {ask.brief ? <><p className="n-again" data-heard="">Starts a task as reviewer, with reviewer's tools and access.</p><NotYet says={yes.says} waits={waits} missing={missing} /></> : halted ? null : straight && opened && (fresh?.waits && !(left.length > 1) ? (
              <p className="n-again n-unseen">{fresh.lines.length === 1 ? "1 line is" : `${fresh.lines.length} lines are`} new since you read <button type="button" className="n-link" onClick={() => show(fresh.path)}>{fresh.path.split("/").at(-1)}</button>. Push comes once {fresh.lines.length === 1 ? "it was" : "they were"} in view for 2 s.</p>
            ) : left.length > 0 ? (
              <p className="n-again n-unseen">Push comes once every CI file was in view for a second. Not yet: {left.map((one, at) => <span key={one.path} className="n-whole"><button type="button" className="n-link" aria-label={`Show ${one.path}`} onClick={() => show(one.path)}>{inMiddle(one.path.split("/").slice(-1)[0] === "action.yml" ? one.path.split("/").slice(-2).join("/") : one.path.split("/").at(-1)!, 28)}</button>{at < left.length - 1 && ","} </span>)}</p>
            ) : <p className="n-again" data-heard="">Pushes {files.length} CI {files.length === 1 ? "file" : "files"} and {others.length} others to <code>{into}</code> on {ask.where}. {others.length > open.length && `${others.length - open.length} of those were not opened${runs.length > 0 ? `, ${runs.map((one) => one.path.split("/").at(-1)).join(" and ")} among them, which can run code` : ""}. `}There is no undo.</p>)}
            <Answers ask={ask}>
              {opened === undefined
                ? <AskAct ask={ask} name="view" says="Read the new lines" working="Reading" press={() => void openView(ask, all.shows?.from ?? "asks").then(() => { show(".github/workflows/ci.yml"); scroll.current?.focus(); })} />
                : ask.signIn ? <span className="n-by">Push waits for your sign-in that allows CI files.</span>
                : straight || all.works[ask.id]?.act === "yes" ? <AskAct ask={ask} name="yes" data-yes="" variant={yes.variant} says={yes.says} working={yes.working} unavailable={waits || unsure(ask.id)} press={() => { if (unseen(ask).length === 0 && !unread(ask)) void answerYes(ask); }} />
                : <Button data-yes="" variant={yes.variant} unavailable={waits || unsure(ask.id) || all.works[ask.id] !== undefined} onPress={() => { hold(undefined, "Not counted. Move the pointer away, then press", STEP); put((was) => ({ presses: was.presses + 1 })); setSure(true); }}>{`${yes.says}…`}</Button>}
              {ask.no && <AskAct ask={ask} name="no" data-no="" says={ask.no.says} press={() => answerNo(ask)} />}
            </Answers>
          </>
        )}
      </footer>
    </section>
  );
}
