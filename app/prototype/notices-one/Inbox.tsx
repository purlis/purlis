// PROTOTYPE (#10907), throwaway: never merged. Asks as a list: a short ask is open with its answers,
// always; a long one is a row until it is pressed, one at a time. The whole column scrolls, from any
// point of any card. And Updates with the setup inside it, for the choice of two views.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Check, TriangleAlert } from "lucide-react";
import { List, ListRow } from "../../src/ui/list/List";
import { RowLabel, RowLead, RowTrail } from "../../src/ui/list/Row";
import { Button } from "../../src/ui/button/Button";
import { Mark } from "../calm/parts";
import { noticesIn, updatesIn } from "../whole/data";
import { openChat, set, type Scope } from "../whole/store";
import { More, Pick, useAll, useLook } from "../whole/ui";
import { AskCard, isSmall, Left } from "./Card";
import { drop, inScope, put, q, useQ, type Ask } from "./queue";

const SCOPES: [Scope, string][] = [["chat", "In view"], ["workspace", "Workspace"], ["project", "Project"]];
let byKey = false;
addEventListener("keydown", () => { byKey = true; }, true);
addEventListener("pointerdown", () => { byKey = false; }, true);

const folds = (ask: Ask) => ask.long === true && ask.until === undefined && !isSmall(ask);
const ago = (since: number) => { const m = Math.round((Date.now() - since) / 60_000); return m < 1 ? "now" : m < 60 ? `${m} min` : `${Math.floor(m / 60)} h`; };
/** Where an answered ask stood. It keeps its height while the pointer is in the list, as a browser's
 *  tabs do, so the next press never lands on another ask. */
type Ghost = { id: string; at: number; height: number; says: string };

export function AskList({ asks, label = "Asks", rest = 0, onRest }: { asks: readonly Ask[]; label?: string; rest?: number; onRest?: () => void }) {
  const s = useAll();
  const { theme } = useLook();
  const { open } = useQ();
  const [ghosts, setGhosts] = useState<Ghost[]>([]);
  const box = useRef<HTMLDivElement>(null);
  const land = useRef<string | null>(null);
  const shown: (Ask | Ghost)[] = [...asks];
  for (const one of [...ghosts].sort((a, b) => a.at - b.at)) shown.splice(Math.min(one.at, shown.length), 0, one);
  const tidy = () => setGhosts((was) => (was.length === 0 ? was : []));
  const answered = (says: string, ask: Ask) => {
    const card = box.current?.querySelector<HTMLElement>(`[data-ask="${ask.id}"]`);
    const at = shown.findIndex((one) => one.id === ask.id);
    const next = asks[asks.findIndex((one) => one.id === ask.id) + 1] ?? asks[asks.findIndex((one) => one.id === ask.id) - 1];
    const who = ask.chat === null ? "" : `, ${s.chats[ask.chat]?.name ?? ""}`;
    if (!byKey && card) setGhosts((was) => [...was, { id: `gone-${ask.id}`, at, height: card.offsetHeight, says: says + who }]);
    else setGhosts([]);
    if (byKey) land.current = next?.id ?? "";
    drop(ask.id);
    put((was) => ({ open: was.open === ask.id ? null : was.open, said: says + who }));
  };
  // The keyboard goes on to the next ask's refusal; to the row when it is closed; never to an Allow,
  // and to a high-risk ask only as a whole.
  useLayoutEffect(() => {
    if (land.current === null) return;
    const card = box.current?.querySelector<HTMLElement>(`[data-ask="${land.current}"]`);
    land.current = null;
    const to = card?.matches("button") ? card : card?.querySelector<HTMLElement>("[data-no]:not([data-risk]), [data-choices] button, .w-answers button:not([data-yes])") ?? card?.querySelector<HTMLElement>("button");
    (to ?? box.current?.querySelector<HTMLElement>("button"))?.focus();
  }, [asks]);
  return (
    <div ref={box} className="w-scroll w-cards n-asks" role="group" aria-label={label} onPointerLeave={tidy}>
      {shown.length === 0 && <div className="w-empty"><p>Nothing waits here.</p></div>}
      {shown.map((one) => "height" in one ? (
        <p key={one.id} className="n-ghost" style={{ blockSize: one.height }}><Check aria-hidden="true" /><span>{one.says}</span></p>
      ) : folds(one) && open !== one.id ? (
        <button
          type="button" className="w-row" key={one.id} data-ask={one.id} aria-expanded="false"
          onClick={() => { put({ open: one.id }); requestAnimationFrame(() => box.current?.querySelector<HTMLElement>(`article[data-ask="${one.id}"] .w-answers button`)?.focus()); }}
        >
          <span className="n-row-mark">{one.chat ? <Mark who={s.chats[one.chat].who} state="needs" theme={theme} /> : <TriangleAlert aria-hidden="true" />}</span>
          <span className="w-two"><span className="w-first">{one.short}</span><span className="w-second">{one.chat ? s.chats[one.chat]?.name : "This project"}</span></span>
          <span className="w-fact">{one.until ? <Left until={one.until} says="" /> : ago(one.since)}</span>
        </button>
      ) : (
        <AskCard key={one.id} ask={one} answered={answered} close={folds(one) ? () => { put({ open: null }); requestAnimationFrame(() => box.current?.querySelector<HTMLElement>(`button[data-ask="${one.id}"]`)?.focus()); } : undefined} />
      ))}
      {rest > 0 && <button type="button" className="w-rest" onClick={onRest}>{rest} more in this project<span aria-hidden="true">›</span></button>}
    </div>
  );
}

