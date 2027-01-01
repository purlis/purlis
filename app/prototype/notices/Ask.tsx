// PROTOTYPE (#10907), throwaway: never merged. One ask as one calm shape, the same for every kind:
// what happens, to what, the gravest thing, one folded row, who asks, and the answers on one line:
// yes, no, then what else. What has to be read first is the first answer until it was read, so every
// grave yes is two presses. It needs `queue`, `place` and `ask.css`, and nothing of a page.
import { askerOf, placeOf } from "../whole/place";
import { Component, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ChevronRight, GitMerge, Globe, KeyRound, LogIn, MessageCircle, Package, Pause, Save, Send, Server, Shield, Tag, Terminal, Upload, X, type LucideIcon } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { Menu, MenuItem, MenuTrigger } from "../../src/ui/menu/Menu";
import { Mark } from "../calm/parts";
import { Select } from "../../src/ui/select/Select";
import { TextField } from "../../src/ui/field/Field";
import { keyTo as goOn, openChat } from "../whole/store";
import { Icon, useAll, useLook } from "../whole/ui";
import { AskAct } from "./Act";
import { AfterStop, NotYet, Answers, Breaks, Command, Files, LastCard, Left, Lines, OnceMore, Rich, Trouble, useHeard, useKept, useWhy, Warn, weight, type CardProps, raw } from "./Card";
import { faceOf, isSmall, liesIn, riskOf, withheldOf } from "./face";
import { plain } from "./raw";
import { keyOf, useSeen } from "./sight";
import { Changed } from "./Changed";
import { byKey, hold, keyTo, STEP } from "./place";
import { Alike, likeOf, New, Often } from "../one/leaders";
import { act, readAgain, holds, waited, lasting, no as answerNo, opened as wasOpened, openView, put, readFirst, unread, unsure, useQ, wait, q, resting, yes as answerYes, type Ask, isHeld } from "./queue";
import { switches } from "./switches";

