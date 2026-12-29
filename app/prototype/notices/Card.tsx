// PROTOTYPE (#10907), throwaway: never merged. One ask, by the rule of #10969: the question, where
// and who, what a yes does, what it changes, the chat's own words, the answers. Nothing scrolls in
// it, and nothing is cut: a thing is whole, or named with its size.
import { Fragment, useEffect, useRef, useState } from "react";
import { ArrowLeft, ChevronRight, X } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { Menu, MenuItem, MenuTrigger } from "../../src/ui/menu/Menu";
import { Shape } from "../calm/Shape";
import { openChat } from "../whole/store";
import { Icon, useAll } from "../whole/ui";
import { Act, OneAtATime, wait } from "./Act";
import { CI_MOVED, put, q, useQ, type Ask, type FileChange } from "./queue";
import { switches } from "./switches";

/** Words in backticks are code. A long name may break after a slash or a hyphen. */
export function Rich({ text }: { text: string }) {
  return text.split("`").map((one, at) => (at % 2 ? <code key={at}><Breaks text={one} /></code> : <Fragment key={at}>{one}</Fragment>));
}
const Breaks = ({ text }: { text: string }) => text.split(/(?<=[/])/).map((one, at) => <Fragment key={at}>{at > 0 && <wbr />}{one}</Fragment>);
const total = (files: readonly FileChange[] = []) => files.reduce((sum, one) => sum + one.lines.length, 0);
/** A change this short stands whole in its card. */
export const isSmall = (ask: Ask) => ask.files !== undefined && (ask.others?.length ?? 0) === 0 && total(ask.files) <= 6;
const clock = () => new Date().toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });

/** The seconds left, drawn by itself so a card is not drawn again each second. */
export function Left({ until, says = " left" }: { until: number; says?: string }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => { const timer = setInterval(() => setNow(Date.now()), 1000); return () => clearInterval(timer); }, []);
  const s = Math.max(0, Math.ceil((until - now) / 1000));
  return <span className="n-left" data-soon={s <= 15 || undefined}>{s >= 120 ? `${Math.round(s / 60)} min` : `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`}{says}</span>;
}

/** What the forge says as a press reads it again: nothing when all is as it was shown. */
function readAgain(ask: Ask): string | undefined {
  const { moved, lines } = q().forge;
  if (moved === null || ask.kind !== "push") return undefined;
  if (moved === "same") {
    put({ forge: { lines, moved: null } });
    return "main moved. The changed lines are the same as you opened. Nothing was pushed yet.";
  }
  const { [ask.id]: _gone, ...opened } = q().opened;
  put((s) => ({
    forge: { lines: lines + 1, moved: null }, opened,
    asks: s.asks.map((one) => (one.id === ask.id ? { ...one, files: one.files?.map((file) => (file.path === CI_MOVED.path ? CI_MOVED : file)) } : one)),
  }));
  return "The branch moved, and its lines are others now. Nothing was pushed. Open the changes again.";
}
/** Opening the changes is the first press: it reads the forge again too. */
export async function openView(ask: Ask, what: "changes" | "brief") {
  await wait(what === "changes" ? 420 : 40);
  readAgain(ask);
  put((s) => ({ shows: { ask: ask.id, what }, opened: { ...s.opened, [ask.id]: { at: clock(), lines: s.forge.lines } } }));
}
async function perform(ask: Ask): Promise<string | void> {
  await wait(ask.yes!.ms);
  const moved = readAgain(ask);
  if (moved) return moved;
  if (ask.refuses) {
    const why = ask.refuses;
    put((s) => ({ asks: s.asks.map((one) => (one.id === ask.id ? { ...one, refuses: undefined } : one)) }));
    return why;
  }
}

export function Trouble({ says }: { says: string }) {
  return <p className="n-trouble" role="alert"><Shape state="failed" alone /><span>{says}</span></p>;
}
/** Asked once more, in the same place, with the keyboard on Cancel. */
function OnceMore({ ask, answered, cancel, refused }: { ask: Ask; answered: (says: string) => void; cancel: () => void; refused: (why: string) => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => box.current?.querySelector<HTMLElement>("[data-cancel]")?.focus(), []);
  const yes = ask.yes!;
  return (
    <>
      <p className="n-again" role="status"><Rich text={yes.again ?? `${ask.q} There is no undo.`} /></p>
      <div className="w-answers" ref={box}>
        <Act variant={yes.variant} says={yes.says} working={yes.working} onRefused={refused} work={async () => { const why = await perform(ask); if (why) return why; answered(yes.done); }} />
        <Button data-cancel="" onPress={cancel}>Cancel</Button>
      </div>
    </>
  );
}