export function Asks() {
  const s = useAll();
  const all = useQ();
  const here = inScope(all, s, all.scope);
  const every = inScope(all, s, "project");
  const far = all.asks.length - every.length;
  return (
    <>
      <header className="w-head">
        <h2>Asks{every.length > 0 && <span>{every.length}</span>}</h2>
        <More label="More for Asks" groups={[{ rows: [{ id: "quiet", says: s.quiet ? "End Quiet" : "Quiet for an hour", act: () => set({ quiet: !s.quiet }) }] }]} />
      </header>
      <div className="w-line w-scopes" role="group" aria-label="Whose asks">
        {SCOPES.map(([scope, says]) => <Pick key={scope} on={all.scope === scope} says={says} act={() => put({ scope })} />)}
      </div>
      {s.quiet && <div className="w-quiet"><span>Quiet: nothing hops or sounds</span><Button size="sm" onPress={() => set({ quiet: false })}>End</Button></div>}
      <AskList key={all.scope} asks={here} rest={every.length - here.length} onRest={() => put({ scope: "project" })} />
      {every.length === 0 && far > 0 && <p className="n-far">{far} wait in other projects</p>}
    </>
  );
}

/** Two views instead of three: the setup is a group on top of Updates, which Dismiss all spares. */
export function UpdatesWithSetup() {
  const s = useAll();
  const { theme } = useLook();
  const [gone, setGone] = useState(false);
  const [mended, setMended] = useState<string[]>([]);
  const setup = noticesIn(s.size).filter((one) => one.id !== "n1" && !mended.includes(one.id));
  const rows = updatesIn(s.project, s.size);
  return (
    <>
      <header className="w-head"><h2>Updates</h2><More label="More for Updates" groups={[{ rows: [{ id: "gone", says: "Dismiss all updates", act: () => setGone(true) }] }]} /></header>
      <div className="w-scroll">
        {setup.length > 0 && <h3 className="w-group">Your setup</h3>}
        {setup.length > 0 && (
          <List aria-label="Your setup" onAction={(id) => setMended([...mended, String(id)])}>
            {setup.map((one) => (
              <ListRow key={one.id} id={one.id} textValue={one.subject} data-two="">
                <RowLead><span className="w-icon" data-wrong={one.wrong || undefined}><TriangleAlert aria-hidden="true" /></span></RowLead>
                <RowLabel><span className="w-first">{one.subject}</span><span className="w-second">{one.detail}</span></RowLabel>
              </ListRow>
            ))}
          </List>
        )}
        {!gone && <h3 className="w-group">From your chats</h3>}
        {!gone && (
          <List aria-label="From your chats" onAction={(id) => openChat(rows.find((one) => one.id === id)!.chat)}>
            {rows.map((one) => (
              <ListRow key={one.id} id={one.id} textValue={`${one.name}: ${one.says}`} data-two="" data-news={!one.read || undefined} data-quiet={one.read || undefined}>
                <RowLead><Mark who={s.chats[one.chat]?.who ?? "steward"} state={one.wrong ? "failed" : "ended"} theme={theme} /></RowLead>
                <RowLabel><span className="w-first">{one.name}</span><span className="w-second">{one.says}</span></RowLabel>
                <RowTrail>{one.when}</RowTrail>
              </ListRow>
            ))}
          </List>
        )}
      </div>
    </>
  );
}

/** What is said to a screen reader, once. */
export function Announcer() {
  const { said } = useQ();
  const [now, setNow] = useState("");
  useEffect(() => { setNow(said); const timer = setTimeout(() => q().said === said && setNow(""), 4000); return () => clearTimeout(timer); }, [said]);
  return <p className="sr-only" role="status">{now}</p>;
}
