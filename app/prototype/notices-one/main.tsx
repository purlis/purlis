// PROTOTYPE (#10907), throwaway: never merged. Notices, asks, loading buttons and tooltips, inside
// version D of the whole window. README.md says what to look at.
import "../../.storybook/handed";
import "../../src/styles.css";
import "../calm/calm.css";
import "../whole/whole.css";
import "../whole/two.css";
import "./notices.css";
import { useEffect, useLayoutEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { CircleStop, House } from "lucide-react";
import { drawIn, facesLoaded, fetchFacesWith } from "../../src/theme/theme";
import { reduceMotionInPurlis } from "../../src/theme/motion";
import { Button } from "../../src/ui/button/Button";
import { Shape } from "../calm/Shape";
import { lookOf, LOOKS, setCalm, themeOf, type Look as Drawn } from "../calm/themes";
import { SCENES } from "../scenes";
import { PROJECTS } from "../world";
import { begin, frontOf, get, panesOf, pressView, say, set, stopAll, tabOf, workspacesOf, wsOf, type Pane as Tree } from "../whole/store";
import { bridgeTips } from "../whole/tips";
import { choicesOf } from "../whole/versions";
import { ViewIn, VIEWS } from "../whole/views";
import { Icon, Look, useAll } from "../whole/ui";
import { AskBench, Buttons, cardNames, Columns, Hands, Settings, Tips } from "./Benches";
import { TheHand, openAsks } from "./Hand";
import { Announcer, Asks, UpdatesWithSetup } from "./Inbox";
import { Pane } from "./Panes";
import { Changes } from "./Card";
import { add, drop, fill, make, put, q, useQ } from "./queue";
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
begin((SCENES.busy).size);
bridgeTips();
document.documentElement.dataset.second = "true";
document.documentElement.dataset.ground = "lifted";
(globalThis as { purlisTipClose?: number }).purlisTipClose = 16;
lay(lookOf(asked.get("theme")));

/** Three panes for the line: 60 columns, 35 columns, and one 140 px high. */
const LINED = Object.values(get().chats).filter((one) => one.project === 0 && one.ws === wsOf(get()) && one.state !== "needs").slice(0, 3).map((one) => one.id);
const HIDDEN = Object.values(get().chats).find((one) => one.project === 0 && one.ws !== wsOf(get()))!.id;
function setStop(stop: Stop) {
  put({ settings: stop === "settings" ? "page" : false, shows: null, asks: [], opened: {}, folded: [] });
  if (stop === "line") {
    const [a, b, c] = LINED;
    const chats = { ...get().chats };
    for (const id of LINED) chats[id] = { ...chats[id], state: "working", doing: "Thinking", open: id !== b, held: [] };
    const tree: Tree = { kind: "split", dir: "row", share: 0.62, a: { kind: "chat", id: a }, b: { kind: "split", dir: "column", share: 0.7, a: { kind: "chat", id: b }, b: { kind: "chat", id: c } } };
    set((s) => ({ chats, tabs: [{ id: "lined", project: 0, ws: wsOf(s), tree, focus: a }, ...s.tabs.filter((one) => one.id !== "lined")], front: { ...s.front, [`0/${wsOf(s)}`]: "lined" }, asks: [] }));
  } else {
    set((s) => ({ tabs: s.tabs.filter((one) => one.id !== "lined"), asks: [] }));
    fill(stop === "asks" ? 0 : stop === "settings" ? 0 : Number(stop === "hand" || stop === "inbox" ? switches.waiting : 5));
  }
}
setStop(stopOf());

function Title() {
  const s = useAll();
  const all = useQ();
  const stuck = all.asks.some((one) => one.kind === "save" && one.project === s.project);
  return (
    <header className="title-bar w-title" data-tips="below">
      <Icon aria-label={`${PROJECTS[s.project]}: overview`} icon={<House aria-hidden="true" />} />
      <span className="w-project">{PROJECTS[s.project]}</span>
      <div className="w-workspaces" role="group" aria-label="Workspaces">
        {workspacesOf(s).slice(0, 4).map((one) => <button key={one} type="button" className="w-ws" aria-current={one === wsOf(s) || undefined} onClick={() => { set((now) => ({ ws: { ...now.ws, [now.project]: one } })); }}><i /><span>{one}</span></button>)}
      </div>
      <span className="w-space" />
      {stuck
        ? <Button variant="ghost" tooltip="Open its ask" onPress={() => { openAsks("project"); requestAnimationFrame(() => requestAnimationFrame(() => document.querySelector<HTMLElement>('.n-asks [data-kind="save"] button')?.focus())); }}><span className="w-unsaved" data-quiet={switches.save === "quiet" || undefined}>{switches.save === "red" && <Shape state="failed" alone />}Not saved</span></Button>
        : <span className="w-saved">Saved</span>}
      <Icon aria-label={s.stopped === null ? "Stop everything" : "Start again"} icon={<CircleStop aria-hidden="true" />} onPress={stopAll} />
      <TheHand />
    </header>
  );
}
function Panes({ program, lined }: { program: Program; lined: boolean }) {
  const s = useAll();
  const tab = tabOf(s);
  if (!tab) return null;
  const ids = panesOf(tab.tree).slice(0, lined ? 3 : 2);
  return <div className="w-panes n-panes" data-lined={(lined && ids.length === 3) || undefined}>{ids.map((id, at) => <Pane key={id} id={id} program={lined || at === 0 ? program : "diff"} />)}</div>;
}
function Tabs() {
  const s = useAll();
  const tab = tabOf(s);
  return (
    <header className="bar w-tabs"><div className="w-strip"><div role="tablist" aria-label="Chats in tabs">
      {s.tabs.filter((one) => one.project === s.project && one.ws === wsOf(s)).slice(0, 4).map((one) => <span className="w-tab" role="presentation" key={one.id} data-on={one.id === tab?.id || undefined}><button type="button" role="tab" aria-selected={one.id === tab?.id} onClick={() => set((now) => ({ front: { ...now.front, [`${now.project}/${wsOf(now)}`]: one.id } }))}><span>{s.chats[one.focus]?.name}</span></button></span>)}
    </div></div></header>
  );
}
function Main({ stop }: { stop: Stop }) {
  const s = useAll();
  const all = useQ();
  const showing = all.shows && all.asks.find((one) => one.id === all.shows!.ask);
  const answered = (says: string, one: { id: string }) => { drop(one.id); say(says); };
  if (stop === "asks") return <main className="w-work" aria-label="Editor"><AskBench /></main>;
  if (showing) return <main className="w-work" aria-label="Editor"><Changes ask={showing} answered={answered} /></main>;
  if (all.settings) return <main className="w-work" aria-label="Settings"><Settings /></main>;
  return (
    <main className="w-work" aria-label="Editor">
      {stop === "inbox" ? <Columns /> : stop === "buttons" ? <Buttons /> : stop === "tips" ? <Tips /> : (
        <>
          <Tabs />
          {stop === "hand" && <Hands />}
          <Panes key={stop} program={stop === "line" ? (switches.program as Program) : "editor"} lined={stop === "line"} />
          {stop === "line" && <Keeps key={s.tabs.length} />}
        </>
      )}
    </main>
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
function Side({ side }: { side: "left" | "right" }) {
  const s = useAll();
  const { top } = s[side];
  if (top === null) return null;
  return (
    <div className="w-side" data-side={side} role="region" aria-label={side === "left" ? "Navigation" : "Attention"} style={{ inlineSize: side === "left" ? 240 : 280 }}>
      {side === "right" && top === "asks" ? <section className="w-view" aria-label="Asks"><Asks /></section>
        : side === "right" && top === "updates" && switches.views === "two" ? <section className="w-view" aria-label="Updates"><UpdatesWithSetup /></section>
        : <ViewIn key={top} side={side} id={top} low={false} />}
    </div>
  );
}
function Bar({ side }: { side: "left" | "right" }) {
  const s = useAll();
  const mine = VIEWS.filter((one) => one.side === side && !one.more && !(one.id === "notices" && switches.views === "two"));
  return <nav className="w-bar" aria-label={side === "left" ? "Left views" : "Right views"}>{mine.map((one) => <span key={one.id} className="w-view-icon" data-on={s[side].top === one.id || undefined}><Icon aria-label={one.name} aria-pressed={s[side].top === one.id} icon={one.icon} onPress={() => pressView(side, one.id)} /></span>)}</nav>;
}

// ---- The bench's own bar ------------------------------------------------------------------------
let soon = 0;
function Acts({ stop }: { stop: Stop }) {
  const [kind, setKind] = useState("question");
  const [where, setWhere] = useState("0");
  const [left, setLeft] = useState(0);
  const chat = () => (where === "hidden" ? HIDDEN : LINED[Number(where)]);
  if (stop === "hand") {
    const come = (card: string) => add(make(card, HIDDEN));
    return <><button type="button" onClick={() => come("question")}>An ask arrives</button><button type="button" onClick={() => come("reach")}>One with 60 s arrives</button><button type="button" onClick={() => set((s) => ({ quiet: !s.quiet }))}>Quiet on or off</button></>;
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
      <select aria-label="Which ask" value={kind} onChange={(event) => setKind(event.target.value)}>{["question", "reach", "permission", "stopped", "login", "ci2", "run"].map((one) => <option key={one} value={one}>{cardNames[one]}</option>)}</select>
      <select aria-label="In which pane" value={where} onChange={(event) => setWhere(event.target.value)}><option value="0">in the left pane</option><option value="1">in the right pane</option><option value="2">in the 140 px pane</option><option value="hidden">in a chat not on screen</option></select>
      <button type="button" data-does="now" onClick={() => add(make(kind, chat()))}>arrives now</button>
      <button type="button" onClick={later}>{left > 0 ? `type now: ${left}` : "in 3 s, while I type"}</button>
      <button type="button" data-does="ten" onClick={() => { for (let at = 0; at < 10; at++) add(make(["question", "reach", "permission", "login", "question"][at % 5], [...LINED, HIDDEN][at % 4])); }}>ten at once</button>
      <button type="button" data-does="undo" onClick={() => say("Tab closed. Its chats go on.", {})}>an act with Undo</button>
      <button type="button" data-does="clear" onClick={() => { for (const one of q().asks) drop(one.id); put({ folded: [] }); }}>Clear</button>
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
    <Look.Provider value={{ theme, choices: choicesOf("d", new URLSearchParams()), two: true }}>
      <div className="w-window" data-frame="lifted" data-rail="joined" data-buttons="head" data-work="none" data-says="name" data-marks="out" data-two="">
        {today ? <iframe key={look} title="Today's window" className="n-frame" src={`./window.html?look=today&bar=off&scene=right-asks&theme=${look}`} /> : (
          <>
            <Title />
            <div className="w-body" key={`${switches.mark}${switches.after}`}>
              <Bar side="left" />{stop !== "asks" && <Side side="left" />}<Main stop={stop} />{stop !== "asks" && stop !== "inbox" && <Side side="right" />}{stop !== "asks" && stop !== "inbox" && <Bar side="right" />}
            </div>
            <footer className="w-status" aria-label="Status"><span>{Object.values(get().chats).filter((one) => one.project === 0 && one.state === "working").length} running in {PROJECTS[0]}</span></footer>
            <Announcer />
          </>
        )}
      </div>
      {asked.get("bar") !== "off" && (
        <div className="n-bar" role="toolbar" aria-label="Prototype: not part of purlis">
          <div>
            <button type="button" onClick={() => { location.href = `./notices.html?stop=${stop}&theme=${look}`; }}>Round two</button>
            <button type="button" aria-pressed>Round one</button>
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
Object.assign(window, { notices: { fill, get, set, q, put, add, make, terms, LINED, HIDDEN, frontOf } });