export type CardProps = {
  ask: Ask;
  /** Answered: what was done, in purlis's words. */
  answered: (says: string, ask: Ask) => void;
  /** Its head is a row it closes by. */
  close?: () => void;
  bare?: boolean;
};
export function AskCard({ ask, answered, close, bare }: CardProps) {
  const s = useAll();
  const all = useQ();
  const [sure, setSure] = useState(false);
  const [why, setWhy] = useState<string>();
  const [details, setDetails] = useState(false);
  const [reply, setReply] = useState("");
  const [other, setOther] = useState(false);
  const box = useRef<HTMLElement>(null);
  const chat = ask.chat === null ? undefined : s.chats[ask.chat];
  const opened = all.opened[ask.id];
  const small = isSmall(ask);
  const { yes, no } = ask;
  const waits = yes?.opens !== undefined && opened === undefined;
  // Two presses for a push at least: B opens the change first, so its yes needs no second one.
  const again = yes?.again !== undefined || (ask.kind === "push" && (switches.flow === "a" || small));
  const files = ask.files ?? [];
  const shownFiles = files.length > 3 ? files.slice(0, 2) : files;
  const done = (says: string) => answered(says, ask);
  const refused = (one: string) => { setSure(false); setWhy(one); };
  // The place goes back to the button that asked once more.
  const cancel = () => { setSure(false); requestAnimationFrame(() => box.current?.querySelector<HTMLElement>("[data-yes]")?.focus()); };
  const brief = ask.brief !== undefined && opened !== undefined;
  // Its answers are under the changes then: one place, one main button.
  const reading = all.shows?.ask === ask.id;
  return (
    <article ref={box} className="n-ask" data-kind={ask.kind} data-bare={bare || undefined} data-ask={ask.id} aria-label={ask.short}>
      <div className="n-q">
        <h3><Rich text={ask.q} /></h3>
        {close && <Icon size="sm" aria-label="Fold this ask" excludeFromTabOrder icon={<X aria-hidden="true" />} onPress={close} />}
      </div>
      {ask.same
        ? <p className="n-by">{ask.same} chats ask the same</p>
        : (chat || ask.where) && (
          <p className="n-by">
            {ask.where}{ask.where && chat && ", "}
            {chat && <button type="button" className="n-chat" onClick={() => openChat(chat.id)}>{ask.where ? `asked by ${chat.name}` : chat.name}</button>}
            {ask.until !== undefined && <>{", "}<Left until={ask.until} /></>}
          </p>
        )}
      {ask.words && <p>{ask.words}</p>}
      {ask.facts?.map((one) => (opened && one.says.startsWith("You haven't") ? null : <p key={one.says} data-warn={one.warn || undefined}>{one.warn && <Shape state="stuck" alone />}<span><Rich text={one.says} /></span></p>))}
      {ask.command && <code className="n-command">{ask.command}</code>}
      {ask.rules && <dl className="n-rules">{ask.rules.map(([what, says]) => <div key={what}><dt>{what}</dt><dd>{says}</dd></div>)}</dl>}
      {!small && <Files files={shownFiles} />}
      {small && files.map((one) => <div key={one.path} className="n-small"><FileLine file={one} /><Lines lines={one.lines} /></div>)}
      {files.length > shownFiles.length && <p>{files.length - shownFiles.length} more CI files</p>}
      {ask.kind === "push" && !small && (ask.others?.length ?? 0) > 0 && <p>{ask.others!.length} other files differ from <code>main</code> too.</p>}
      {ask.quote && <Quote text={ask.quote} is={ask.kind === "merge" ? "Title, as written" : "Message, from the chat"} />}
      {ask.signIn && <p data-warn=""><Shape state="stuck" alone /><span>It needs your sign-in that allows CI files, and that is not made yet.</span></p>}
      {opened && !brief && <p className="n-by">{reading ? "You are reading its changes. The answers are under them." : `Opened at ${opened.at}.${ask.kind === "push" && switches.flow === "b" ? " There is no undo." : ""}`}</p>}
      {brief && <div className="n-brief">{ask.brief!.map((one, at) => <p key={at}>{one || "\u00a0"}</p>)}</div>}
      {ask.brief && !opened && <p>Its brief: {ask.brief.length} lines.</p>}
      {!reading && <OneAtATime>
        <div className="n-foot">
          {why && <Trouble says={why} />}
          {sure ? <OnceMore ask={ask} answered={done} refused={refused} cancel={cancel} /> : ask.kind === "question" ? (
            <>
              {!other && (
                <div className="w-answers" data-choices="">
                  {ask.choices!.map((one) => <Act key={one} says={one} work={async () => { await wait(90); done(`Answered: ${one}`); }} />)}
                  <Button variant="ghost" onPress={() => setOther(true)}>Write an answer…</Button>
                </div>
              )}
              {other && (
                <form className="n-reply" onSubmit={(event) => { event.preventDefault(); if (reply.trim()) done("Answered"); }}>
                  <textarea autoFocus aria-label="Your answer" rows={3} value={reply} onChange={(event) => setReply(event.target.value)} onKeyDown={(event) => {
                    if (event.key === "Enter" && !event.shiftKey) { event.preventDefault(); if (reply.trim()) done("Answered"); }
                    if (event.key === "Escape") { event.stopPropagation(); setOther(false); requestAnimationFrame(() => box.current?.querySelector<HTMLElement>(".w-answers button")?.focus()); }
                  }} />
                  <div className="w-answers"><Button type="submit" variant={reply.trim() ? "primary" : "secondary"} unavailable={!reply.trim()}>Send</Button><Button onPress={() => setOther(false)}>Cancel</Button></div>
                </form>
              )}
            </>
          ) : (
            <div className="w-answers">
              {ask.signIn && <Act variant="primary" says="Allow CI files" working="Opening the forge" work={async () => { await wait(1200); put((was) => ({ asks: was.asks.map((one) => (one.id === ask.id ? { ...one, signIn: false } : one)) })); }} />}
              {(ask.files ?? ask.others) && !small && (
                <Act variant="secondary" data-yes={waits || undefined} says="View changes" working="Reading" work={() => { setWhy(undefined); return openView(ask, "changes"); }} />
              )}
              {ask.brief && !opened && <Act variant="secondary" says="Read the brief" work={() => put((was) => ({ opened: { ...was.opened, [ask.id]: { at: clock(), lines: 1 } } }))} />}
              {yes && !waits && !ask.signIn && (again
                ? <Button data-yes="" variant={yes.variant} onPress={() => { put((was) => ({ presses: was.presses + 1 })); setWhy(undefined); setSure(true); }}>{`${yes.says}…`}</Button>
                : <Act data-yes="" variant={yes.variant} says={yes.says} working={yes.working} onRefused={setWhy} work={async () => {
                    setWhy(undefined);
                    if (ask.settings) return put({ settings: "row" });
                    const one = await perform(ask);
                    if (one) return one;
                    done(yes.done);
                  }} />)}
              {no && <Act data-no="" says={no.says} work={async () => { await wait(60); done(no.done); }} />}
              {ask.more && (
                <MenuTrigger>
                  <Button>Other…</Button>
                  <Menu aria-label="Other answers" onAction={(key) => done(String(key))}>{ask.more.map((one) => <MenuItem key={one} id={one}>{one}</MenuItem>)}</Menu>
                </MenuTrigger>
              )}
              {ask.details && <Button variant="ghost" aria-expanded={details} className="n-more" onPress={() => setDetails(!details)}>Details<ChevronRight aria-hidden="true" /></Button>}
            </div>
          )}
        </div>
      </OneAtATime>}
      {details && <dl className="n-details">{ask.details!.map(([what, says]) => <div key={what}><dt>{what}</dt><dd>{says}</dd></div>)}</dl>}
    </article>
  );
}
/** Past two rows it is named with its size, and one press shows it whole. */
function Quote({ text, is }: { text: string; is: string }) {
  const [whole, setWhole] = useState(false);
  if (text.length > 64 && !whole) return <p>{is}: {text.length} letters. <button type="button" className="n-link" onClick={() => setWhole(true)}>Show it</button></p>;
  return <p>{is}: “{text}”</p>;
}
const Counts = ({ file }: { file: FileChange }) => <span className="n-counts"><span>+{file.plus}</span> <span>−{file.minus}</span></span>;
/** Files of one folder say it once, so each name is a row of its own. */
function Files({ files }: { files: readonly FileChange[] }) {
  const folder = files[0]?.path.replace(/[^/]+$/, "");
  if (files.length < 2 || !files.every((one) => one.path.replace(/[^/]+$/, "") === folder)) return files.map((one) => <FileLine key={one.path} file={one} />);
  return <div className="n-folder"><p><code>{folder}</code></p>{files.map((one) => <FileLine key={one.path} file={{ ...one, path: one.path.slice(folder.length) }} />)}</div>;
}
const FileLine = ({ file }: { file: FileChange }) => <p className="n-file"><code><Breaks text={file.path} /></code> <Counts file={file} /></p>;
export function Lines({ lines }: { lines: readonly string[] }) {
  return (
    <div className="n-lines" role="group" aria-label="Changed lines">
      {lines.map((one, at) => <div key={at} data-is={one[0] === "+" ? "new" : one[0] === "-" ? "gone" : undefined}><i>{one[0] === " " ? "\u00a0" : one[0] === "-" ? "−" : "+"}</i><span>{one.slice(1) || "\u00a0"}</span></div>)}
    </div>
  );
}

