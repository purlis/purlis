// PROTOTYPE (#10907), throwaway: never merged. One ask, by the rule of #10969: the question, where
// and who, what a yes does, what it changes, the chat's own words, the answers. Nothing scrolls in
// it. What gives way first is who asked and the chat's words, never what a yes changes.
import { Fragment, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { ArrowLeft, ChevronRight, X } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { Menu, MenuItem, MenuTrigger } from "../../src/ui/menu/Menu";
import { Shape } from "../calm/Shape";
import { openChat } from "../whole/store";
import { Icon, useAll } from "../whole/ui";
import { AskAct, useFar } from "./Act";
import { FileName, inMiddle, Words } from "./Cut";
import { firstOf, goBack, keyTo } from "./place";
import { act, hold, no as answerNo, opened as open_, openView, put, tooSoon, unseen, useQ, wait, yes as answerYes, type Ask, type FileChange } from "./queue";
import { switches } from "./switches";

/** Words in backticks are code. A long name may break after a slash. */
export function Rich({ text }: { text: string }) {
  return text.split("`").map((one, at) => (at % 2 ? <code key={at}><Breaks text={one} /></code> : <Fragment key={at}>{one}</Fragment>));
}
const Breaks = ({ text }: { text: string }) => text.split(/(?<=[/])/).map((one, at) => <Fragment key={at}>{at > 0 && <wbr />}{one}</Fragment>);
/** A change this short stands whole in its card. */
export const isSmall = (ask: Ask) => ask.files !== undefined && (ask.others?.length ?? 0) === 0 && ask.files.reduce((sum, one) => sum + one.lines.length, 0) <= 6;

/** The seconds left, drawn by itself so a card is not drawn again each second. Its room never
 *  changes, so nothing beside it moves. */
export function Left({ until }: { until: number }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => { const timer = setInterval(() => setNow(Date.now()), 500); return () => clearInterval(timer); }, []);
  const s = Math.max(0, Math.ceil((until - now) / 1000));
  return <span className="n-left" data-soon={s < 300 || undefined}><span className="sr-only">Runs out in </span>{s >= 3600 ? `${Math.floor(s / 3600)} h` : s >= 300 ? `${Math.round(s / 60)} min` : `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`}</span>;
}
export function Trouble({ says }: { says: string }) {
  return <p className="n-trouble" role="alert"><Shape state="failed" alone /><span><Rich text={says} /></span></p>;
}

/** The answers of one row. While a slow yes works, how far it is and Stop take the others' place, so
 *  the card keeps its height and nothing below it moves. */
