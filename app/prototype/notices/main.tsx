// PROTOTYPE (#10907), throwaway: never merged. Notices, asks, loading buttons and tooltips, inside
// version D of the whole window. README.md says what to look at.
import "../../.storybook/handed";
import "../../src/styles.css";
import "../calm/calm.css";
import "../whole/whole.css";
import "../whole/two.css";
import "./notices.css";
import "./ask.css";
import { useEffect, useLayoutEffect, useState, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { drawIn, facesLoaded, fetchFacesWith } from "../../src/theme/theme";
import { reduceMotionInPurlis } from "../../src/theme/motion";
import { Button } from "../../src/ui/button/Button";
import { Shape } from "../calm/Shape";
import { lookOf, LOOKS, setCalm, themeOf, type Look as Drawn } from "../calm/themes";
import { SCENES } from "../scenes";
import { begin, frontOf, get, panesOf, say, second, set, tabOf, wsOf, type Pane as Tree } from "../whole/store";
import { bridgeTips } from "../whole/tips";
import { choicesOf } from "../whole/versions";
import { Shell, useWide } from "../whole/Shell";
import { Tabs, Work } from "../whole/Work";
import { Look, Slot, useAll } from "../whole/ui";
import { AskBench, Buttons, cardNames, Columns, Hands, Kinds, Settings, Tips } from "./Benches";
import { TheHand, openAsks, inWalk as turnAsks } from "./Hand";
import { Announcer, Asks } from "./Inbox";
import { Pane } from "./Panes";
import { Changes } from "./Card";
import { byKey, goBack, keyTo } from "./place";
import { add, clear, fill, finish, inOrder, make, put, q, useQ, withdraw } from "./queue";
import { DEFS, keep, STOPS, stopOf, switches, type Key, type Stop } from "./switches";
import { terms, type Program } from "./Term";

fetchFacesWith(async (asset) => {
  const { default: faces } = await import("virtual:purlis-faces");
  const text = (faces as Record<string, string | undefined>)[asset];
  return text === undefined ? undefined : Uint8Array.from(atob(text), (one) => one.charCodeAt(0)).buffer;
});
const asked = new URLSearchParams(location.search);
(DEFS.card as { options: Record<string, string> }).options = cardNames;
Object.assign(window, { purlisPrototype: { asked: [], unknown: new Set() } });

function lay(look: Drawn) {
  delete document.documentElement.dataset.contrast;
  reduceMotionInPurlis(switches.motion === "reduced");
  drawIn(themeOf(look));
  setCalm(true, look);
  document.documentElement.dataset.press = switches.press;
}
begin(SCENES.busy.size);
second(true);
bridgeTips();
document.documentElement.dataset.second = "true";
document.documentElement.dataset.ground = "lifted";
Object.assign(globalThis, { purlisTipClose: 16, purlisTipDelay: 800 });
lay(lookOf(asked.get("theme")));

/** Three panes for the line: 60 columns, 35 columns, and one 140 px high. */
const LINED = Object.values(get().chats).filter((one) => one.project === 0 && one.ws === wsOf(get()) && one.state !== "needs").slice(0, 3).map((one) => one.id);
const HIDDEN = Object.values(get().chats).find((one) => one.project === 0 && one.ws !== wsOf(get()))!.id;
function setStop(stop: Stop) {
  clear();
  put({ settings: stop === "settings" ? "page" : false });
  if (stop === "line") {
    const [a, b, c] = LINED;
    const chats = { ...get().chats };
    for (const id of LINED) chats[id] = { ...chats[id], state: "working", doing: "Thinking", open: id !== b, held: [] };
    const tree: Tree = { kind: "split", dir: "row", share: 0.62, a: { kind: "chat", id: a }, b: { kind: "split", dir: "column", share: 0.7, a: { kind: "chat", id: b }, b: { kind: "chat", id: c } } };
    set((s) => ({ chats, tabs: [{ id: "lined", project: 0, ws: wsOf(s), tree, focus: a }, ...s.tabs.filter((one) => one.id !== "lined")], front: { ...s.front, [`0/${wsOf(s)}`]: "lined" }, left: { top: "chats", low: null }, right: { top: "updates", low: null } }));
  } else {
    // Where cards or buttons are compared, the right side is not asked for a second time.
    const right = stop === "hand" || stop === "settings" ? "asks" : null;
    set((s) => ({ tabs: s.tabs.filter((one) => one.id !== "lined"), left: { top: "chats", low: null }, right: { top: right, low: null } }));
    fill(stop === "asks" || stop === "kinds" ? 0 : stop === "settings" ? 0 : Number(stop === "hand" || stop === "inbox" ? switches.waiting : 5));
  }
}
setStop(stopOf());

function Saved() {
  const s = useAll();
  const all = useQ();
  const stuck = all.asks.find((one) => one.kind === "save" && one.project === s.project);
  if (!stuck) return <span className="w-saved">Saved</span>;
  const go = () => { put((was) => ({ turned: { ...was.turned, [stuck.id]: true } })); openAsks("project"); keyTo(() => document.querySelector<HTMLElement>('.n-asks [data-kind="save"] .w-answers button')); };
  return <Button variant="ghost" aria-label="Not saved. Open its ask" onPress={go}><span className="w-unsaved" data-quiet={switches.save === "quiet" || undefined}>{switches.save === "red" && <Shape state="failed" alone />}Not saved</span></Button>;
}
const PROGRAMS: Program[] = ["diff", "editor", "shell", "prompt"];
const programOf = (id: string, stop: Stop): Program => (stop === "line" ? (switches.program as Program) : id === tabOf(get())?.focus && stop === "hand" ? "editor" : PROGRAMS[Number(id.split(":")[1]) % 4]);
/** Each pane keeps the program it opened with. */
const opened = new Map<string, Program>();
const paneIn = (stop: Stop) => (id: string) => {
  const key = `${stop} ${id}`;
  if (stop === "line") return <Pane key={`${id} ${switches.program}`} id={id} program={programOf(id, stop)} />;
  if (!opened.has(key)) opened.set(key, id.includes("new") ? "fresh" : programOf(id, stop));
  return <Pane key={id} id={id} program={opened.get(key)!} />;
};
/** Three panes at their hardest sizes, 60 and 36 columns and 140 px. A window under 1200 px folds
 *  panes away as version D does, so there it is D's own. */
function Lined() {
  const s = useAll();
  const tab = tabOf(s);
  const wide = useWide();
  if (wide < 1200 || tab?.id !== "lined") return <Work />;
  return (
    <main className="w-work" aria-label="Editor">
      <header className="bar w-tabs" data-tips="below"><Tabs /></header>
      <div className="w-panes n-panes" data-lined="">{panesOf(tab.tree).slice(0, 3).map(paneIn("line"))}</div>
      <Keeps key={s.tabs.length} />
    </main>
  );
}
function Main({ stop }: { stop: Stop }) {
  const all = useQ();
  const showing = stop === "asks" || stop === "kinds" ? null : all.shows && all.asks.find((one) => one.id === all.shows!.ask);
  // An answer given under the changes: the keyboard goes on in the list, or back.
  const shown = showing != null;
  const which = showing?.id;
  useEffect(() => {
    if (!shown) return undefined;
    return () => { setTimeout(() => {
      if (document.activeElement !== document.body) return;
      const end = q().ended.find((one) => one.ask.id === which);
      // It ended by itself while it was read: the keyboard goes to the word that says so.
      const word = end && end.how !== "answered" ? document.querySelector<HTMLElement>(`[data-ghost="${which}"]`) : null;
      if (word) return keyTo(() => word);
      const next = document.querySelector<HTMLElement>('[data-view="asks"] .n-asks [data-ask]');
      if (next && byKey) keyTo(() => next); else goBack(true);
    }, 60); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shown]);
  const bench = (on: ReactNode) => <main className="w-work" aria-label="Editor">{on}</main>;
  if (stop === "asks") return bench(<AskBench />);
  if (stop === "inbox") return bench(<Columns />);
  if (stop === "kinds") return bench(<Kinds />);
  if (stop === "buttons") return bench(<Buttons />);
  if (stop === "tips") return bench(<Tips />);
  // The terminals stay where they are under the changes: what was typed in them is not drawn again.
  return (
    <div className="n-stage">
      <div className="n-under" inert={shown}>
        {stop === "hand" && <Hands />}
        {all.settings ? bench(<Settings />) : stop === "line" ? <Lined /> : <Work />}
      </div>
      {showing && <div className="n-over-work"><Changes key={showing.id} ask={showing} /></div>}
    </div>
  );
}
/** What each terminal has, and what the line takes of it, read off the terminals themselves. */
function Keeps() {
  const [says, setSays] = useState<string[]>([]);
  useEffect(() => {
    const look = () => setSays([...document.querySelectorAll<HTMLElement>(".n-panes > .w-pane")].map((pane, at) => {
      const id = panesOf(tabOf(get())!.tree)[at];
      const term = terms.get(id);
      const line = pane.querySelector<HTMLElement>(".n-line");
      const grid = pane.querySelector<HTMLElement>(".xterm-screen")?.getBoundingClientRect();
      if (!term || !grid) return "";
      const lies = line?.getBoundingClientRect();
      const cell = grid.width / term.cols, row = grid.height / term.rows;
      const rows = lies ? Math.max(0, Math.ceil((Math.min(lies.bottom, grid.bottom) - grid.top) / row) - Math.max(0, Math.floor((lies.top - grid.top) / row))) : 0;
      const cols = lies ? Math.ceil((Math.min(lies.right, grid.right) - Math.max(lies.left, grid.left)) / cell) : 0;
      return `${term.cols} × ${term.rows}${lies ? `, the line hides ${cols} × ${rows}, ${term.rows - rows} rows whole` : ""}`;
    }));
    look();
    const timer = setInterval(look, 300);
    return () => clearInterval(timer);
  }, []);
  return <p className="n-says n-keeps">{says.map((one, at) => <span key={at}><b>{["Left", "Right", "140 px"][at]}</b> {one}</span>)}</p>;
}
// ---- The bench's own bar ------------------------------------------------------------------------
let soon = 0;
function Acts({ stop }: { stop: Stop }) {
  const [kind, setKind] = useState("question");
  const [where, setWhere] = useState("0");
  const [left, setLeft] = useState(0);
  const chat = () => (where === "hidden" ? HIDDEN : LINED[Number(where)]);
  if (stop === "hand") {
    const come = (card: string, to = HIDDEN) => add(make(card, to));
    return <><button type="button" onClick={() => come("question")}>An ask arrives</button><button type="button" onClick={() => come("reach")}>One with 60 s arrives</button><button type="button" title="Time to put the pointer on an answer" onClick={() => setTimeout(() => come("reach"), 4000)}>the same in 4 s</button><button type="button" title="Time to put the pointer on an answer" onClick={() => { come("reach"); setTimeout(() => { const top = q().asks.filter((one) => one.until !== undefined).sort((a, b) => a.until! - b.until!)[0]; if (top) put((was) => ({ asks: was.asks.map((one) => (one.id === top.id ? { ...one, until: Date.now() } : one)) })); }, 6000); }}>one runs out in 6 s</button><button type="button" onClick={() => { const top = () => q().asks.find((one) => one.id === document.querySelector<HTMLElement>(".n-asks [data-ask]:hover")?.dataset.ask) ?? inOrder(q().asks)[0]; setTimeout(() => { const one = top(); if (one) withdraw([one.id], "elsewhere"); }, 4000); }} title="Time to put the pointer on an answer">one is answered elsewhere in 4 s</button><button type="button" onClick={() => { come("reach", frontOf(get())); come("permission", frontOf(get())); }}>Two in the pane in front</button><button type="button" onClick={() => come("slow", frontOf(get()))}>A push of 20 s</button><button type="button" onClick={() => set((s) => ({ quiet: !s.quiet }))}>Quiet on or off</button></>;
  }
  if (stop === "asks") return <><button type="button" onClick={() => put((s) => ({ forge: { ...s.forge, moved: "same" } }))}>main moves, same lines</button><button type="button" onClick={() => put((s) => ({ forge: { ...s.forge, moved: "other" } }))}>The branch moves, other lines</button></>;
  if (stop !== "line") return null;
  const later = () => {
    clearInterval(soon);
    let n = 3;
    setLeft(n);
    (document.querySelector<HTMLElement>(".w-pane[data-front] textarea"))?.focus();
    soon = window.setInterval(() => { n -= 1; setLeft(n); if (n === 0) { clearInterval(soon); add(make(kind, chat())); } }, 1000);
  };
  return (
    <>
      <select aria-label="Which ask" value={kind} onChange={(event) => setKind(event.target.value)}>{["question", "reach", "permission", "stopped", "login", "ci6", "run", "slow"].map((one) => <option key={one} value={one}>{cardNames[one]}</option>)}</select>
      <select aria-label="In which pane" value={where} onChange={(event) => setWhere(event.target.value)}><option value="0">in the left pane</option><option value="1">in the right pane</option><option value="2">in the 140 px pane</option><option value="hidden">in a chat not on screen</option></select>
      <button type="button" data-does="now" onClick={() => add(make(kind, chat()))}>arrives now</button>
      <button type="button" onClick={later}>{left > 0 ? `type now: ${left}` : "in 3 s, while I type"}</button>
      <button type="button" data-does="ten" onClick={() => { for (let at = 0; at < 10; at++) add(make(["question", "reach", "permission", "login", "question"][at % 5], [...LINED, HIDDEN][at % 4])); }}>ten at once</button>
      <button type="button" data-does="undo" onClick={() => say("Tab closed. Its chats go on.", {})}>an act with Undo</button>
      <button type="button" data-does="clear" onClick={() => { for (const one of q().asks) finish(one.id, "Cleared"); put({ folded: [], ended: [] }); }}>Clear</button>
    </>
  );
}

function App() {
  const [stop, setTo] = useState<Stop>(stopOf);
  const [look, setLook] = useState<Drawn>(() => lookOf(asked.get("theme")));
  const [today, setToday] = useState(asked.get("today") === "1");
  const [, again] = useState(0);
  const go = (next: Stop) => { keep("stop", next); setStop(next); setToday(false); setTo(next); };
  const turn = (key: Key, value: string) => {
    switches[key] = value;
    keep(key, value);
    if (key === "waiting") fill(Number(value));
    if (key === "motion" || key === "press") lay(look);
    if (key === "views" && value === "two" && get().right.top === "notices") set((s) => ({ right: { ...s.right, top: "updates" } }));
    if (key === "line" || key === "program" || key === "allow") put({ folded: [] });
    again((n) => n + 1);
  };
  useLayoutEffect(() => { document.documentElement.dataset.press = switches.press; });
  const theme = themeOf(look);
  const mine = (Object.keys(DEFS) as Key[]).filter((key) => (DEFS[key].on as readonly string[]).some((one) => one === stop || one === "all"));
  return (
    <Look.Provider value={{ theme, choices: { ...choicesOf("d", new URLSearchParams()), says: "name" }, two: true }}>
      {today ? <iframe key={look} title="Today's window" className="n-frame" src={`./window.html?look=today&bar=off&scene=right-asks&theme=${look}`} /> : (
        <Slot.Provider value={{ hand: <TheHand />, saved: <Saved />, main: <Main key={stop} stop={stop} />, asks: (groups) => <Asks groups={groups} />, pane: paneIn(stop), showAsks: turnAsks }}>
          <Shell />
          <Announcer />
        </Slot.Provider>
      )}
      {asked.get("bar") !== "off" && (
        <div className="n-bar" role="toolbar" aria-label="Prototype: not part of purlis">
          <div>
            <button type="button" aria-pressed>Round two</button>
            <button type="button" onClick={() => { location.href = `./notices-one.html?stop=${stop}&theme=${look}`; }}>Round one</button>
            {(Object.keys(STOPS) as Stop[]).map((one) => <button key={one} type="button" aria-pressed={one === stop && !today} onClick={() => go(one)}>{STOPS[one]}</button>)}
            <button type="button" aria-pressed={today} onClick={() => setToday(!today)}>Today's window</button>
            <select aria-label="Theme" value={look} onChange={(event) => { const next = event.target.value as Drawn; keep("theme", next); lay(next); setLook(next); }}>{LOOKS.map((one) => <option key={one} value={one}>{one}</option>)}</select>
          </div>
          {!today && (
            <div>
              {mine.map((key) => <label key={key}>{DEFS[key].says}<select value={switches[key]} onChange={(event) => turn(key, event.target.value)}>{Object.entries(DEFS[key].options as Record<string, string>).map(([value, says]) => <option key={value} value={value}>{says}</option>)}</select></label>)}
              <Acts stop={stop} />
            </div>
          )}
        </div>
      )}
    </Look.Provider>
  );
}
await facesLoaded().catch(() => undefined);
createRoot(document.getElementById("root")!).render(<App />);
/** For the page's own scripts. */
Object.assign(window, { notices: { get, set, q, put, add, make, fill, withdraw, terms, LINED, HIDDEN, frontOf } });