/** How long a wider yes holds: said in the menu, in the second question and after it (59.6). */
const holdsFor = (says: string) => (/task/i.test(says) ? "until the task ends" : "until you take it back in Settings");
/** All that tells one kind from another beside its words. */
const ICON: Record<string, LucideIcon> = { push: Upload, merge: GitMerge, tag: Tag, release: Package, permission: Terminal, reach: Globe, run: KeyRound, login: LogIn, question: MessageCircle, secret: KeyRound, dispatch: Send, policy: Shield, loosen: Shield, save: Save, stopped: Pause, runner: Server, settings: Shield };
/** `look`: a, b or c for the calm shape, `last` for the card before it; the bar's switch when left out. */
export function AskCard({ look = switches.look, ...rest }: CardProps & { look?: string }) {
  const gone = useAll().chats[rest.ask.chat ?? ""] === undefined && rest.ask.chat !== null;
  const plain = <NotDrawn ask={rest.ask} why={gone ? "Its chat is gone" : "It can't be shown"} />;
  if (gone && !rest.ask.lost) return <Gone ask={rest.ask} />;
  return rest.ask.lost ? plain : <Alone instead={plain}>{look === "last" ? <LastCard {...rest} /> : <Calm {...rest} look={look} />}</Alone>;
}
/** One broken ask never takes the list away: it is a row that says so, with No, and the others stand. */
export class Alone extends Component<{ instead: ReactNode; children: ReactNode }, { broke: boolean }> {
  state = { broke: false };
  static getDerivedStateFromError() { return { broke: true }; }
  render() { return this.state.broke ? this.props.instead : this.props.children; }
}
/** Its chat is gone: the same card, with one line more and one way out (70.9, 51.4). */
function Gone({ ask }: { ask: Ask }) {
  const Kind = ICON[ask.kind] ?? Shield, face = faceOf(ask);
  return (
    <article className="n-ask n-one" data-look="a" data-four="" data-kind={ask.kind} data-ask={ask.id} data-gone="" data-rest="" tabIndex={-1}>
      <div className="n-q"><Kind className="n-kind" aria-hidden="true" /><h3><Rich text={face.code && face.what ? face.title : face.line} /></h3></div>
      {face.what && face.code && <p className="n-what" data-code=""><Command text={face.what} /></p>}
      <p className="n-note">Its chat is gone. {ask.kind === "push" ? "Nothing will be pushed." : "Nothing waits for it."}</p>
      <div className="n-foot"><div className="n-foot-in"><div className="w-answers"><Button data-no="" onPress={() => answerNo(ask)}>Dismiss</Button></div></div></div>
    </article>
  );
}
const NotDrawn = ({ ask, why }: { ask: Ask; why: string }) => (
  <article className="n-ask n-one" data-look="a" data-kind={ask.kind} data-ask={ask.id} data-lost="" data-rest="" tabIndex={-1}>
    <header><h3>{ask.short.replace(/`/g, "")}</h3></header>
    <p className="n-more">{why}. It can only be answered with No.</p>
    <footer className="w-answers"><Button data-no="" onPress={() => answerNo(ask)}>{ask.no?.says ?? "No"}</Button></footer>
  </article>
);

/** What a merge, a tag or a release would act on is read again at the first press, and its No waits as its yes does (180). */
const READ_AGAIN = ["merge", "tag", "release"];
/** An address, and in it strongly whose it is. */
function Owned({ text }: { text: string }) {
  const [, before = "", owner = "", after = ""] = /^((?:[^./\s,]+\.)*?)([^./\s,]+\.[^./\s,]+)(?=[/,\s]|$)([\s\S]*)$/.exec(text) ?? [];
  return owner ? <>{before}<b className="n-owner">{owner}</b><Breaks text={after} /></> : <Breaks text={text} />;
}
/** Who asks, and since when or until when. Its name has a tooltip only when it is cut. */
function Asker({ ask }: { ask: Ask }) {
  const s = useAll();
  const { theme } = useLook();
  const name = useRef<HTMLButtonElement>(null);
  const [cut, setCut] = useState(false);
  const chat = ask.chat === null ? undefined : s.chats[ask.chat];
  useLayoutEffect(() => {
    const el = name.current;
    if (!el) return undefined;
    const seen = new ResizeObserver(() => setCut(el.scrollWidth > el.clientWidth + 1));
    seen.observe(el);
    return () => seen.disconnect();
  }, [chat?.name]);
  const drawn = chat && <button ref={name} type="button" className="n-asker-name" aria-label={`Asked by ${chat.name}`} aria-description="Opens the chat" onClick={() => openChat(chat.id)} dir="auto">{plain(chat.name) || "No name"}</button>;
  const by = chat && askerOf(s, chat);
  // Asked before in the same words: a circle shows here first.
  const nth = ask.command === undefined ? 1 : 1 + q().ended.filter((one) => one.how === "answered" && one.ask.chat === ask.chat && one.ask.command === ask.command).length;
  return (
    <>
    {nth > 1 && <p className="n-nth" data-heard="">{nth === 2 ? "2nd" : nth === 3 ? "3rd" : `${nth}th`} time in this chat</p>}
    <p className="n-asker" data-heard="">
      {ask.same ? <span className="one-same">{ask.same} chats ask the same: {[chat, ...Object.values(s.chats).filter((one) => chat && one.id !== chat.id && one.project === chat.project && one.ws === chat.ws)].slice(0, ask.same).map((one) => one?.name).join(", ")}</span> : chat ? <><Mark who={chat.who} theme={theme} />{cut ? <Tooltip tip={chat.name}>{drawn!}</Tooltip> : drawn}{placeOf(s, chat) && <span className="n-asker-ws">in {chat.ws}</span>}</> : <span>This project</span>}
      {ask.until !== undefined ? <Left until={ask.until} /> : <span className="n-asker-time">{holds(ask) > 0 && <span className="n-holds"><span className="sr-only">Holds {holds(ask)} {holds(ask) === 1 ? "chat" : "chats"}, </span><span aria-hidden="true">holds {holds(ask)}, </span></span>}{waited(ask.since)}</span>}
    </p>
    {chat && by && <p className="n-asker-place" data-heard=""><span>for {plain(by.name)}</span></p>}
    </>
  );
}
/** What is behind the one row: everything the closed card leaves out. */
function Folded({ ask, view, small, all }: { ask: Ask; view: (path: string) => void; small: boolean; /** Opens all of it in the main area. */ all?: () => void }) {
  const { files = [], others = [] } = ask;
  const grave = files.filter((one) => one.says.length > 0).length;
  return (
    <div className="n-folded" data-rest="" data-folded="" tabIndex={-1} role="group" aria-label={`More about: ${ask.short}`}>
      {grave > 1 && <p>{grave - 1} more {grave === 2 ? "change" : "changes"} to look at</p>}
      {ask.command && <code className="n-command" data-read-part="first"><Command text={raw(ask.command)} /></code>}
      {ask.rules && <dl className="n-rules" data-read-part="first">{ask.rules.map(([what, says]) => <div key={what}><dt>{plain(what, true)}</dt><dd>{plain(says, true)}</dd></div>)}</dl>}
      {small ? files.map((one) => <div key={one.path} data-read-part="first"><Lines lines={one.lines} /></div>) : files.length > 0 && <Files files={files} press={view} />}
      {others.length > 0 && <p>{files.length > 0 ? `And ${others.length} others that differ from main` : `${others.length} files`}</p>}
      {ask.kind !== "merge" && ask.quote && <p>“{plain(ask.quote)}”</p>}
      {all && <p><button type="button" className="n-link" onClick={all}>{ask.brief ? "Read the brief again" : "View changes"}</button></p>}
      {(ask.where || ask.details) && <dl className="n-details">{ask.where && ask.kind !== "dispatch" && <div><dt>Repo</dt><dd>{ask.where}</dd></div>}{ask.details?.map(([what, says]) => <div key={what}><dt>{plain(what, true)}</dt><dd>{plain(says, true)}</dd></div>)}</dl>}
    </div>
  );
}
function Reply({ ask, take, back }: { ask: Ask; /** It was asked for by a press, so it has the keyboard from the first letter. */ take: React.RefObject<boolean>; back: () => void }) {
  const field = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    if (!take.current) return undefined;
    take.current = false; field.current!.focus({ preventScroll: true }); field.current!.setSelectionRange(99_999, 99_999);
    const form = field.current!.form!, card = form.closest<HTMLElement>("[data-ask]")!, box = card.closest<HTMLElement>(".n-asks");
    if (!box) { card.scrollIntoView({ block: "nearest" }); return undefined; }
    // The list's own foot covers its last lines; rows out of sight take their true height only as they come: so it is held a moment.
    const until = performance.now() + 300;
    let on = true, frame = 0;
    const stop = () => { on = false; };
    const show = () => {
      if (!on || !form.isConnected) return;
      const all = box.getBoundingClientRect(), low = form.getBoundingClientRect().bottom + 12 - all.bottom, high = card.getBoundingClientRect().top - all.top - 8;
      if (low > 0) box.scrollTop += low; else if (high < 0 && -high <= -low) box.scrollTop += high;
      if (performance.now() < until) frame = requestAnimationFrame(show);
    };
    show();
    box.addEventListener("wheel", stop, { passive: true });
    return () => { stop(); cancelAnimationFrame(frame); box.removeEventListener("wheel", stop); };
  }, [take]);
  const now = useAll(), draft = useQ().drafts[ask.id] ?? "";
  const send = () => void (draft.trim() && act(ask, "send", "Sending", `Answered: ${draft.trim()}`, () => wait(90)));
  return (
    <form className="n-reply" onSubmit={(event) => { event.preventDefault(); send(); }}>
      <textarea ref={field} aria-label="Your answer" rows={3} value={draft}
        onChange={(event) => { const text = event.target.value; put((was) => ({ drafts: { ...was.drafts, [ask.id]: text } })); }}
        onKeyDown={(event) => {
          if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); send(); }
          if (event.key === "Escape") { event.stopPropagation(); back(); }
        }} />
      <Answers ask={ask}>
        <AskAct ask={ask} name="send" data-typed="" says={resting(ask, now) ? "Send and start" : "Send"} working="Sending" variant={draft.trim() ? "primary" : "secondary"} unavailable={!draft.trim()} press={send} />
        <Button data-reads="" onPress={back}>Back to the choices</Button>
      </Answers>
    </form>
  );
}

/** An ask with a field: what is typed stays in the field, is never drawn, and goes to a vault only when that is chosen. */
function Secret({ ask }: { ask: Ask }) {
  const field = useRef<HTMLInputElement>(null);
  const [filled, setFilled] = useState(false);
  const [keep, setKeep] = useState("once");
  const [error, refuse] = useState<string>();
  const give = () => {
    if (!field.current?.value.trim()) { refuse("Paste the key first."); field.current?.focus(); return; }
    void act(ask, "yes", "Giving", keep === "once" ? "Given once" : `Given, and kept in vault ${keep}`, () => wait(600));
  };
  return (
    <form className="n-secret" onSubmit={(event) => { /* Return in the box gives nothing, as in today's app: the button does. Empty, it says what is missing (59.10). */ event.preventDefault(); if (!field.current?.value.trim()) give(); }}>
      <TextField type="password" label="API key" size="sm" autoComplete="off" inputRef={field} error={error} onChange={(on) => { setFilled(on); refuse(undefined); }} />
      <div className="dg-field"><span aria-hidden="true">Keep it</span><Select size="sm" aria-label="Keep it" value={keep} options={[{ value: "once", label: "No, use it once" }, { value: "team", label: "In vault team" }, { value: "mine", label: "In vault mine" }]} onValueChange={setKeep} /></div>
      <Answers ask={ask}>
        <AskAct ask={ask} name="yes" data-yes="" says="Give it" working="Giving" variant={filled ? "primary" : "secondary"} press={give} />
        <AskAct ask={ask} name="no" data-no="" says={ask.no!.says} press={() => answerNo(ask)} />
      </Answers>
    </form>
  );
}

function Calm({ ask, from, close, last, look }: CardProps & { look: string }) {
  const all = useQ();
  const box = useRef<HTMLElement>(null);
  const [sure, setSure] = useState(false);
  /** A lasting answer that is asked again first: a look-alike host for everyone. */
  const [wide, setWide] = useState<string | null>(null);
  const [open, setOpen] = useState(false);
  useKept(box);
  useHeard(box, "h3");
  const face = faceOf(ask);
  const small = isSmall(ask);
  const { yes, no } = ask;
  const files = ask.files ?? [];
  const opened = all.opened[ask.id];
  const missed = small ? 0 : files.filter((one) => !(all.seen[ask.id] ?? []).includes(keyOf(one))).length;
  const fresh = all.fresh[ask.id];
  const main = yes?.opens !== undefined;
  /** Not read yet: then reading it is the first answer, where its yes will be. */
  const waits = face.first !== undefined ? !readFirst(ask) : main && (opened === undefined || missed > 0 || unread(ask) || fresh?.waits === true);
  const working = all.works[ask.id];
  const why = all.troubles[ask.id];
  const halted = all.stops[ask.id] !== undefined;
  // What was read first is not asked a second time: two presses, for every kind that is grave.
  const again = working?.act !== "yes" && (riskOf(ask) !== undefined || (yes?.again !== undefined && face.first === undefined));
  useEffect(() => { if (why !== undefined || halted) setSure(false); }, [why, halted]);
  useWhy(box, why);
  const reading = all.shows?.ask === ask.id;
  const missing = useSeen(ask, box, face.first !== undefined && open && waits);
  const lie = liesIn(ask);
  /** No Allow at all, and why (179). */
  const never = withheldOf(ask);
  const views = (ask.files !== undefined || ask.others !== undefined || ask.brief !== undefined) && !small;
  const view = (path?: string) => void openView(ask, from).then(() => path && requestAnimationFrame(() => document.querySelector(`.n-view [data-file="${CSS.escape(path)}"]`)?.scrollIntoView({ block: "start" })));
  /** Read in its place. The keyboard goes to what came, so a second Enter answers nothing. */
  const unfold = () => {
    hold(undefined, "Not counted. Move the pointer away, then press", STEP);
    put((was) => ({ presses: was.presses + 1 }));
    wasOpened(ask.id);
    setOpen(true);
    // What is to be read comes into view from its first line. Its yes stands under it, not where this press was.
    setTimeout(() => { const el = box.current, list = el?.closest(".n-asks"); if (el && list) el.scrollIntoView({ block: el.offsetHeight > list.clientHeight - 24 ? "start" : "nearest" }); }, 40);
    if (byKey) keyTo(() => box.current?.querySelector<HTMLElement>("[data-folded]"));
  };
  const read = face.first !== undefined && opened !== undefined && open;
  const take = useRef(false);
  const write = (on: boolean) => { take.current = on; put((was) => ({ writing: { ...was.writing, [ask.id]: on } })); if (!on) keyTo(() => box.current?.querySelector<HTMLElement>("[data-write]")); };
  const cancel = () => { setSure(false); hold(); keyTo(() => box.current); };
  /** Said in the one row, so opening, reading and leaving never change a height. */
  const state = !main || small || !opened ? "" : fresh?.waits ? "new lines" : ask.brief ? (unread(ask) ? "not all read" : `read ${opened.at}`) : missed > 0 ? `${missed} not seen` : `seen ${opened.at}`;
  const who = from === "asks" && <Asker ask={ask} />;
  /** A: four lines, always in this order, and one Details under which all the rest is. */
  const four = look === "a";
  /** What a chat wrote never speaks with purlis's voice: its name comes first, and its choices are rows in its own words. */
  const own = ask.choices !== undefined;
  const Kind = ICON[ask.kind] ?? MessageCircle;
  const more = face.fold !== undefined || ask.details !== undefined;
  const toggle = () => (open || face.first === undefined || opened ? setOpen(!open) : unfold());
  const folded = open && <Folded ask={ask} view={view} small={small} all={four && views && (!waits || ask.signIn) ? () => view() : undefined} />;
  /** The others that a rule for this one would answer too. */
  const same = all.asks.filter((one) => one.id !== ask.id && one.project === ask.project && one.kind === ask.kind && one.command === ask.command && one.q === ask.q && !all.works[one.id]);
  // As many as the menu named when it opened: what comes while it is open is not answered by it.
  const [also, setAlso] = useState<readonly Ask[] | null>(null);
  const named = also === null ? same : also.filter((one) => same.some((two) => two.id === one.id));
  // One of them ends with the task, so the button does not say always.
  const some = ask.more?.every((one) => /^Allow for /.test(one)) ?? false;
  const alsoOf = (rule: string) => (/this chat/.test(rule) ? named.filter((one) => one.chat === ask.chat) : named);
  const all_ = useAll();
  /** What is heaviest stands above the command, never under forty lines of it (59.4). */
  const grave = <>
    {face.grave && <p className="n-grave" data-heard=""><Warn /><span><Rich text={(four && face.more ? face.short : undefined) ?? face.grave} /></span>{four && (face.more ?? 0) > 0 && <b>, and {face.one ?? `${face.more} more`}</b>}</p>}
    {face.also?.map((one) => <p key={one} className="n-grave" data-heard=""><Warn /><span><Rich text={one} /></span></p>)}
  </>;
  return (
    <article ref={box} className="n-ask n-one" data-look={look} data-four={four || undefined} data-kind={ask.kind} data-ask={ask.id} data-held={isHeld(ask) || undefined} data-rest="" tabIndex={-1}>
      {(look === "c" || own) && who}
      <div className="n-q">
        {four && <Kind className="n-kind" aria-hidden="true" />}
        <h3>{four ? <Rich text={face.code && face.what ? face.title : face.line} /> : <Breaks text={face.title} />}</h3>
        {from === "pane" && ask.until !== undefined && <Left until={ask.until} />}
        {close && <Icon size="sm" aria-label={last ? "Close" : "Fold this ask"} excludeFromTabOrder icon={<X aria-hidden="true" />} onPress={() => { hold(); close(); }} />}
      </div>
      <Changed ask={ask} box={box} />
      {resting(ask, all_) && <p className="n-note n-rests" data-heard="">Stopped by you. Your answer starts it again.</p>}
      {face.code && grave}
      {face.what && (!four || face.code || ["question", "elsewhere", "secret", "save", "stopped", "runner", "settings", "login", "merge"].includes(ask.kind)) && <p className="n-what" data-heard="" data-code={face.code || undefined}>{face.code ? <Command text={face.what} /> : ask.kind === "login" ? <Owned text={face.what} /> : <Breaks text={face.what} />}</p>}
      {!face.code && grave}
      {ask.notes?.map((one) => <p key={one} className="n-note" data-heard="">{one}</p>)}
      {never && <p className="n-never" data-heard="">{never}</p>}
      {!four && more && <button type="button" className="n-fold" aria-expanded={open} onClick={toggle}><span>{face.fold ?? "Details"}</span><ChevronRight aria-hidden="true" />{state && <small>{state}</small>}</button>}
      {!four && folded}
      {look !== "c" && !own && who}
      {four && face.why && <p className="n-why" data-heard="">“{plain(face.why)}”</p>}
      <New ask={ask} />
      {four && read && folded}
      {/* There from the start, so its second words move nothing. */}
      {four && read && face.first !== undefined && <NotYet says={yes!.says} waits={waits} missing={missing} />}
      <div className="n-foot" data-reading={reading || undefined}>
        {reading && <p className="n-by n-elsewhere">You are reading it. Answer there.</p>}
        <div className="n-foot-in" inert={reading}>
          {wide !== null ? <Alike ask={ask} says={wide} cancel={() => { hold(); setWide(null); }} /> : sure && working?.act !== "yes" ? <OnceMore ask={ask} cancel={cancel} /> : ask.kind === "secret" ? <Secret ask={ask} /> : never && !ask.choices ? (
            <Answers ask={ask}>
              {ask.chat && <Button data-reads="" onPress={() => { put({ askedFrom: { chat: ask.chat!, ask: ask.id } }); openChat(ask.chat!); goOn(() => document.querySelector<HTMLElement>(`[data-pane="${ask.chat}"] :is(.n-line, .n-asked-head) button`)); }}>Open chat</Button>}
              {no && <AskAct ask={ask} name="no" data-no="" says={no.says} press={() => answerNo(ask)} />}
            </Answers>
          ) : all.writing[ask.id] ? <Reply ask={ask} take={take} back={() => write(false)} /> : (
            <Answers ask={ask} data-choices={ask.choices && ""}>
              {ask.choices?.map((one) => <AskAct key={one} ask={ask} name={one} says={plain(one)} done={`Answered: ${one}`} />)}
              {ask.choices && <Button variant="ghost" data-write="" aria-label="Write an answer…" onPress={() => write(true)}>{all.drafts[ask.id]?.trim() ? <><b>Draft</b>&nbsp;<span className="n-draft" dir="auto">{all.drafts[ask.id]}</span></> : "Write…"}</Button>}
              {ask.leads && <Button data-reads="" data-leads="" onPress={ask.leads.act}>{ask.leads.says}</Button>}
              {ask.signIn ? <AskAct ask={ask} name="signin" variant="primary" says="Allow CI files" working="Opening it" press={() => act(ask, "signin", "Opening it", null, async () => { await wait(1200); put((was) => ({ asks: was.asks.map((one) => (one.id === ask.id ? { ...one, signIn: false } : one)) })); })} />
                : waits && face.first !== undefined && read ? <AskAct ask={ask} name="yes" data-yes="" variant={weight(yes!.variant)} says={yes!.says} unavailable press={() => undefined} />
                : waits && face.first !== undefined ? <Button data-reads="" variant={ask.kind === "push" ? "primary" : "secondary"} onPress={unfold}>{face.first}</Button>
                : waits ? <AskAct ask={ask} name="view" data-reads="" variant="primary" says={ask.brief ? "Read the brief" : "View changes"} working={ask.brief ? "Opening" : "Reading"} press={() => view()} />
                : yes && (again && READ_AGAIN.includes(ask.kind)
                  ? <AskAct ask={ask} name="again" data-yes="" variant={weight(yes.variant)} says={`${yes.says}…`} working="Reading" unavailable={unsure(ask.id)} press={() => void act(ask, "again", "Reading", null, async () => { await wait(420); return readAgain(ask); }).then(() => { if (q().troubles[ask.id] === undefined && q().asks.some((one) => one.id === ask.id)) setSure(true); })} />
                  : again
                  ? <Button data-yes="" variant={weight(yes.variant)} unavailable={working !== undefined || unsure(ask.id) || lie === "hidden"} onPress={() => { hold(undefined, "Not counted. Move the pointer away, then press", STEP); put((was) => ({ presses: was.presses + 1 })); setSure(true); }}>{`${yes.says}…`}</Button>
                  : <AskAct ask={ask} name="yes" data-yes="" variant={weight(yes.variant)} says={yes.says} working={yes.working} unavailable={unsure(ask.id) || lie === "hidden"} press={() => (ask.settings ? put({ settings: "row" }) : answerYes(ask))} />)}
              {no && <AskAct ask={ask} name="no" data-no="" data-waits={READ_AGAIN.includes(ask.kind) ? "" : undefined} says={no.says} press={() => answerNo(ask)} />}
              {(!four || ask.kind === "push") && views && (!waits || ask.signIn) && <AskAct ask={ask} name="view" data-reads="" variant="ghost" says={ask.brief ? "Read" : ask.kind === "push" ? "View changes" : "View"} aria-label={ask.brief ? "Read the brief" : "View changes"} press={() => view()} />}
              {ask.kind === "push" && !waits && <span className="n-noundo">No undo</span>}
              {ask.go && <Button data-reads="" variant="ghost" aria-label={ask.go.says} onPress={ask.go.act}>Settings</Button>}
              {ask.more?.length === 1 && riskOf(ask) === undefined && <Button data-yes="" variant="ghost" unavailable={waits || unsure(ask.id) || lie === "hidden" || isHeld(ask)} onPress={() => void lasting(ask, ask.more![0], alsoOf(ask.more![0]))}>{ask.more[0]}{alsoOf(ask.more[0]).length > 0 && `, and ${alsoOf(ask.more[0]).length} waiting`}<small className="n-way-on">, {holdsFor(ask.more[0])}</small></Button>}
              {ask.more && ask.more.length > 1 && riskOf(ask) === undefined && (
                <MenuTrigger onOpenChange={(on) => { setAlso(on ? same : null); }}>
                  <Button data-reads="" variant="ghost" unavailable={waits || unsure(ask.id) || lie === "hidden" || isHeld(ask)}>{some ? "Allow for…" : "Always…"}</Button>
                  <Menu aria-label="Other answers" onAction={(key) => { if (/everyone/i.test(String(key)) && likeOf(ask)) { hold(); setWide(String(key)); } else void lasting(ask, String(key), alsoOf(String(key))); }}>{ask.more.map((one) => { const n = alsoOf(one).length; const all = n > 0 ? `, and ${n} waiting now` : "", short = one.replace(/^Allow for /, ""); return <MenuItem key={one} id={one} aria-label={`${one}${all}, ${holdsFor(one)}`} textValue={one}><span className="n-way"><span>{`${some ? short.charAt(0).toUpperCase() + short.slice(1) : one}${all}`}</span><small>{holdsFor(one)}</small></span></MenuItem>; })}</Menu>
                </MenuTrigger>
              )}
            </Answers>
          )}
          {why && <Trouble says={why} />}
          <AfterStop ask={ask} />
        </div>
        {/* On the answers' own line, and what it opens is under them: no answer moves. */}
        {four && more && !sure && !all.writing[ask.id] && <button type="button" className="n-fold n-fold-end" aria-expanded={open} onClick={toggle}><span>Details</span><ChevronRight aria-hidden="true" /></button>}
      </div>
      {ask.late && <p className="n-note n-late" data-heard="">Timed out. Answer, and the chat is told to try again.</p>}
      {!sure && !working && !never && !all.writing[ask.id] && <Often ask={ask} others={same.filter((one) => one.chat === ask.chat)} />}
      {four && !read && folded}
    </article>
  );
}