function Answers({ ask, children, ...rest }: { ask: Ask; children: React.ReactNode; "data-choices"?: string }) {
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
    if (wide - after >= 156) setAt([{ insetInlineStart: after, insetBlockStart: y }, { insetInlineStart: after + 100, insetBlockStart: y }]);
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
function OnceMore({ ask, cancel }: { ask: Ask; cancel: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { box.current?.querySelector<HTMLElement>("[data-cancel]")?.focus(); }, []);
  const yes = ask.yes!;
  return (
    <div ref={box} className="n-once">
      <p className="n-again" role="status"><Rich text={yes.again ?? `${ask.q} There is no undo.`} /></p>
      <Answers ask={ask}>
        <AskAct ask={ask} name="yes" variant={yes.variant === "grants" ? "secondary" : yes.variant} says={yes.says} working={yes.working} press={() => answerYes(ask)} />
        <Button data-cancel="" onPress={cancel}>Cancel</Button>
      </Answers>
    </div>
  );
}
/** The keyboard is never on nothing: what had it went, so the card's first answer takes it. */
function useKept(box: React.RefObject<HTMLElement | null>) {
  const had = useRef(false);
  useEffect(() => {
    const el = box.current!;
    const inn = () => { had.current = true; };
    const out = (event: FocusEvent) => { if (event.relatedTarget && !el.contains(event.relatedTarget as Node)) had.current = false; };
    const press = (event: PointerEvent) => { if (!el.contains(event.target as Node)) had.current = false; };
    el.addEventListener("focusin", inn); el.addEventListener("focusout", out); addEventListener("pointerdown", press, true);
    return () => { el.removeEventListener("focusin", inn); el.removeEventListener("focusout", out); removeEventListener("pointerdown", press, true); };
  }, [box]);
  useLayoutEffect(() => {
    if (!had.current || document.activeElement !== document.body || document.querySelector("[role='menu']")) return;
    const el = box.current!;
    (el.querySelector<HTMLElement>("[data-cancel], [data-yes]") ?? firstOf(el))?.focus({ preventScroll: true });
  });
}

export type CardProps = {
  ask: Ask;
  from: "asks" | "pane";
  /** Its head is a row it closes by. */
  close?: () => void;
  /** Its × closes the whole card. */ last?: boolean;
};
export function AskCard({ ask, from, close, last }: CardProps) {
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
  const missed = small ? [] : files.filter((one) => !(all.seen[ask.id] ?? []).includes(one.path));
  const waits = yes?.opens !== undefined && (opened === undefined || missed.length > 0);
  // Two presses for a push at least: B opens the change first, so its yes needs no second one.
  const sending = all.works[ask.id]?.act === "yes";
  const again = !sending && (yes?.again !== undefined || (ask.kind === "push" && (switches.flow === "a" || small)));
  const why = all.troubles[ask.id];
  // A failure takes the first press back: what it was asked of may have moved.
  useEffect(() => { if (why !== undefined) setSure(false); }, [why]);
  // The place goes back to the button that asked once more.
  const cancel = () => { setSure(false); hold(); keyTo(() => box.current?.querySelector<HTMLElement>("[data-yes]")); };
  const brief = ask.brief !== undefined && opened !== undefined;
  // Its answers are under the changes then: one place, one main button.
  const reading = all.shows?.ask === ask.id;
  const view = (path?: string) => void openView(ask, from).then(() => path && requestAnimationFrame(() => document.querySelector(`.n-view [data-file="${CSS.escape(path)}"]`)?.scrollIntoView({ block: "start" })));
  const writing = all.writing[ask.id];
  const draft = all.drafts[ask.id] ?? "";
  const write = (on: boolean) => { asked.current = on; put((was) => ({ writing: { ...was.writing, [ask.id]: on } })); if (!on) keyTo(() => box.current?.querySelector<HTMLElement>("[data-write]")); };
  const send = () => void (draft.trim() && act(ask, "send", "Sending", "Answered", () => wait(90)));
  return (
    <article ref={box} className="n-ask" data-kind={ask.kind} data-ask={ask.id} aria-label={ask.short}>
      <div className="n-q">
        <h3><Rich text={ask.q} /></h3>
        {ask.until !== undefined && <Left until={ask.until} />}
        {close && <Icon size="sm" aria-label={last ? "Close" : "Fold this ask"} excludeFromTabOrder icon={<X aria-hidden="true" />} onPress={() => { if (!tooSoon()) close(); }} />}
      </div>
      {(from === "asks" || ask.where || ask.same || ask.details) && <p className="n-by n-who">
        {ask.where && <span>{ask.where}</span>}
        {ask.same ? <span>{ask.same} chats ask the same</span> : from === "pane" ? inPane && <span className="n-fact"><Rich text={inPane.says} /></span> : chat
          ? <Tooltip tip={`Asked by ${chat.name}. Open the chat`}><button type="button" className="n-chat" onClick={() => openChat(chat.id)}>{chat.name}</button></Tooltip>
          : !ask.where && <span>This project</span>}
        {ask.details && <button type="button" className="n-more" aria-expanded={details} onClick={() => setDetails(!details)}>Details<ChevronRight aria-hidden="true" /></button>}
      </p>}
      {ask.words && <p>{ask.words}</p>}
      {ask.facts?.filter((one) => one !== inPane).map((one) => (opened && one.says.startsWith("You haven't") ? null : <p key={one.says} data-warn={one.warn || undefined}>{one.warn && <Shape state="stuck" alone />}<span><Rich text={one.says} /></span></p>))}
      {ask.command && <code className="n-command">{ask.command.split(" ").map((one, at) => <Fragment key={at}>{at > 0 && " "}<span>{one}</span></Fragment>)}</code>}
      {ask.rules && <dl className="n-rules">{ask.rules.map(([what, says]) => <div key={what}><dt>{what}</dt><dd>{says}</dd></div>)}</dl>}
      {!small && files.length > 0 && <Files files={files} press={view} />}
      {small && files.map((one) => <div key={one.path} className="n-small"><FileLine file={one} /><Said file={one} /><Lines lines={one.lines} /></div>)}
      {ask.kind === "push" && !small && (ask.others?.length ?? 0) > 0 && <p>And {ask.others!.length} other files that differ from <code>main</code>.</p>}
      {ask.quote && <Words text={ask.quote} label={ask.kind === "merge" ? "Its title" : "The chat says"} />}
      {ask.signIn && <p data-warn=""><Shape state="stuck" alone /><span>It needs your sign-in that allows CI files, and that is not made yet.</span></p>}
      {opened && !brief && <p className="n-by">{reading ? "You are reading its changes. The answers are under them." : missed.length > 0 ? `Opened at ${opened.at}. ${missed.length} of ${files.length} CI files not in view yet.` : `Opened at ${opened.at}.${ask.kind === "push" && switches.flow === "b" ? " There is no undo." : ""}`}</p>}
      {brief && <div className="n-brief">{ask.brief!.map((one, at) => <p key={at}>{one || "\u00a0"}</p>)}</div>}
      {ask.brief && !opened && <p>Its brief: {ask.brief.length} lines.</p>}
      {!reading && (
        <div className="n-foot">
          {why && <Trouble says={why} />}
          {sure ? <OnceMore ask={ask} cancel={cancel} /> : ask.kind === "question" ? (writing ? (
            <form className="n-reply" onSubmit={(event) => { event.preventDefault(); send(); }}>
              <textarea ref={(on) => { if (on && asked.current) { asked.current = false; on.focus(); on.setSelectionRange(draft.length, draft.length); } }} aria-label="Your answer" rows={3} value={draft}
                onChange={(event) => { const text = event.target.value; put((was) => ({ drafts: { ...was.drafts, [ask.id]: text } })); }}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); send(); }
                  if (event.key === "Escape") { event.stopPropagation(); write(false); }
                }} />
              <Answers ask={ask}>
                <AskAct ask={ask} name="send" says="Send" working="Sending" variant={draft.trim() ? "primary" : "secondary"} unavailable={!draft.trim()} press={send} />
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
              {ask.signIn && <AskAct ask={ask} name="signin" variant="primary" says="Allow CI files" working="Opening the forge" press={() => act(ask, "signin", "Opening the forge", null, async () => { await wait(1200); put((was) => ({ asks: was.asks.map((one) => (one.id === ask.id ? { ...one, signIn: false } : one)) })); })} />}
              {(ask.files ?? ask.others) && !small && <AskAct ask={ask} name="view" data-yes={waits || undefined} says="View changes" working="Reading" press={() => view()} />}
              {ask.brief && !opened && <Button onPress={() => open_(ask.id)}>Read the brief</Button>}
              {yes && !waits && !ask.signIn && (again
                ? <Button data-yes="" variant={weight(yes.variant)} onPress={() => { if (tooSoon()) return; hold(); put((was) => ({ presses: was.presses + 1 })); setSure(true); }}>{`${yes.says}…`}</Button>
                : <AskAct ask={ask} name="yes" data-yes="" variant={weight(yes.variant)} says={yes.says} working={yes.working} press={() => (ask.settings ? put({ settings: "row" }) : answerYes(ask))} />)}
              {no && <AskAct ask={ask} name="no" data-no="" says={no.says} press={() => answerNo(ask)} />}
              {ask.go && <Button variant="ghost" onPress={ask.go.act}>{ask.go.says}</Button>}
              {ask.more && (
                <MenuTrigger>
                  <Button>Other…</Button>
                  <Menu aria-label="Other answers" onAction={(key) => void act(ask, "more", String(key), String(key), () => wait(90))}>{ask.more.map((one) => <MenuItem key={one} id={one}>{one}</MenuItem>)}</Menu>
                </MenuTrigger>
              )}
            </Answers>
          )}
        </div>
      )}
      {details && <dl className="n-details">{ask.details!.map(([what, says]) => <div key={what}><dt>{what}</dt><dd>{says}</dd></div>)}</dl>}
    </article>
  );
}
/** Allow and Deny weigh the same: neither is the answer purlis would like. */
const weight = <T extends string>(variant: T) => (variant === "grants" && switches.weight === "same" ? "secondary" : variant);
const Counts = ({ file }: { file: FileChange }) => <span className="n-counts"><span>+{file.plus}</span> <span>−{file.minus}</span></span>;
/** What it changes in when it runs, what it may do and which secrets it gets, under its name. */
const Said = ({ file }: { file: FileChange }) => file.says.map((one) => <p key={one} className="n-said" data-warn=""><Shape state="stuck" alone /><span><Rich text={one} /></span></p>);
const FileLine = ({ file, says, press }: { file: FileChange; says?: string; press?: () => void }) => <p className="n-file"><FileName path={file.path} says={says} press={press} /> <Counts file={file} /></p>;
/** What changes a trigger, a permission or a secret comes first, in the card and in the changes. */
const graveFirst = (files: readonly FileChange[]) => [...files].sort((a, b) => Number(b.says.length > 0) - Number(a.says.length > 0));
/** Every file by name, those that change a trigger, a permission or a secret first. Files of one
 *  folder say it once, so each name is a row of its own. */