// ---- The main area ------------------------------------------------------------------------------
/** Every line, read where there is room, with the answers always in sight at its foot. */
export function Changes({ ask, answered }: { ask: Ask; answered: CardProps["answered"] }) {
  const [sure, setSure] = useState(false);
  const [why, setWhy] = useState<string>();
  const [open, setOpen] = useState<string[]>([]);
  const all = useQ();
  const box = useRef<HTMLElement>(null);
  const opened = all.opened[ask.id];
  const push = ask.kind === "push";
  const straight = push && switches.flow === "b";
  const leave = () => {
    put({ shows: null });
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-ask="${ask.id}"] .w-answers button`)?.focus());
  };
  useEffect(() => box.current?.querySelector<HTMLElement>(".n-view-scroll")?.focus(), []);
  const yes = ask.yes!;
  const done = (says: string) => { put({ shows: null }); answered(says, ask); };
  const refused = (one: string) => { setSure(false); setWhy(one); };
  const files = ask.files ?? [];
  const others = ask.others ?? [];
  const into = ask.q.split("`")[1];
  return (
    <section ref={box} className="n-view" aria-label="Changes" onKeyDown={(event) => { if (event.key === "Escape" && !event.defaultPrevented) { event.stopPropagation(); if (sure) setSure(false); else leave(); } }}>
      <header>
        <Icon aria-label="Back to the ask" icon={<ArrowLeft aria-hidden="true" />} onPress={leave} />
        <h2>{push ? <>What goes to <code>{into}</code></> : <Rich text={ask.q.replace("?", "")} />}</h2>
      </header>
      <div className="n-view-scroll" tabIndex={0} role="region" aria-label="Changed files">
        <div className="n-view-in">
          {files.length > 0 && <h3>{files.length === 1 ? "The CI file" : `${files.length} CI files`}</h3>}
          {files.map((one) => <div key={one.path} className="n-change"><FileLine file={one} /><Lines lines={one.lines} /></div>)}
          {others.length > 0 && <h3>{files.length > 0 ? `${others.length} other files that differ from main` : `${others.length} files`}</h3>}
          {others.map((one) => (
            <div key={one.path} className="n-change" data-folded={!open.includes(one.path) || undefined}>
              <button type="button" aria-expanded={open.includes(one.path)} onClick={() => setOpen(open.includes(one.path) ? open.filter((was) => was !== one.path) : [...open, one.path])}>
                <ChevronRight aria-hidden="true" /><FileLine file={one} />
              </button>
              {open.includes(one.path) && <Lines lines={one.lines} />}
            </div>
          ))}
        </div>
      </div>
      <OneAtATime>
        <footer>
          {why && <Trouble says={why} />}
          {sure ? <OnceMore ask={ask} answered={done} refused={refused} cancel={() => setSure(false)} /> : (
            <>
              {straight && opened && <p className="n-again">Pushes {files.length} CI files and {others.length} others to <code>{into}</code> on {ask.where}. There is no undo.</p>}
              <div className="w-answers">
                {opened === undefined
                  ? <Act variant="secondary" says="Open the new changes" working="Reading" work={() => { setWhy(undefined); return openView(ask, "changes"); }} />
                  : ask.signIn ? <span className="n-by">Push waits for your sign-in that allows CI files.</span>
                  : straight ? <Act variant={yes.variant} says={yes.says} working={yes.working} onRefused={refused} work={async () => { setWhy(undefined); const one = await perform(ask); if (one) return one; done(yes.done); }} />
                  : <Button variant={yes.variant} onPress={() => { put((was) => ({ presses: was.presses + 1 })); setWhy(undefined); setSure(true); }}>{`${yes.says}…`}</Button>}
                {ask.no && <Act says={ask.no.says} work={async () => { await wait(60); done(ask.no!.done); }} />}
              </div>
            </>
          )}
        </footer>
      </OneAtATime>
    </section>
  );
}
