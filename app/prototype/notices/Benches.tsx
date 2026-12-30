// PROTOTYPE (#10907), throwaway: never merged. What is put side by side in the work's place, with
// what was measured beside it. The striped words are the bench's, not the product's.
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { TodayAsk } from "./Today";
import { Bell, Copy, FilePlus, FolderPlus, Hand, ListFilter, Pencil, RefreshCw, Save, Search, Trash2, TriangleAlert } from "lucide-react";
import type { HeldActShown } from "../../src/bindings";
import { HeldActRow, type FirstPress, type RowPress } from "../../src/HeldActAsks";
import { Button } from "../../src/ui/button/Button";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { frontOf, get } from "../whole/store";
import { ViewIn } from "../whole/views";
import { Icon, useAll } from "../whole/ui";
import { Act, OneAtATime, wait } from "./Act";
import { AskCard } from "./Ask";
import { Changes, Trouble } from "./Card";
import { HandButton } from "./Hand";
import { Asks, UpdatesWithSetup } from "./Inbox";
import { add, CARDS, clear, fill, inScope, make, put, useQ, type Ask } from "./queue";
import { switches } from "./switches";

export const Says = ({ children }: { children: ReactNode }) => <p className="n-says">{children}</p>;
/** Its height and rows, measured as it stands. */
function Measured({ says, children }: { says: string; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const [high, setHigh] = useState(0);
  useLayoutEffect(() => {
    const look = () => setHigh(Math.round(box.current!.getBoundingClientRect().height));
    look();
    const seen = new ResizeObserver(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, []);
  return <div className="n-measured"><Says><b>{says}</b> {high} px, {Math.round(high / 18)} rows</Says><div ref={box} data-measured={says}>{children}</div></div>;
}

// ---- 1 ------------------------------------------------------------------------------------------
/** The ends of four title bars: both ways, with one and with thirty waiting. */
export function Hands() {
  const { hops } = useQ();
  const [own, setOwn] = useState(0);
  const end = (mode: string, n: number) => (
    <div className="n-title-end"><span className="w-saved">Saved</span><HandButton n={n} mode={mode} beat={hops + own} aria-label={`${n} need you`} onClick={() => setOwn(own + 1)} /></div>
  );
  return (
    <div className="n-bench n-hands">
      {(["hop", "blink"] as const).map((mode) => (
        <div key={mode}>
          <Says><b>{mode === "hop" ? "It hops" : "It blinks"}</b> {mode === "hop" ? "three times in 0.9 s, then still" : "five times in 5 s, then still"}</Says>
          {end(mode, 1)}{end(mode, 30)}
        </div>
      ))}
      <div><Says><b>Empty, and two wait in another project</b> point at it</Says><div className="n-title-end"><span className="w-saved">Saved</span><Tooltip tip="Nothing here. 2 in other projects"><HandButton n={0} mode="hop" beat={0} aria-label="Nothing needs you here, 2 in other projects" /></Tooltip></div></div>
    </div>
  );
}

// ---- 2 ------------------------------------------------------------------------------------------
function Column({ views, says }: { views: "three" | "two"; says: string }) {
  const s = useAll();
  const all = useQ();
  const [on, setOn] = useState("updates");
  const list = [["asks", "Asks", Hand], ["updates", "Updates", Bell], ...(views === "three" ? [["notices", "Notices", TriangleAlert]] : [])] as [string, string, typeof Hand][];
  const waits = inScope(all.asks, s, "project").length;
  return (
    <div className="n-column">
      <Says><b>{says}</b></Says>
      <div>
        {on === "asks" || (on === "updates" && views === "two") ? <section className="w-view" aria-label={`${says}: ${on}`}>{on === "asks" ? <Asks /> : <UpdatesWithSetup />}</section> : <ViewIn key={on} side="right" id={on} low={false} />}
        <nav className="w-bar" aria-label={says}>{list.map(([id, name, Drawn]) => <span key={id} className="w-view-icon" data-on={on === id || undefined}><Icon aria-label={id === "asks" && waits ? `${name}, ${waits}` : name} aria-pressed={on === id} icon={<Drawn aria-hidden="true" />} onPress={() => setOn(id)} /></span>)}</nav>
      </div>
    </div>
  );
}
export const Columns = () => <div className="n-bench n-columns"><Column views="three" says="Three views" /><Column views="two" says="Two views" /></div>;

// ---- 4 ------------------------------------------------------------------------------------------
const full = (short: string) => `${short}77e0c41f29d8b6a3055c1f8e2d`.padEnd(40, "0").slice(0, 40);
/** Today's own card, with what the core sends it, in the same two files. */
function actOf(ask: Ask): HeldActShown {
  const files = ask.files ?? [];
  const lines = (file: (typeof files)[number]) => `--- a/${file.path}\n+++ b/${file.path}\n@@ -1,${file.lines.length} +1,${file.lines.length} @@\n${file.lines.join("\n")}`;
  return {
    ask: 1, session: 41, kind: "CI-file push", repo: "acme/web-shop", digest: "d1",
    rows: [
      { label: "Repo", value: "acme/web-shop" }, { label: "Branch", value: ask.q.split("`").at(-2) ?? "" }, { label: "New tip", value: full("4be1c07d92aa") },
      { label: "Compared with", value: `the tip of the default branch (${full("9f30b1d4c5e8")}). main is on the forge already, so a CI file the push leaves as main has it there is not counted` },
      { label: "CI files", value: files.map((one) => one.path).join(", ") }, { label: "Commit message", value: ask.quote ?? "" },
      { label: "Other files in this commit", value: ask.others?.length ? `${ask.others.length}, which are not CI files and are not shown here. They are in the commit that is pushed` : "None" },
      { label: "Sign-in used", value: "The second sign-in, with the workflow permission. It is used for this push only" },
    ],
    body: { label: "Changed lines", text: files.map(lines).join("\n") },
    ci_sign_in: ask.signIn ? { account_id: "one", login: "sam", host: "github.com", said: "it is not made yet" } : null,
  } as HeldActShown;
}
function Today({ ask }: { ask: Ask }) {
  const [first, setFirst] = useState<FirstPress>();
  const [pressed, setPressed] = useState<RowPress>();
  const act = actOf(ask);
  const press = async () => { setPressed("act"); await wait(first ? 1100 : 420); setPressed(undefined); setFirst(first ? undefined : { nonce: "n", digest: act.digest }); };
  return <ul className="held-acts n-today"><HeldActRow act={act} first={first} pressed={pressed} onPress={() => void press()} onCancel={() => setFirst(undefined)} onDont={() => setFirst(undefined)} /></ul>;
}
export function AskBench() {
  const all = useQ();
  const again = () => { const s = get(); clear(); put({ asks: [make(switches.card, frontOf(s) ?? null)], presses: 0 }); };
  useEffect(again, [switches.card]);
  const ask = all.asks[0];
  const over = all.ended.at(-1);
  const w = Number(switches.width);
  const kind = CARDS[switches.card].ask;
  return (
    <div className="n-bench n-ask-bench" data-shows={all.shows !== null || undefined}>
      {all.shows && ask ? <Changes ask={ask} /> : (
        <div className="n-today-side">
          {kind.kind === "push" ? <Measured says="Today, real part:"><div style={{ inlineSize: w }}><Today ask={ask ?? { ...kind, id: "", project: 0, chat: null, since: 0 }} /></div></Measured>
            : ["permission", "question", "login", "merge"].includes(kind.kind) ? <Measured says="Today, real part:"><div style={{ inlineSize: w }}><TodayAsk key={switches.card} kind={kind.kind} says={kind.command ?? kind.words ?? kind.short} /></div></Measured>
            : <Says>Today's card is drawn here for a push, a permission, a login, a question and a merge.</Says>}
        </div>
      )}
      <div>
        <Measured says="New:"><div style={{ inlineSize: w }}>{ask ? <AskCard key={ask.id} ask={ask} from="asks" /> : <article className="n-ask"><p>{over?.says ?? ""}</p><div className="w-answers"><Button onPress={again}>Ask it again</Button></div></article>}</div></Measured>
        <Says>{all.presses} {all.presses === 1 ? "press" : "presses"} so far</Says>
      </div>
    </div>
  );
}

// ---- 8 ------------------------------------------------------------------------------------------
const EVERY = ["ci2", "small", "merge", "tag", "release", "permission", "risky", "reach", "run", "login", "question", "dispatch", "policy", "save", "stopped", "signin"];
/** The push in its three versions beside the card before, and every kind in the shape of the bar. */
export function Kinds() {
  const all = useQ();
  useEffect(() => { const chat = frontOf(get()) ?? null; clear(); put({ asks: ["ci6", ...EVERY].map((one, at) => make(one, chat, 0, Date.now() - (at * 3 + 2) * 60_000)) }); }, []);
  const of = (card: string) => all.asks.find((one) => one.id.startsWith(`${card}-`));
  const first = of("ci6");
  const w = Number(switches.width);
  if (all.shows) { const ask = all.asks.find((one) => one.id === all.shows!.ask); if (ask) return <div className="n-bench n-ask-bench"><Changes ask={ask} /></div>; }
  return (
    <div className="n-bench n-kinds">
      {first && <div style={{ gridTemplateColumns: `repeat(auto-fill, ${w}px)` }}>{(["a", "b", "c", "last"] as const).map((look) => <Measured key={look} says={look === "last" ? "Before:" : `${look.toUpperCase()}${look === "a" ? ", recommended" : ""}:`}><AskCard ask={first} from="asks" look={look} /></Measured>)}</div>}
      <div style={{ gridTemplateColumns: `repeat(auto-fill, ${w}px)` }}>{EVERY.map((one) => { const ask = of(one); return ask && <Measured key={one} says={`${CARDS[one].says}:`}><AskCard ask={ask} from="asks" /></Measured>; })}</div>
    </div>
  );
}

// ---- 5 ------------------------------------------------------------------------------------------
const STEPS: [number, string][] = [[0, "Reading the branch"], [4, "Sending 4 files"], [14, "Waiting for the forge"]];
function Line({ says, ms, refused }: { says: string; ms: number; refused?: boolean }) {
  const [since, setSince] = useState<number>();
  const [, tick] = useState(0);
  const [why, setWhy] = useState<string>();
  const stop = useRef<(() => void) | undefined>(undefined);
  useEffect(() => {
    if (since === undefined) return undefined;
    const timer = setInterval(() => tick((n) => n + 1), 250);
    return () => clearInterval(timer);
  }, [since]);
  const work = async () => {
    const from = Date.now();
    setWhy(undefined);
    setSince(Date.now());
    let stopped = false;
    await Promise.race([wait(ms), new Promise<void>((done) => { stop.current = () => { stopped = true; done(); }; })]);
    setSince(undefined);
    if (stopped) return Date.now() - from < 4000 ? "Stopped before anything was sent." : "Stopped. Part of it may have been sent.";
    return refused ? "The forge refused it: the branch is protected. Nothing was pushed." : undefined;
  };
  const s = since === undefined ? 0 : Math.floor((Date.now() - since) / 1000);
  const step = [...STEPS].reverse().find(([from]) => s >= from)![1];
  return (
    <tr>
      <th scope="row">{says}</th>
      <td><Button variant="primary" onPress={() => { void wait(ms); }}>Push</Button></td>
      <td><Button variant="primary" pendingSays="Pushing…" onPress={() => wait(ms)}>Push</Button></td>
      <td>
        <div className="n-new-button">
          <Act variant="primary" says="Push" working="Pushing" work={work} onRefused={setWhy} counts={false} />
          {since !== undefined && s >= 2 && <span className="n-by" role="status">{s >= 10 ? `${step}, ${s} s` : `Working for ${s} s.`}</span>}
          {since !== undefined && s >= 10 && <Button size="sm" onPress={() => stop.current?.()}>Stop</Button>}
        </div>
        {why && <Trouble says={why} />}
      </td>
    </tr>
  );
}
export function Buttons() {
  return (
    <div className="n-bench n-buttons">
      <table>
        <thead><tr><th /><th scope="col"><Says>Today, most buttons</Says></th><th scope="col"><Says>Today, where it was added</Says></th><th scope="col"><Says>New</Says></th></tr></thead>
        <tbody><Line says="100 ms" ms={100} /><Line says="1 s" ms={1000} /><Line says="20 s" ms={20_000} /><Line says="1 s, then refused" ms={1000} refused /></tbody>
      </table>
      <Says>Every kind, 1 s each. Hold one down to see its pressed ground.</Says>
      <div className="w-answers">
        <OneAtATime><Act variant="primary" says="Merge" working="Merging" work={() => wait(1000)} counts={false} /></OneAtATime>
        <OneAtATime><Act says="Save again" working="Saving" icon={<Save aria-hidden="true" />} work={() => wait(1000)} counts={false} /></OneAtATime>
        <OneAtATime><Act variant="ghost" says="Refresh" working="Refreshing" work={() => wait(1000)} counts={false} /></OneAtATime>
        <OneAtATime><Act variant="grants" says="Allow once" working="Allowing" work={() => wait(1000)} counts={false} /></OneAtATime>
        <OneAtATime><Act variant="danger" says="Delete" working="Deleting" work={() => wait(1000)} counts={false} /></OneAtATime>
      </div>
      <Says>Two in one place: while one works, the other is off.</Says>
      <OneAtATime><div className="w-answers"><Act variant={switches.weight === "edge" ? "grants" : "secondary"} says="Allow once" working="Allowing" work={() => wait(1000)} counts={false} /><Act says="Deny" work={() => wait(1000)} counts={false} /></div></OneAtATime>
    </div>
  );
}

// ---- 6 ------------------------------------------------------------------------------------------
const TOOLS: [string, typeof Copy][] = [["Search", Search], ["New file", FilePlus], ["New folder", FolderPlus], ["Refresh", RefreshCw], ["Filter", ListFilter], ["Rename", Pencil], ["Copy path", Copy], ["Delete", Trash2]];
const CLOSE: Record<string, number | undefined> = { once: 16, mid: 100, today: undefined };
const closing = globalThis as { purlisTipClose?: number };
/** The tooltip reads its closing time as it is drawn: the row the pointer comes into sets it. */
function Strip({ close, down, says }: { close: number | undefined; down?: boolean; says: string }) {
  const [, again] = useState(0);
  const mine = () => { closing.purlisTipClose = close; again((n) => n + 1); };
  return (
    <div onPointerEnter={mine} onFocusCapture={mine}>
      <Says>{says}</Says>
      <div className="n-strip" data-down={down || undefined} data-tips={down ? undefined : "below"} role="toolbar" aria-orientation={down ? "vertical" : "horizontal"} aria-label={says}>{TOOLS.map(([name, Drawn]) => <Icon key={name} aria-label={name} icon={<Drawn aria-hidden="true" />} />)}</div>
    </div>
  );
}
export function Tips() {
  const now = CLOSE[switches.tips];
  useEffect(() => { closing.purlisTipClose = now; return () => { closing.purlisTipClose = 16; }; }, [now]);
  return (
    <div className="n-bench n-tips">
      <Strip close={now} says="As the bar says: a row, its tooltips below" />
      <Strip close={now} down says="A column, its tooltips beside" />
      <div>
        <Strip close={16} says="Gone at once" /><Strip close={100} says="Gone after 100 ms" /><Strip close={undefined} says="Today, gone after 300 ms" />
      </div>
    </div>
  );
}

// ---- 7 ------------------------------------------------------------------------------------------
const RUNNERS: [string, string, string?][] = [["This Mac", "Ready"], ["runner-1", "Ready"], ["runner-2", "Has not answered since 11:20", "runner"]];
/** Settings in the main area: the hand stays in sight, and an ask's button lands on its row. */
export function Settings() {
  const all = useQ();
  const box = useRef<HTMLDivElement>(null);
  const landed = all.settings === "row";
  useEffect(() => {
    if (!all.asks.some((one) => one.kind === "runner")) { fill(0); const s = get(); put({ scope: "project" }); add(make("runner", null, s.project)); add(make("save", null, s.project)); }
  }, []);
  useEffect(() => { if (landed) box.current?.querySelector<HTMLElement>("[data-landed] button")?.focus(); }, [landed]);
  const gone = !all.asks.some((one) => one.kind === "runner");
  return (
    <div ref={box} className="n-settings">
      <nav aria-label="Settings">{["General", "Theme", "Runners", "Vaults", "Personas"].map((one) => <button key={one} type="button" className="w-row n-nav" aria-current={one === "Runners" || undefined}>{one}</button>)}</nav>
      <div>
        <h2 className="calm-title">Runners</h2>
        <p className="n-by">Where this project's chats run.</p>
        {RUNNERS.map(([name, says, kind]) => (
          <div key={name} className="n-setting" data-landed={(kind && landed && !gone) || undefined}>
            <span><b>{name}</b><span className="n-by">{kind && !gone && <Shape_ />}{kind && gone ? "Ready" : says}</span></span>
            {kind && !gone ? <Act says="Try it again" working="Asking it" work={async () => { await wait(1200); put((was) => ({ asks: was.asks.filter((one) => one.kind !== "runner"), settings: "page", said: "runner-2 answers again" })); }} /> : <Button variant="ghost">Edit</Button>}
          </div>
        ))}
      </div>
    </div>
  );
}
const Shape_ = () => <TriangleAlert aria-hidden="true" />;
export const cardNames = Object.fromEntries(Object.entries(CARDS).map(([key, { says }]) => [key, says]));