function Files({ files, press }: { files: readonly FileChange[]; press: (path: string) => void }) {
  const by = new Map<string, FileChange[]>();
  for (const one of files) { const folder = one.path.match(/^(?:[^/]+\/){1,2}/)?.[0] ?? ""; by.set(folder, [...(by.get(folder) ?? []), one]); }
  return [...by].map(([folder, some]) => {
    const list = graveFirst(some);
    // One short path stands whole on its own row.
    const alone = list.length === 1 && list[0].path.length <= 30;
    return <div key={folder} className="n-folder" data-one={alone || undefined}>{!alone && folder && <p><code>{folder}</code></p>}{list.map((one) => <Fragment key={one.path}><FileLine file={one} says={alone ? one.path : one.path.slice(folder.length)} press={() => press(one.path)} /><Said file={one} /></Fragment>)}</div>;
  });
}
export function Lines({ lines }: { lines: readonly string[] }) {
  return (
    <div className="n-lines" role="group" aria-label="Changed lines">
      {lines.map((one, at) => <div key={at} data-is={one[0] === "+" ? "new" : one[0] === "-" ? "gone" : undefined}><i>{one[0] === " " ? "\u00a0" : one[0] === "-" ? "−" : "+"}</i><span>{one.slice(1) || "\u00a0"}</span></div>)}
    </div>
  );
}

// ---- The main area ------------------------------------------------------------------------------
/** Which CI files have been in view, every row of each: gone past by a jump to the end is not seen. */
function useSeen(ask: Ask, box: React.RefObject<HTMLElement | null>, ready: boolean) {
  const had = useRef(new Map<string, [number, number]>());
  const look = useCallback(() => {
    const view = box.current?.getBoundingClientRect();
    if (!view || view.height < 40) return;
    const now: string[] = [];
    for (const el of box.current!.querySelectorAll<HTMLElement>("[data-ci]")) {
      const at = el.getBoundingClientRect();
      const from = Math.max(view.top, at.top) - at.top, to = Math.min(view.bottom, at.bottom) - at.top;
      if (to - from < 1) continue;
      const key = `${el.dataset.file}#${el.dataset.lines}`;
      const was = had.current.get(key) ?? [from, to];
      // Only what touches what was read before adds to it.
      const next: [number, number] = to < was[0] - 1 || from > was[1] + 1 ? [from, to] : [Math.min(was[0], from), Math.max(was[1], to)];
      had.current.set(key, next);
      if (next[0] <= 2 && next[1] >= at.height - 2) now.push(el.dataset.file!);
    }
    put((all) => { const mine = all.seen[ask.id] ?? []; return now.every((one) => mine.includes(one)) ? {} : { seen: { ...all.seen, [ask.id]: [...new Set([...mine, ...now])] } }; });
  }, [ask.id, box]);
  useEffect(() => {
    if (!ready) return undefined;
    const el = box.current!;
    look();
    el.addEventListener("scroll", look);
    const seen = new ResizeObserver(look);
    seen.observe(el);
    return () => { el.removeEventListener("scroll", look); seen.disconnect(); };
  }, [look, ready, ask.files, box]);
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
  useSeen(ask, scroll, opened !== undefined);
  useEffect(() => { if (why !== undefined) setSure(false); }, [why]);
  const push = ask.kind === "push";
  const straight = push && switches.flow === "b";
  const leave = () => { put({ shows: null }); keyTo(() => firstOf(document.querySelector(`[data-ask="${ask.id}"]`))); setTimeout(() => { if (document.activeElement === document.body) goBack(); }, 200); };
  useEffect(() => { scroll.current?.focus(); }, []);
  const yes = ask.yes!;
  const files = ask.files ?? [];
  const others = ask.others ?? [];
  const left = push ? unseen(ask) : [];
  const into = ask.q.split("`")[1];
  const show = (path: string) => { scroll.current!.querySelector(`[data-file="${CSS.escape(path)}"]`)?.scrollIntoView({ block: "start" }); };
  return (
    <section ref={box} className="n-view" aria-label="Changes" onKeyDown={(event) => { if (event.key === "Escape" && !event.defaultPrevented) { event.stopPropagation(); if (sure) setSure(false); else leave(); } }}>
      <header>
        <Icon aria-label="Back to the ask" icon={<ArrowLeft aria-hidden="true" />} onPress={leave} />
        <h2>{push ? <>What goes to <code>{into}</code></> : <Rich text={ask.q.replace("?", "")} />}</h2>
      </header>
      <div ref={scroll} className="n-view-scroll" tabIndex={0} role="region" aria-label="Changed files">
        <div className="n-view-in">
          {files.length > 0 && <h3>{files.length === 1 ? "The CI file" : `${files.length} CI files`}</h3>}
          {graveFirst(files).map((one) => <div key={one.path} className="n-change" data-ci="" data-file={one.path} data-lines={one.lines.length}><FileLine file={one} /><Said file={one} /><Lines lines={one.lines} /></div>)}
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
        {sure ? <OnceMore ask={ask} cancel={() => { setSure(false); hold(); }} /> : (
          <>
            {straight && opened && (left.length > 0 ? (
              <p className="n-again n-unseen">Push comes once every CI file has been in view. Not yet: {left.map((one, at) => <span key={one.path} className="n-whole"><button type="button" className="n-link" aria-label={`Show ${one.path}`} onClick={() => show(one.path)}>{inMiddle(one.path.split("/").slice(-1)[0] === "action.yml" ? one.path.split("/").slice(-2).join("/") : one.path.split("/").at(-1)!, 28)}</button>{at < left.length - 1 && ","} </span>)}</p>
            ) : <p className="n-again">Pushes {files.length} CI {files.length === 1 ? "file" : "files"} and {others.length} others to <code>{into}</code> on {ask.where}. There is no undo.</p>)}
            <Answers ask={ask}>
              {opened === undefined
                ? <AskAct ask={ask} name="view" says="Read the new lines" working="Reading" press={() => void openView(ask, all.shows?.from ?? "asks").then(() => { show(".github/workflows/ci.yml"); scroll.current?.focus(); })} />
                : ask.signIn ? <span className="n-by">Push waits for your sign-in that allows CI files.</span>
                : straight || all.works[ask.id]?.act === "yes" ? <AskAct ask={ask} name="yes" data-yes="" variant={yes.variant} says={yes.says} working={yes.working} unavailable={left.length > 0} press={() => { if (unseen(ask).length === 0) void answerYes(ask); }} />
                : <Button data-yes="" variant={yes.variant} unavailable={left.length > 0} onPress={() => { if (tooSoon()) return; hold(); put((was) => ({ presses: was.presses + 1 })); setSure(true); }}>{`${yes.says}…`}</Button>}
              {ask.no && <AskAct ask={ask} name="no" data-no="" says={ask.no.says} press={() => answerNo(ask)} />}
            </Answers>
          </>
        )}
      </footer>
    </section>
  );
}
